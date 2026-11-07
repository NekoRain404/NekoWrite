<script setup lang="ts">
/**
 * One PDF, one page at a time.
 *
 * Rendering is deliberately single-page: a spread of canvases multiplies
 * memory by the page count, and the viewer only ever shows the current page.
 * The document and its worker live in `pdf-loader`; this component owns the
 * render lifecycle — which page, at what width, and which RenderTask may
 * still be in flight.
 *
 * Every asynchronous step is guarded by a sequence number. Clicks arrive
 * faster than a page renders, so an answer that lands after the user has
 * already moved on must not overwrite the page now on screen.
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ChevronLeft, ChevronRight, Maximize2, ZoomIn, ZoomOut } from 'lucide-vue-next'
import type { PDFDocumentProxy, PDFPageProxy, RenderTask } from 'pdfjs-dist'
import { t } from '../../../i18n'
import { openPdf, type OpenedPdf } from '../services/pdf-loader'

const props = defineProps<{
  /** An already-resolved `asset://` or `data:` URL. */
  src: string
  /** The file name, used as the canvas's accessible label. */
  name: string
}>()

const MIN_ZOOM = 0.25
const MAX_ZOOM = 4
const ZOOM_STEP = 1.25
/** A window drag fires the observer every frame; re-rendering a PDF that fast
 *  would only cancel itself repeatedly. Wait for the drag to settle, then use
 *  exactly one animation frame to measure and render. */
const RESIZE_DEBOUNCE_MS = 100

type Status = 'loading' | 'ready' | 'error'
type ErrorKind = 'password' | 'other'

const status = ref<Status>('loading')
const errorKind = ref<ErrorKind>('other')
/**
 * The engine's own sentence about a failed load or render.
 *
 * The UI keeps the actionable generic line, but a PDF that cannot be opened is
 * a bug report with no reproduction unless the reason is visible: a worker that
 * could not start, a CSP refusal and a malformed file all draw the same
 * sentence otherwise. Raw text, not a translation — it is the engine's.
 */
const errorDetail = ref<string | null>(null)
const pageNumber = ref(1)
const pageCount = ref(0)
const zoom = ref(1)
const canvas = ref<HTMLCanvasElement | null>(null)
const viewport = ref<HTMLElement | null>(null)

const isReady = computed(() => status.value === 'ready')
const errorText = computed(() =>
  errorKind.value === 'password' ? t('preview.pdfPassword') : t('preview.pdfFailed'),
)

let opened: OpenedPdf | null = null
let pdfDocument: PDFDocumentProxy | null = null
let currentPage: PDFPageProxy | null = null
let renderTask: RenderTask | null = null
let disposed = false

/** A newer load invalidates the one in flight. */
let loadSeq = 0
/** A newer render invalidates page fetches and RenderTasks alike. */
let renderSeq = 0
let resizeObserver: ResizeObserver | null = null
let resizeTimer: ReturnType<typeof setTimeout> | null = null
let resizeFrame = 0
let lastMeasuredWidth = 0

/**
 * Password failures arrive as `PasswordException`, which pdf.js does not
 * export from its entry point. Matching the name (and, defensively, text) is
 * the documented shape rather than an import that would pull the class out of
 * the worker build.
 */
function isPasswordError(error: unknown): boolean {
  if (typeof error === 'string') return /password/i.test(error)
  if (typeof error !== 'object' || error === null) return false
  const { name, message } = error as { name?: unknown; message?: unknown }
  return (
    (typeof name === 'string' && /password/i.test(name)) ||
    (typeof message === 'string' && /password/i.test(message))
  )
}

function isCancellation(error: unknown): boolean {
  return (
    typeof error === 'object' &&
    error !== null &&
    (error as { name?: unknown }).name === 'RenderingCancelledException'
  )
}

function fail(error: unknown): void {
  errorKind.value = isPasswordError(error) ? 'password' : 'other'
  errorDetail.value = error instanceof Error ? error.message : String(error)
  status.value = 'error'
}

/**
 * The content width a page can use. `getBoundingClientRect` is intentional:
 * `clientWidth` shrinks when a vertical scrollbar appears, so a fit that makes
 * the page tall enough for a scrollbar would measure narrower, re-render,
 * possibly lose the scrollbar, and oscillate. The border box does not.
 */
