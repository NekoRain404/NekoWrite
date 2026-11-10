/**
 * The scrolling PDF reader, driven through its toolbar and its scroll surface.
 *
 * pdf.js itself is mocked away: loading the real module would bring a worker,
 * a parser and real PDF bytes into a DOM test, and none of that is what this
 * file pins. The fake document exposes the contract the reader uses —
 * `numPages`, `getPage`, `getViewport`, `render`, `cleanup` — so the page
 * lifecycle (which pages are drawn, what is released when they leave the
 * screen, what a zoom invalidates) is exercised for real.
 *
 * The scroll behaviour itself lives in `pdf-geometry` and is pinned there; what
 * this file answers is whether the component wires that arithmetic to the
 * document and the canvases.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, type App as VueApp } from 'vue'
import type { PDFDocumentProxy, PDFPageProxy } from 'pdfjs-dist'
import PdfPreview from './PdfPreview.vue'
import { openPdf } from '../services/pdf-loader'
import { setLocale, t } from '../../../i18n'

vi.mock('../services/pdf-loader', () => ({ openPdf: vi.fn() }))

const openPdfMock = vi.mocked(openPdf)

interface FakePage {
  getViewport: (params?: { scale?: number }) => { width: number; height: number }
  render: ReturnType<typeof vi.fn>
  cleanup: ReturnType<typeof vi.fn>
}

interface FakeDocument {
  numPages: number
  getPage: ReturnType<typeof vi.fn>
  destroy: ReturnType<typeof vi.fn>
}

function makePage(width = 600, height = 800): FakePage {
  return {
    getViewport: ({ scale = 1 }: { scale?: number } = {}) => ({
      width: width * scale,
      height: height * scale,
    }),
    render: vi.fn(() => ({ promise: Promise.resolve(), cancel: vi.fn() })),
    cleanup: vi.fn(),
  }
}

function makeOpened(pageCount = 3): {
  opened: Awaited<ReturnType<typeof openPdf>>
  pages: FakePage[]
  fakeDocument: FakeDocument
} {
  const pages = Array.from({ length: pageCount }, () => makePage())
  const fakeDocument: FakeDocument = {
    numPages: pageCount,
    getPage: vi.fn((page: number) => Promise.resolve(pages[page - 1] as unknown as PDFPageProxy)),
    destroy: vi.fn(async () => {}),
  }
  return {
    opened: {
      document: fakeDocument as unknown as PDFDocumentProxy,
      dispose: vi.fn(async () => {}),
    },
    pages,
    fakeDocument,
  }
}

let mounted: VueApp[] = []

function mountPreview(src = 'asset://localhost/manual.pdf'): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  // `h()` rather than createApp's props argument: eslint-plugin-vue reads a
  // `name` key in that object as a component definition name.
  const app = createApp({ render: () => h(PdfPreview, { src, name: 'manual.pdf' }) })
  app.mount(host)
  mounted.push(app)
  return host
}

/** Let every already-resolved promise in the load/render chain settle. */
async function flush(): Promise<void> {
  for (let i = 0; i < 6; i += 1) {
    await nextTick()
    await new Promise((resolve) => setTimeout(resolve, 0))
  }
  await nextTick()
}

function query(host: HTMLElement, name: string): HTMLElement | null {
  return host.querySelector<HTMLElement>(`[data-test="${name}"]`)
}

function all(host: HTMLElement, name: string): NodeListOf<HTMLElement> {
  return host.querySelectorAll<HTMLElement>(`[data-test="${name}"]`)
}

function button(host: HTMLElement, name: string): HTMLButtonElement {
  const el = query(host, name)
  if (!(el instanceof HTMLButtonElement)) throw new Error(`missing button ${name}`)
  return el
}

function text(host: HTMLElement, name: string): string {
  return query(host, name)?.textContent?.trim() ?? ''
}

beforeEach(() => {
  setLocale('zh')
  openPdfMock.mockReset()
  document.body.innerHTML = ''
  mounted = []
})

afterEach(async () => {
  mounted.forEach((app) => app.unmount())
  mounted = []
  await flush()
  document.body.innerHTML = ''
})

