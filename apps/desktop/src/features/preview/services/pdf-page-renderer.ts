/**
 * What is drawn into the PDF page canvases, and when.
 *
 * The reader's geometry (`pdf-geometry`) decides which pages are on screen;
 * this decides what happens to the pages that are. It owns the page proxies,
 * the render tasks and the canvases, because those three have to be created,
 * cancelled and released together — splitting them across callers is how a
 * `page.cleanup()` ends up racing a live RenderTask.
 *
 * Three rules make the lifecycle safe, and each of them was a bug first:
 *
 *  - **A generation guards every render.** Zoom and resize both change the
 *    column width, and a page queued at the old width must not paint at the
 *    new one — it would be stretched or cropped, and it would also mark the
 *    page as painted, so the correct render would never be queued.
 *  - **Cancellation is awaited before the next pass.** pdf.js defers
 *    `page.cleanup()` while a RenderTask is live; starting the next render
 *    without waiting leaves the previous task's teardown racing it.
 *  - **Pages outside the range are released.** Memory has to track what is on
 *    screen, not the page count: a 400-page report otherwise holds hundreds of
 *    canvases and page caches that nothing is showing.
 */
import type { PDFDocumentProxy, PDFPageProxy, RenderTask } from 'pdfjs-dist'
import type { PageBox } from './pdf-geometry'

/** A page canvas is capped in device pixels. At 400% on a HiDPI screen an A4
 *  page would otherwise need a 100-megapixel backing store, which is more
 *  memory than the whole rest of the reader. */
const MAX_CANVAS_PIXELS = 8_000_000
/** Two pages render at once: enough to fill a screen without making the worker
 *  queue four pages deep behind the one the reader is looking at. */
const RENDER_CONCURRENCY = 2

export interface PageRendererDeps {
  /** The open document, or null once it has been torn down. Read per call so a
   *  render that outlives a document switch cannot draw into the new one. */
  document(): PDFDocumentProxy | null
  /** The layout generation a render belongs to. */
  generation(): number
  disposed(): boolean
  inRange(index: number): boolean
  /** A page's real box, once the document reports it. */
  onBox(index: number, box: PageBox): void
  onPainted(index: number): void
  onUnpainted(index: number): void
  onError(error: unknown): void
}

export interface PageRenderer {
  setCanvas(index: number, element: Element | null): void
  /** Render every page in `pages` that is not already drawn. The promise
   *  settles after the pass, including one already in flight. */
  request(pages: number[], columnWidth: number): Promise<void>
  /** Cancel in-flight renders and wait for their rejections. */
  cancelAll(): Promise<void>
  /** Release the page proxies and canvases outside the current range. */
  releaseOutside(): void
  /** Release everything; the document is going away. */
  clear(): void
}

function isCancellation(error: unknown): boolean {
  return (
    typeof error === 'object' &&
    error !== null &&
    (error as { name?: unknown }).name === 'RenderingCancelledException'
  )
}