function measuredWidth(): number {
  const el = viewport.value
  if (!el) return 0
  const style = window.getComputedStyle(el)
  const chrome =
    (Number.parseFloat(style.paddingLeft) || 0) +
    (Number.parseFloat(style.paddingRight) || 0) +
    (Number.parseFloat(style.borderLeftWidth) || 0) +
    (Number.parseFloat(style.borderRightWidth) || 0)
  const width = el.getBoundingClientRect().width - chrome
  return width > 0 ? width : 0
}

/** Cancel the in-flight task and wait for its rejection. Waiting matters
 *  before `page.cleanup()`: cleanup during an active render is deferred, and
 *  the next render should not race the previous task's teardown. */
async function cancelRender(): Promise<void> {
  const task = renderTask
  renderTask = null
  if (!task) return
  task.cancel()
  try {
    await task.promise
  } catch {
    // A cancelled RenderTask rejects by design.
  }
}

async function teardownDocument(): Promise<void> {
  renderSeq += 1
  const task = renderTask
  renderTask = null
  const page = currentPage
  currentPage = null
  const document = opened
  opened = null
  pdfDocument = null

  if (task) {
    task.cancel()
    try {
      await task.promise
    } catch {
      // Cancellation rejects the task's promise; that is the point.
    }
  }
  // The page is no longer displayed, so its resources can go. `cleanup` only
  // releases pdf.js's caches — the canvas bitmap is ours and is left alone.
  page?.cleanup()
  try {
    await document?.dispose()
  } catch {
    // The loader already makes dispose idempotent; a failure here (for
    // example a document that died mid-load) must not strand the component.
  }
}

async function renderPages(page: number, zoomFactor: number): Promise<boolean> {
  const document = pdfDocument
  const target = canvas.value
  if (!document || !target || disposed) return false

  const generation = ++renderSeq
  await cancelRender()
  if (generation !== renderSeq || disposed) return false

  let nextPage: PDFPageProxy
  try {
    nextPage = await document.getPage(page)
  } catch (error) {
    if (generation === renderSeq && !disposed) fail(error)
    return false
  }
  if (generation !== renderSeq || disposed) return false

  // Switching pages releases the old page's caches. When the page number did
  // not change (zoom, resize) `nextPage` IS `currentPage`, and PDFDocumentProxy
  // caches page proxies, so the identity check is what keeps the page we are
  // about to draw from cleaning itself.
  if (currentPage && currentPage !== nextPage) currentPage.cleanup()
  currentPage = nextPage

  const base = nextPage.getViewport({ scale: 1 })
  const width = measuredWidth()
  const fitScale = width > 0 && base.width > 0 ? width / base.width : 1
  const pageViewport = nextPage.getViewport({ scale: fitScale * zoomFactor })

  const dpr = window.devicePixelRatio || 1
  const cssWidth = Math.max(1, Math.floor(pageViewport.width))
  const cssHeight = Math.max(1, Math.floor(pageViewport.height))
  target.width = Math.max(1, Math.round(cssWidth * dpr))
  target.height = Math.max(1, Math.round(cssHeight * dpr))
  target.style.width = `${cssWidth}px`
  target.style.height = `${cssHeight}px`

  const task = nextPage.render({
    canvas: target,
    viewport: pageViewport,
    // The viewport is in CSS pixels; the transform maps them onto the
    // device-pixel backing store.
    transform: dpr === 1 ? undefined : [dpr, 0, 0, dpr, 0, 0],
  })
  renderTask = task

  try {
    await task.promise
  } catch (error) {
    if (renderTask === task) renderTask = null
    if (generation !== renderSeq || disposed) return false
    if (isCancellation(error)) return false
    fail(error)
    return false
  }
  if (renderTask === task) renderTask = null
  return true
}

function goTo(page: number): void {
  if (!isReady.value || page < 1 || page > pageCount.value || page === pageNumber.value) return
  pageNumber.value = page
  void renderPages(page, zoom.value)
}

function setZoom(next: number): void {
  const clamped = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, next))
  if (Math.abs(clamped - zoom.value) < 1e-6) return
  zoom.value = clamped
  if (pdfDocument) void renderPages(pageNumber.value, clamped)
}

