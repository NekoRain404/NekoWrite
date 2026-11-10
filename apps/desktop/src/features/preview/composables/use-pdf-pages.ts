/**
 * The PDF reader: one scroll surface, pages drawn as they come near.
 *
 * Kept out of the component because it is a lifecycle, not a surface — the
 * worker, the document, the scroll range and the relayout rules have to be
 * created, invalidated and released in one place. The component owns the
 * toolbar and the canvas elements; this owns which of them have a page in
 * them, and when.
 *
 * Page drawing itself lives in `pdf-page-renderer`; the arithmetic that says
 * which pages are on screen lives in `pdf-geometry`. What is left here is the
 * wiring between them and the viewport.
 */
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch, type Ref } from 'vue'
import type { PDFDocumentProxy } from 'pdfjs-dist'
import { t } from '../../../i18n'
import { openPdf, type OpenedPdf } from '../services/pdf-loader'
import {
  pageAtOffset,
  pageHeights,
  pageTops,
  visiblePages,
  type PageBox,
} from '../services/pdf-geometry'
import { createPageRenderer, type PageRenderer } from '../services/pdf-page-renderer'

export const MIN_ZOOM = 0.25
export const MAX_ZOOM = 4
export const ZOOM_STEP = 1.25

/** Space between two pages in the column, in CSS pixels. */
const PAGE_GAP = 16
/** Pages kept rendered on each side of the viewport, so a flick of the wheel
 *  does not meet a blank sheet. */
const OVERSCAN = 1
/** A window drag fires the observer every frame; re-rendering a PDF that fast
 *  would only cancel itself repeatedly. Wait for the drag to settle. */
const RESIZE_DEBOUNCE_MS = 100
/** A container that has not been laid out yet (mount, or a hidden parent)
 *  measures zero. Treating that as "no space" would leave the pane blank; one
 *  screenful at a nominal size is the honest placeholder. */
const FALLBACK_WIDTH = 720
const FALLBACK_HEIGHT = 900

type Status = 'loading' | 'ready' | 'error'
type ErrorKind = 'password' | 'other'

export interface PdfPages {
  status: Ref<Status>
  /** The translated, actionable line for a failure. */
  errorText: Ref<string>
  /** The engine's own sentence, shown under the readable one. */
  errorDetail: Ref<string | null>
  pageCount: Ref<number>
  currentPage: Ref<number>
  zoom: Ref<number>
  columnWidth: Ref<number>
  heights: Ref<number[]>
  tops: Ref<number[]>
  totalHeight: Ref<number>
  /** Pages with a drawn canvas; the template hides their placeholder. */
  painted: Set<number>
  /** Whether a page should have a canvas element at all. */
  inRange(index: number): boolean
  setCanvas(index: number, element: Element | null): void
  goTo(page: number): void
  zoomBy(factor: number): void
  fit(): void
  /** The `page x / y` label the toolbar shows. */
  pageLabel: Ref<string>
}

function isPasswordError(error: unknown): boolean {
  if (typeof error === 'string') return /password/i.test(error)
  if (typeof error !== 'object' || error === null) return false
  const { name, message } = error as { name?: unknown; message?: unknown }
  return (
    (typeof name === 'string' && /password/i.test(name)) ||
    (typeof message === 'string' && /password/i.test(message))
  )
}

/** The reading engine, wired to one viewport and one source URL.
 *
 * `viewport` must be the scrolling element: its `scrollTop`, its padding box
 * and its own scroll events are what the range is computed from.
 */