export function createPageRenderer(deps: PageRendererDeps): PageRenderer {
  const canvases = new Map<number, HTMLCanvasElement>()
  const tasks = new Map<number, RenderTask>()
  const pages = new Map<number, PDFPageProxy>()
  const rendering = new Set<number>()
  const painted = new Set<number>()
  let chain: Promise<void> = Promise.resolve()

  async function cancelAll(): Promise<void> {
    const pending = Array.from(tasks.values())
    tasks.clear()
    rendering.clear()
    for (const task of pending) {
      task.cancel()
      try {
        await task.promise
      } catch {
        // A cancelled RenderTask rejects by design.
      }
    }
  }

  /** Release every page proxy. The canvas map is NOT cleared: the canvas
   *  elements are owned by the template and are still mounted across a zoom,
   *  so dropping them here would leave the next pass with nothing to draw
   *  into — a blank column that no later event would repaint. */
  function clear(): void {
    for (const [index, page] of pages) {
      page.cleanup()
      painted.delete(index)
      deps.onUnpainted(index)
    }
    pages.clear()
  }

  function releaseOutside(): void {
    for (const [index, task] of tasks) {
      if (deps.inRange(index)) continue
      task.cancel()
      tasks.delete(index)
      rendering.delete(index)
    }
    for (const [index, page] of pages) {
      if (deps.inRange(index)) continue
      page.cleanup()
      pages.delete(index)
      painted.delete(index)
      deps.onUnpainted(index)
    }
    for (const index of Array.from(canvases.keys())) {
      if (!deps.inRange(index)) canvases.delete(index)
    }
  }

  async function proxy(index: number): Promise<PDFPageProxy | null> {
    const document = deps.document()
    if (!document) return null
    const cached = pages.get(index)
    if (cached) return cached
    const page = await document.getPage(index + 1)
    if (deps.disposed() || deps.document() !== document) return null
    pages.set(index, page)
    const base = page.getViewport({ scale: 1 })
    // A page whose real box differs from the A4 fallback shifts every page
    // below it, so the box is reported the moment it is known rather than
    // only at load time.
    deps.onBox(index, { width: base.width, height: base.height })
    return page
  }

  async function renderOne(index: number, columnWidth: number): Promise<void> {
    if (deps.disposed() || painted.has(index) || rendering.has(index)) return
    const canvas = canvases.get(index)
    if (!canvas) return
    const generation = deps.generation()
    rendering.add(index)
    try {
      const page = await proxy(index)
      if (!page || deps.disposed() || generation !== deps.generation() || !deps.inRange(index)) {
        return
      }
      const base = page.getViewport({ scale: 1 })
      const size = page.getViewport({ scale: columnWidth / base.width })
      const dpr = Math.min(2, Math.max(1, window.devicePixelRatio || 1))
      let pixelWidth = size.width * dpr
      let pixelHeight = size.height * dpr
      const pixels = pixelWidth * pixelHeight
      if (pixels > MAX_CANVAS_PIXELS) {
        const factor = Math.sqrt(MAX_CANVAS_PIXELS / pixels)
        pixelWidth *= factor
        pixelHeight *= factor
      }
      canvas.width = Math.max(1, Math.round(pixelWidth))
      canvas.height = Math.max(1, Math.round(pixelHeight))
      canvas.style.width = `${Math.max(1, Math.floor(size.width))}px`
      canvas.style.height = `${Math.max(1, Math.floor(size.height))}px`

      const ratioX = canvas.width / size.width
      const ratioY = canvas.height / size.height
      const task = page.render({
        canvas,
        viewport: size,
        transform: ratioX === 1 && ratioY === 1 ? undefined : [ratioX, 0, 0, ratioY, 0, 0],
      })
      tasks.set(index, task)
      try {
        await task.promise
      } catch (error) {
        rendering.delete(index)
        tasks.delete(index)
        if (generation !== deps.generation() || deps.disposed() || isCancellation(error)) return
        deps.onError(error)
        return
      }
      if (tasks.get(index) === task) tasks.delete(index)
      if (generation !== deps.generation() || deps.disposed()) return
      painted.add(index)
      deps.onPainted(index)
    } finally {
      rendering.delete(index)
    }
  }

  async function pass(pagesToRender: number[], columnWidth: number): Promise<void> {
    releaseOutside()
    if (deps.disposed() || deps.document() === null) return
    const wanted = pagesToRender.filter((index) => !painted.has(index) && !rendering.has(index))
    let cursor = 0
    const workers = Array.from({ length: Math.min(RENDER_CONCURRENCY, wanted.length) }, async () => {
      while (cursor < wanted.length && !deps.disposed()) {
        const index = wanted[cursor]!
        cursor += 1
        await renderOne(index, columnWidth)
      }
    })
    await Promise.all(workers)
  }

  return {
    setCanvas(index, element) {
      if (element instanceof HTMLCanvasElement) canvases.set(index, element)
      else canvases.delete(index)
    },
    request(pagesToRender, columnWidth) {
      chain = chain.then(() => pass(pagesToRender, columnWidth)).catch(() => undefined)
      return chain
    },
    cancelAll,
    releaseOutside,
    clear,
  }
}