describe('PdfPreview', () => {
  it('shows the loading state until the document resolves', async () => {
    let resolveOpen!: (value: Awaited<ReturnType<typeof openPdf>>) => void
    openPdfMock.mockReturnValue(
      new Promise((resolve) => {
        resolveOpen = resolve
      }),
    )

    const host = mountPreview()
    await flush()

    expect(text(host, 'pdf-loading')).toBe(t('preview.loading'))
    expect(query(host, 'pdf-error')).toBeNull()
    expect(openPdfMock).toHaveBeenCalledWith('asset://localhost/manual.pdf')

    resolveOpen(makeOpened(2).opened)
    await flush()

    expect(query(host, 'pdf-loading')).toBeNull()
    expect(all(host, 'pdf-canvas').length).toBeGreaterThan(0)
  })

  it('draws the first screenful and reports the page count', async () => {
    const { opened, pages } = makeOpened(3)
    openPdfMock.mockResolvedValue(opened)

    const host = mountPreview()
    await flush()

    expect(text(host, 'pdf-page-of')).toBe(t('preview.pageOf', { page: 1, count: 3 }))
    // The first page is drawn without a click; the reader shows a page, not a
    // frame waiting for "next".
    expect(pages[0].render).toHaveBeenCalledTimes(1)
    const canvas = query(host, 'pdf-canvas')
    expect(canvas).toBeTruthy()
    expect(button(host, 'pdf-prev').disabled).toBe(true)
  })

  it('gives every page a place in one scroll surface', async () => {
    // The reason the reader was rewritten: forty pages used to mean one
    // canvas and a "next" button. The scroll height must cover the document,
    // not the current page.
    const { opened } = makeOpened(12)
    openPdfMock.mockResolvedValue(opened)

    const host = mountPreview()
    await flush()

    const pages = host.querySelectorAll<HTMLElement>('.pdf-page')
    expect(pages).toHaveLength(12)
    const surface = host.querySelector<HTMLElement>('.pdf-pages')
    expect(surface).toBeTruthy()
    const declared = Number.parseFloat(surface!.style.height)
    // Twelve A4-proportioned pages at the fallback column width, plus gaps.
    expect(declared).toBeGreaterThan(12 * 700)
  })

  it('moves to the next page and back through the scroll position', async () => {
    const { opened, fakeDocument } = makeOpened(3)
    openPdfMock.mockResolvedValue(opened)

    const host = mountPreview()
    await flush()

    button(host, 'pdf-next').click()
    await flush()
    expect(fakeDocument.getPage).toHaveBeenCalledWith(2)
    expect(text(host, 'pdf-page-of')).toBe(t('preview.pageOf', { page: 2, count: 3 }))

    button(host, 'pdf-prev').click()
    await flush()
    expect(text(host, 'pdf-page-of')).toBe(t('preview.pageOf', { page: 1, count: 3 }))
  })

  it('shows the password message for a PasswordException', async () => {
    openPdfMock.mockRejectedValue(
      Object.assign(new Error('needs a password'), { name: 'PasswordException' }),
    )

    const host = mountPreview()
    await flush()

    expect(query(host, 'pdf-error')?.textContent?.trim()).toContain(t('preview.pdfPassword'))
    expect(query(host, 'pdf-error-detail')?.textContent?.trim()).toBe('needs a password')
    expect(query(host, 'pdf-loading')).toBeNull()
  })

  it('falls back to the generic message for other failures', async () => {
    openPdfMock.mockRejectedValue(new Error('truncated file'))

    const host = mountPreview()
    await flush()

    expect(query(host, 'pdf-error')?.textContent?.trim()).toContain(t('preview.pdfFailed'))
    expect(query(host, 'pdf-error-detail')?.textContent?.trim()).toBe('truncated file')
  })

  it('redraws at the new column width when the zoom changes', async () => {
    const { opened, pages } = makeOpened(2)
    openPdfMock.mockResolvedValue(opened)

    const host = mountPreview()
    await flush()
    expect(pages[0].render).toHaveBeenCalledTimes(1)

    button(host, 'pdf-zoom-in').click()
    await flush()

    expect(text(host, 'pdf-percent')).toBe(t('preview.percent', { percent: 125 }))
    // A zoom is a new column width for every page: the page on screen has to
    // be drawn again, not stretched from its old bitmap.
    expect(pages[0].render).toHaveBeenCalledTimes(2)
    const first = pages[0].render.mock.calls[0]?.[0] as { viewport: { width: number } }
    const second = pages[0].render.mock.calls[1]?.[0] as { viewport: { width: number } }
    expect(second.viewport.width).toBeGreaterThan(first.viewport.width)

    button(host, 'pdf-fit').click()
    await flush()
    expect(text(host, 'pdf-percent')).toBe(t('preview.percent', { percent: 100 }))
    expect(button(host, 'pdf-fit').classList.contains('active')).toBe(true)
  })

  it('keeps the canvases it is about to redraw when the zoom changes', async () => {
    // The canvas elements belong to the template, not to the renderer. A
    // relayout that dropped them left the next pass with nothing to draw into:
    // the page stayed blank until something else happened to trigger a render.
    const { opened } = makeOpened(2)
    openPdfMock.mockResolvedValue(opened)

    const host = mountPreview()
    await flush()
    const before = all(host, 'pdf-canvas')
    expect(before.length).toBeGreaterThan(0)

    button(host, 'pdf-zoom-in').click()
    await flush()
    expect(all(host, 'pdf-canvas').length).toBe(before.length)
  })

  it('cancels an in-flight render and disposes the document on unmount', async () => {
    const { opened, pages } = makeOpened(1)
    let rejectTask!: (error: Error) => void
    const pendingTask = {
      promise: new Promise<void>((_, reject) => {
        rejectTask = reject
      }),
      cancel: vi.fn(() => rejectTask(new Error('cancelled'))),
    }
    pages[0].render.mockReturnValue(pendingTask)
    openPdfMock.mockResolvedValue(opened)

    const host = mountPreview()
    await flush()

    // The render promise is still pending, so the load is not ready.
    expect(text(host, 'pdf-loading')).toBe(t('preview.loading'))

    const app = mounted.pop()
    if (!app) throw new Error('preview was not mounted')
    app.unmount()
    await flush()

    expect(pendingTask.cancel).toHaveBeenCalledTimes(1)
    expect(opened.dispose).toHaveBeenCalledTimes(1)
  })
})