export function usePdfPages(viewport: Ref<HTMLElement | null>, src: Ref<string>): PdfPages {
  const status = ref<Status>('loading')
  const errorKind = ref<ErrorKind>('other')
  const errorDetail = ref<string | null>(null)
  const pageCount = ref(0)
  const currentPage = ref(1)
  const zoom = ref(1)
  const viewportWidth = ref(0)
  const viewportHeight = ref(0)
  const scrollTop = ref(0)
  const boxes = reactive<Array<PageBox | null>>([])
  const painted = reactive(new Set<number>())
  const range = reactive({ first: 0, last: -1 })

  /** The column the pages are laid out in: the viewport's content width times
   *  zoom. 100% means fit-to-width, which is what a reader expects of a PDF
   *  pane narrower than the paper. */
  const columnWidth = computed(() =>
    Math.max(
      1,
      Math.floor((viewportWidth.value > 0 ? viewportWidth.value : FALLBACK_WIDTH) * zoom.value),
    ),
  )
  const heights = computed(() => pageHeights(boxes, columnWidth.value))
  // The first page starts one gap below the scroll origin. The scroll surface
  // has no vertical padding of its own: every offset here is also a
  // `scrollTop`, and a padded container would shift all of them by its padding.
  const tops = computed(() => pageTops(heights.value, PAGE_GAP, PAGE_GAP))
  const allPages = computed(() => Array.from({ length: pageCount.value }, (_, i) => i))
  const totalHeight = computed(() => {
    const all = heights.value
    return all.length === 0 ? 0 : tops.value[all.length - 1]! + all[all.length - 1]! + PAGE_GAP
  })
  const pageLabel = computed(() =>
    pageCount.value > 0
      ? t('preview.pageOf', { page: currentPage.value, count: pageCount.value })
      : '—',
  )
  const errorText = computed(() =>
    errorKind.value === 'password' ? t('preview.pdfPassword') : t('preview.pdfFailed'),
  )

  let opened: OpenedPdf | null = null
  let pdfDocument: PDFDocumentProxy | null = null
  let disposed = false
  /** A newer load invalidates the one in flight. */
  let loadSeq = 0
  /** A newer zoom/layout pass invalidates every render started before it. */
  let generation = 0
  let resizeObserver: ResizeObserver | null = null
  let resizeTimer: ReturnType<typeof setTimeout> | null = null
  let resizeFrame = 0
  let scrollFrame = 0
  let lastMeasuredWidth = 0
  let lastMeasuredHeight = 0
  /** The page kept under the reader's eye across a zoom change. */
  let anchorPage = 0
  let anchorRatio = 0

  const renderer: PageRenderer = createPageRenderer({
    document: () => pdfDocument,
    generation: () => generation,
    disposed: () => disposed,
    inRange,
    onBox: (index, box) => {
      boxes[index] = box
    },
    onPainted: (index) => painted.add(index),
    onUnpainted: (index) => painted.delete(index),
    onError: (error) => fail(error),
  })

  function currentStatus(): Status {
    return status.value
  }

  function fail(error: unknown): void {
    errorKind.value = isPasswordError(error) ? 'password' : 'other'
    errorDetail.value = error instanceof Error ? error.message : String(error)
    status.value = 'error'
  }

  async function teardownDocument(): Promise<void> {
    generation += 1
    await renderer.cancelAll()
    renderer.clear()
    const document = opened
    opened = null
    pdfDocument = null
    boxes.length = 0
    try {
      await document?.dispose()
    } catch {
      // The loader makes dispose idempotent; a document that died mid-load must
      // not strand the component.
    }
  }

  /** The content box of the viewport, without its padding or border. */
  function measureViewport(): { width: number; height: number } {
    const el = viewport.value
    if (!el) return { width: 0, height: 0 }
    const style = window.getComputedStyle(el)
    const chromeX =
      (Number.parseFloat(style.paddingLeft) || 0) +
      (Number.parseFloat(style.paddingRight) || 0) +
      (Number.parseFloat(style.borderLeftWidth) || 0) +
      (Number.parseFloat(style.borderRightWidth) || 0)
    const chromeY =
      (Number.parseFloat(style.paddingTop) || 0) +
      (Number.parseFloat(style.paddingBottom) || 0) +
      (Number.parseFloat(style.borderTopWidth) || 0) +
      (Number.parseFloat(style.borderBottomWidth) || 0)
    const rect = el.getBoundingClientRect()
    return {
      width: Math.max(0, rect.width - chromeX),
      height: Math.max(0, rect.height - chromeY),
    }
  }

  function inRange(index: number): boolean {
    return index >= range.first && index <= range.last
  }

  /** Ask for the pages in the current range to be drawn. The promise settles
   *  after the pass that covers it, including one already in flight — which is
   *  what "the first screenful is painted" has to mean.
   *
   *  The `nextTick` is load-bearing: a page that just entered the range has a
   *  canvas only after the template has rendered it, and a pass that runs
   *  before that finds nothing to draw and leaves the page blank with no
   *  later event to retry it. */
  async function draw(): Promise<void> {
    await nextTick()
    if (disposed) return
    await renderer.request(allPages.value.slice(range.first, range.last + 1), columnWidth.value)
  }

  /** Recompute which pages the viewport shows and what the toolbar reports. */
  function syncScroll(): void {
    const el = viewport.value
    if (!el || pdfDocument === null) return
    scrollTop.value = el.scrollTop
    const height = viewportHeight.value > 0 ? viewportHeight.value : FALLBACK_HEIGHT
    const next = visiblePages(tops.value, heights.value, el.scrollTop, height, OVERSCAN)
    if (next.first !== range.first || next.last !== range.last) {
      range.first = next.first
      range.last = next.last
      void draw()
    }
    currentPage.value = pageAtOffset(tops.value, heights.value, el.scrollTop) + 1
  }

  /** Keep the reader on the same part of the same page when the column width
   *  changes. A fixed pixel offset would drift to a different paragraph at
   *  every zoom level; the fraction within the page does not. */
  function captureAnchor(): void {
    if (pdfDocument === null || pageCount.value === 0) return
    anchorPage = Math.max(0, pageAtOffset(tops.value, heights.value, scrollTop.value))
    const height = Math.max(1, heights.value[anchorPage] ?? 1)
    anchorRatio = Math.max(
      0,
      Math.min(1, (scrollTop.value - (tops.value[anchorPage] ?? 0)) / height),
    )
  }

  function restoreAnchor(): void {
    const el = viewport.value
    if (!el || pdfDocument === null || pageCount.value === 0) return
    const index = Math.min(anchorPage, Math.max(0, tops.value.length - 1))
    el.scrollTop = (tops.value[index] ?? 0) + anchorRatio * (heights.value[index] ?? 0)
    scrollTop.value = el.scrollTop
  }

  /** Redraw from scratch after a column-width change: everything painted is at
   *  the old width, and every page proxy holds the old viewport. */
  async function relayout(): Promise<void> {
    generation += 1
    await renderer.cancelAll()
    if (disposed) return
    renderer.clear()
    restoreAnchor()
    syncScroll()
    await draw()
  }

  async function load(url: string): Promise<void> {
    const seq = ++loadSeq
    status.value = 'loading'
    errorKind.value = 'other'
    errorDetail.value = null
    pageCount.value = 0
    currentPage.value = 1
    zoom.value = 1
    range.first = 0
    range.last = -1

    await teardownDocument()
    if (seq !== loadSeq || disposed) return

    try {
      const result = await openPdf(url)
      if (seq !== loadSeq || disposed) {
        void result.dispose()
        return
      }
      opened = result
      pdfDocument = result.document
      pageCount.value = result.document.numPages
      boxes.length = 0
      for (let index = 0; index < pageCount.value; index += 1) boxes.push(null)
      // Let the template own the page elements before measuring the viewport
      // and asking for the first screenful.
      await nextTick()
      if (seq !== loadSeq || disposed) return
      const measured = measureViewport()
      viewportWidth.value = measured.width
      viewportHeight.value = measured.height
      lastMeasuredWidth = measured.width
      lastMeasuredHeight = measured.height
      const el = viewport.value
      if (el) el.scrollTop = 0
      scrollTop.value = 0
      // Keep the spinner up until the first screenful has actually been
      // painted, so the reader never sees a blank column under a ready toolbar.
      syncScroll()
      await draw()
      if (seq !== loadSeq || disposed) return
      // A page that failed to draw already put the reader in its error state;
      // "ready" over a blank column would hide the engine's own reason. Read
      // through a call because the assignment above narrows `status.value` to
      // the literal it was set to, and the render below can have changed it.
      if (currentStatus() === 'error') return
      status.value = 'ready'
    } catch (error) {
      if (seq !== loadSeq || disposed) return
      await teardownDocument()
      if (seq !== loadSeq || disposed) return
      fail(error)
    }
  }

  function goTo(page: number): void {
    if (status.value !== 'ready' || page < 1 || page > pageCount.value) return
    const el = viewport.value
    if (!el) return
    el.scrollTop = tops.value[page - 1] ?? 0
    scrollTop.value = el.scrollTop
    currentPage.value = page
    syncScroll()
  }

  function setZoom(next: number): void {
    const clamped = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, next))
    if (Math.abs(clamped - zoom.value) < 1e-6) return
    captureAnchor()
    zoom.value = clamped
    void relayout()
  }

  function zoomBy(factor: number): void {
    setZoom(zoom.value * factor)
  }

  function fit(): void {
    setZoom(1)
  }

  /** A container resize is a column-width change: re-lay the pages out at the
   *  new width and redraw what is on screen. A height-only change moves the
   *  range (a taller window shows more pages) but invalidates nothing. */
  function onViewportResized(): void {
    if (disposed || pdfDocument === null) return
    const measured = measureViewport()
    const widthChanged = Math.abs(measured.width - lastMeasuredWidth) >= 1
    const heightChanged = Math.abs(measured.height - lastMeasuredHeight) >= 1
    lastMeasuredWidth = measured.width
    lastMeasuredHeight = measured.height
    viewportWidth.value = measured.width
    viewportHeight.value = measured.height
    if (widthChanged) {
      captureAnchor()
      void relayout()
      return
    }
    if (heightChanged) syncScroll()
  }

  function scheduleResize(): void {
    if (disposed || !pdfDocument) return
    if (resizeTimer !== null) clearTimeout(resizeTimer)
    resizeTimer = setTimeout(() => {
      resizeTimer = null
      if (resizeFrame !== 0) return
      resizeFrame = window.requestAnimationFrame(() => {
        resizeFrame = 0
        onViewportResized()
      })
    }, RESIZE_DEBOUNCE_MS)
  }

  function onScroll(): void {
    if (scrollFrame !== 0) return
    scrollFrame = window.requestAnimationFrame(() => {
      scrollFrame = 0
      syncScroll()
    })
  }

  onMounted(() => {
    const measured = measureViewport()
    viewportWidth.value = measured.width
    viewportHeight.value = measured.height
    lastMeasuredWidth = measured.width
    lastMeasuredHeight = measured.height
    const el = viewport.value
    if (typeof ResizeObserver !== 'undefined' && el) {
      resizeObserver = new ResizeObserver(() => scheduleResize())
      resizeObserver.observe(el)
    }
    el?.addEventListener('scroll', onScroll, { passive: true })
  })

  onBeforeUnmount(() => {
    disposed = true
    loadSeq += 1
    generation += 1
    if (resizeTimer !== null) {
      clearTimeout(resizeTimer)
      resizeTimer = null
    }
    if (resizeFrame !== 0) {
      window.cancelAnimationFrame(resizeFrame)
      resizeFrame = 0
    }
    if (scrollFrame !== 0) {
      window.cancelAnimationFrame(scrollFrame)
      scrollFrame = 0
    }
    viewport.value?.removeEventListener('scroll', onScroll)
    resizeObserver?.disconnect()
    resizeObserver = null
    void teardownDocument()
  })

  watch(src, (url) => void load(url), { immediate: true })

  return {
    status,
    errorText,
    errorDetail,
    pageCount,
    currentPage,
    zoom,
    columnWidth,
    heights,
    tops,
    totalHeight,
    painted,
    inRange,
    setCanvas: renderer.setCanvas,
    goTo,
    zoomBy,
    fit,
    pageLabel,
  }
}
