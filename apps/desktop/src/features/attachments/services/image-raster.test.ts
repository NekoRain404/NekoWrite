/**
 * The picture formats a PDF and a saved `.html` can actually hold.
 *
 * The decoder here is the webview's, so the tests drive the two halves
 * separately: the pure parts (MIME sniffing, SVG sizing) are asserted directly,
 * and the raster path is asserted against a fake canvas and image pair. That
 * split is deliberate — a real decode needs a browser, and a test that skipped
 * the branch would be a test of nothing.
 */
import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  dataUrlMime,
  htmlReadableImage,
  isPdfReadable,
  pdfReadableImage,
  rasterizeToPng,
  svgIntrinsicSize,
} from './image-raster'

const PNG = 'data:image/png;base64,AAAA'
const JPEG = 'data:image/jpeg;base64,AAAA'
const SVG =
  'data:image/svg+xml;base64,' +
  btoa('<svg xmlns="http://www.w3.org/2000/svg" width="240" height="120"></svg>')

afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

/** A webview whose decoder reports `width`×`height` and whose canvas encodes a
 *  fixed PNG. */
function stubWebview(width: number, height: number): { draw: ReturnType<typeof vi.fn> } {
  const draw = vi.fn()
  class FakeImage {
    naturalWidth = width
    naturalHeight = height
    private handlers = new Map<string, () => void>()
    addEventListener(type: string, handler: () => void): void {
      this.handlers.set(type, handler)
    }
    set src(_value: string) {
      queueMicrotask(() => this.handlers.get('load')?.())
    }
  }
  vi.stubGlobal('Image', FakeImage)
  vi.stubGlobal('document', {
    createElement: () => ({
      width: 0,
      height: 0,
      getContext: () => ({ drawImage: draw }),
      toDataURL: () => 'data:image/png;base64,OUT',
    }),
  })
  return { draw }
}

describe('dataUrlMime', () => {
  it('reads the declared type and ignores parameters', () => {
    expect(dataUrlMime(PNG)).toBe('image/png')
    expect(dataUrlMime('data:image/svg+xml;charset=utf-8,%3Csvg%3E')).toBe('image/svg+xml')
    expect(dataUrlMime('asset://localhost/a.png')).toBe('')
    expect(dataUrlMime('')).toBe('')
  })
})

describe('isPdfReadable', () => {
  it('accepts exactly the two formats the engine decodes', () => {
    expect(isPdfReadable('image/png')).toBe(true)
    expect(isPdfReadable('image/jpeg')).toBe(true)
    expect(isPdfReadable('image/jpg')).toBe(true)
    // These are the ones that used to reach PDFKit as a path it tried to open.
    expect(isPdfReadable('image/webp')).toBe(false)
    expect(isPdfReadable('image/gif')).toBe(false)
    expect(isPdfReadable('image/svg+xml')).toBe(false)
    expect(isPdfReadable('image/avif')).toBe(false)
  })
})

describe('svgIntrinsicSize', () => {
  it('reads width and height attributes, with units', () => {
    expect(svgIntrinsicSize('<svg width="1800" height="760"></svg>')).toEqual({
      width: 1800,
      height: 760,
    })
    expect(svgIntrinsicSize('<svg width="792pt" height="403.2pt"></svg>')).toEqual({
      width: 792,
      height: 403.2,
    })
  })

  it('falls back to the viewBox when the root declares no size', () => {
    // WebKit reports naturalWidth 0 for exactly this shape, which is why the
    // markup has to be parsed instead of trusting the decoded image.
    expect(svgIntrinsicSize('<svg viewBox="0 0 320 200"></svg>')).toEqual({
      width: 320,
      height: 200,
    })
  })

  it('is null when there is nothing to measure', () => {
    expect(svgIntrinsicSize('<svg></svg>')).toBeNull()
    expect(svgIntrinsicSize('not an svg')).toBeNull()
    expect(svgIntrinsicSize('<svg viewBox="0 0 0 0"></svg>')).toBeNull()
  })
})

describe('rasterizeToPng', () => {
  it('draws a raster picture at its own size and encodes PNG', async () => {
    const { draw } = stubWebview(240, 120)
    await expect(rasterizeToPng(PNG)).resolves.toBe('data:image/png;base64,OUT')
    expect(draw).toHaveBeenCalledWith(expect.anything(), 0, 0, 240, 120)
  })

  it('draws a vector at twice its size', async () => {
    const { draw } = stubWebview(240, 120)
    await rasterizeToPng(SVG)
    expect(draw).toHaveBeenCalledWith(expect.anything(), 0, 0, 480, 240)
  })

  it('caps a very large picture instead of allocating an enormous canvas', async () => {
    const { draw } = stubWebview(10_000, 5_000)
    await rasterizeToPng(PNG)
    // Longest side is capped at the export's own limit, aspect preserved.
    expect(draw).toHaveBeenCalledWith(expect.anything(), 0, 0, 2400, 1200)
  })
})

describe('the two target wrappers', () => {
  it('leaves a format the PDF engine reads untouched', async () => {
    await expect(pdfReadableImage(PNG)).resolves.toBe(PNG)
    await expect(pdfReadableImage(JPEG)).resolves.toBe(JPEG)
  })

  it('converts a format it cannot read', async () => {
    stubWebview(100, 100)
    await expect(pdfReadableImage('data:image/webp;base64,AAAA')).resolves.toBe(
      'data:image/png;base64,OUT',
    )
  })

  it('converts only SVG for the HTML sanitiser, which allows every raster type', async () => {
    await expect(htmlReadableImage('data:image/webp;base64,AAAA')).resolves.toBe(
      'data:image/webp;base64,AAAA',
    )
    stubWebview(240, 120)
    await expect(htmlReadableImage(SVG)).resolves.toBe('data:image/png;base64,OUT')
  })

  it('throws when the picture cannot be decoded, so the caller can show alt text', async () => {
    vi.stubGlobal('Image', class {
      addEventListener(type: string, handler: () => void): void {
        if (type === 'error') queueMicrotask(handler)
      }
      set src(_value: string) {}
    })
    await expect(rasterizeToPng('data:image/webp;base64,AAAA')).rejects.toThrow(/decoded/)
  })
})