function zoomBy(factor: number): void {
  setZoom(zoom.value * factor)
}

function fit(): void {
  setZoom(1)
}

async function load(url: string): Promise<void> {
  const generation = ++loadSeq
  status.value = 'loading'
  errorKind.value = 'other'
  errorDetail.value = null
  pageNumber.value = 1
  pageCount.value = 0
  zoom.value = 1

  await teardownDocument()
  if (generation !== loadSeq || disposed) return

  try {
    const result = await openPdf(url)
    if (generation !== loadSeq || disposed) {
      void result.dispose()
      return
    }
    opened = result
    pdfDocument = result.document
    pageCount.value = result.document.numPages
    // Keep the spinner up until the first page has actually been painted, so
    // the user never sees a blank canvas framed by a ready toolbar.
    const painted = await renderPages(1, zoom.value)
    if (generation !== loadSeq || disposed) return
    if (painted) status.value = 'ready'
  } catch (error) {
    if (generation !== loadSeq || disposed) return
    await teardownDocument()
    if (generation !== loadSeq || disposed) return
    fail(error)
  }
}

function scheduleResize(): void {
  if (disposed || !pdfDocument) return
  if (resizeTimer !== null) clearTimeout(resizeTimer)
  resizeTimer = setTimeout(() => {
    resizeTimer = null
    if (resizeFrame !== 0) return
    resizeFrame = window.requestAnimationFrame(() => {
      resizeFrame = 0
      if (disposed || !pdfDocument || status.value === 'error') return
      const width = measuredWidth()
      if (Math.abs(width - lastMeasuredWidth) < 1) return
      lastMeasuredWidth = width
      void renderPages(pageNumber.value, zoom.value)
    })
  }, RESIZE_DEBOUNCE_MS)
}

onMounted(() => {
  lastMeasuredWidth = measuredWidth()
  if (typeof ResizeObserver === 'undefined') return
  const el = viewport.value
  if (!el) return
  resizeObserver = new ResizeObserver(() => scheduleResize())
  resizeObserver.observe(el)
})

onBeforeUnmount(() => {
  disposed = true
  loadSeq += 1
  renderSeq += 1
  if (resizeTimer !== null) {
    clearTimeout(resizeTimer)
    resizeTimer = null
  }
  if (resizeFrame !== 0) {
    window.cancelAnimationFrame(resizeFrame)
    resizeFrame = 0
  }
  resizeObserver?.disconnect()
  resizeObserver = null
  void teardownDocument()
})

watch(
  () => props.src,
  (src) => {
    void load(src)
  },
  { immediate: true },
)
</script>

<template>
  <div
    class="pdf-preview"
    data-test="pdf-preview"
    :data-status="status"
  >
    <div
      class="pdf-toolbar"
      role="toolbar"
      :aria-label="name"
    >
      <div class="pdf-group">
        <button
          type="button"
          class="pdf-btn"
          data-test="pdf-prev"
          :title="t('preview.previousPage')"
          :aria-label="t('preview.previousPage')"
          :disabled="!isReady || pageNumber <= 1"
          @click="goTo(pageNumber - 1)"
        >
          <ChevronLeft
            :size="15"
            :stroke-width="1.8"
          />
        </button>
        <span
          class="pdf-page-of"
          data-test="pdf-page-of"
        >{{ pageCount > 0 ? t('preview.pageOf', { page: pageNumber, count: pageCount }) : '—' }}</span>
        <button
          type="button"
          class="pdf-btn"
          data-test="pdf-next"
          :title="t('preview.nextPage')"
          :aria-label="t('preview.nextPage')"
          :disabled="!isReady || pageNumber >= pageCount"
          @click="goTo(pageNumber + 1)"
        >
          <ChevronRight
            :size="15"
            :stroke-width="1.8"
          />
        </button>
      </div>

      <div class="pdf-group">
        <button
          type="button"
          class="pdf-btn"
          data-test="pdf-zoom-out"
          :title="t('preview.zoomOut')"
          :aria-label="t('preview.zoomOut')"
          :disabled="!isReady || zoom <= MIN_ZOOM"
          @click="zoomBy(1 / ZOOM_STEP)"
        >
          <ZoomOut
            :size="15"
            :stroke-width="1.8"
          />
        </button>
        <span
          class="pdf-percent"
          data-test="pdf-percent"
        >{{ t('preview.percent', { percent: Math.round(zoom * 100) }) }}</span>
        <button
          type="button"
          class="pdf-btn"
          data-test="pdf-zoom-in"
          :title="t('preview.zoomIn')"
          :aria-label="t('preview.zoomIn')"
          :disabled="!isReady || zoom >= MAX_ZOOM"
          @click="zoomBy(ZOOM_STEP)"
        >
          <ZoomIn
            :size="15"
            :stroke-width="1.8"
          />
        </button>
        <button
          type="button"
          class="pdf-btn pdf-fit"
          data-test="pdf-fit"
          :class="{ active: zoom === 1 }"
          :title="t('preview.zoomReset')"
          :aria-label="t('preview.zoomReset')"
          :disabled="!isReady"
          @click="fit"
        >
          <Maximize2
            :size="14"
            :stroke-width="1.8"
          />
          <span>{{ t('preview.zoomReset') }}</span>
        </button>
      </div>
    </div>

    <div
      ref="viewport"
      class="pdf-viewport"
      data-test="pdf-viewport"
    >
      <div
        v-if="status === 'loading'"
        class="pdf-state"
        data-test="pdf-loading"
        role="status"
      >
        {{ t('preview.loading') }}
      </div>
      <div
        v-else-if="status === 'error'"
        class="pdf-state pdf-error"
        data-test="pdf-error"
        role="alert"
      >
        <span>{{ errorText }}</span>
        <span
          v-if="errorDetail"
          class="pdf-error-detail"
          data-test="pdf-error-detail"
        >{{ errorDetail }}</span>
      </div>
      <canvas
        v-show="status !== 'error'"
        ref="canvas"
        class="pdf-canvas"
        data-test="pdf-canvas"
        role="img"
        :aria-label="name"
      />
    </div>
  </div>
</template>

<style scoped>
.pdf-preview {
  display: flex;
  flex: 1 1 auto;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: var(--app-canvas);
  color: var(--app-text);
}
.pdf-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex: none;
  padding: 6px 10px;
  border-bottom: 1px solid var(--app-border);
  background: color-mix(in srgb, var(--app-panel) 72%, transparent);
}
.pdf-group {
  display: flex;
  align-items: center;
  gap: 3px;
  min-width: 0;
}
.pdf-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  height: 26px;
  min-width: 26px;
  padding: 0 6px;
  border: 1px solid transparent;
  border-radius: var(--app-radius-sm);
  background: transparent;
  color: var(--app-muted);
  font-family: var(--app-font);
  font-size: 11px;
  cursor: pointer;
  transition: background var(--app-motion-fast) var(--app-ease),
    color var(--app-motion-fast) var(--app-ease),
    border-color var(--app-motion-fast) var(--app-ease);
}
.pdf-btn:hover:not(:disabled) {
  background: var(--app-elevated);
  border-color: var(--app-border);
  color: var(--app-text);
}
.pdf-btn:focus-visible {
  outline: 2px solid var(--app-accent);
  outline-offset: 1px;
}
.pdf-btn:disabled {
  opacity: 0.45;
  cursor: default;
}
.pdf-btn.active {
  background: var(--app-accent-soft);
  color: var(--app-text);
}
.pdf-fit {
  padding: 0 8px;
}
.pdf-page-of,
.pdf-percent {
  min-width: 68px;
  color: var(--app-muted);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
  text-align: center;
  white-space: nowrap;
}
.pdf-viewport {
  position: relative;
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  padding: 16px;
}
.pdf-state {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: var(--app-canvas);
  color: var(--app-muted);
  font-size: 12px;
  text-align: center;
}
.pdf-error {
  color: var(--app-danger);
}
.pdf-error-detail {
  display: block;
  margin-top: 6px;
  color: var(--app-muted);
  font-size: .92em;
  overflow-wrap: anywhere;
}
.pdf-canvas {
  display: block;
  margin: 0 auto;
  border-radius: var(--app-radius-sm);
  background: var(--app-elevated);
  box-shadow: var(--app-shadow-card);
}
</style>
