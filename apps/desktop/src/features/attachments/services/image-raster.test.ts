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
  relabelDataUrl,
  sniffImageMime,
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

describe('sniffImageMime', () => {
  const bytes = (values: number[]): Uint8Array => new Uint8Array(values)

  it('recognises the formats by their magic bytes', () => {
    expect(sniffImageMime(bytes([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))).toBe(
      'image/png',
    )
    expect(sniffImageMime(bytes([0xff, 0xd8, 0xff, 0xe0]))).toBe('image/jpeg')
    expect(sniffImageMime(bytes([0x47, 0x49, 0x46, 0x38, 0x39, 0x61]))).toBe('image/gif')
    expect(
      sniffImageMime(
        bytes([0x52, 0x49, 0x46, 0x46, 1, 2, 3, 4, 0x57, 0x45, 0x42, 0x50]),
      ),
    ).toBe('image/webp')
  })

  it('recognises SVG from its text', () => {
    expect(sniffImageMime(new TextEncoder().encode('<svg width="1" height="1"></svg>'))).toBe(
      'image/svg+xml',
    )
    expect(sniffImageMime(new TextEncoder().encode('\n  <?xml version="1.0"?><svg></svg>'))).toBe(
      'image/svg+xml',
    )
  })

  it('is null for bytes it does not recognise', () => {
    expect(sniffImageMime(new TextEncoder().encode('plain text'))).toBeNull()
    expect(sniffImageMime(new Uint8Array())).toBeNull()
  })
})

describe('relabelDataUrl', () => {
  it('corrects a declared type that disagrees with the bytes', () => {
    // A vault is the user's own directory: an SVG renamed to `.png` reaches
    // the decoder labelled as a PNG, and every decoder trusts the label.
    const svg = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"></svg>')
    const wrong = `data:image/png;base64,${svg.toString('base64')}`
    expect(dataUrlMime(wrong)).toBe('image/png')
    expect(relabelDataUrl(wrong)).toBe(`data:image/svg+xml;base64,${svg.toString('base64')}`)
  })

  it('leaves a correctly-labelled payload alone', () => {
    expect(relabelDataUrl(PNG)).toBe(PNG)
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

  it('decodes a picture whose declared type lied about it', async () => {
    // The reason `relabelDataUrl` exists: the decoder is handed the bytes with
    // the type they really are, not the one the URL claimed.
    const svg = 'data:image/png;base64,' + btoa('<svg xmlns="http://www.w3.org/2000/svg" width="240" height="120"></svg>')
    const seen: string[] = []
    const draw = vi.fn()
    class FakeImage {
      naturalWidth = 240
      naturalHeight = 120
      private handlers = new Map<string, () => void>()
      addEventListener(type: string, handler: () => void): void {
        this.handlers.set(type, handler)
      }
      set src(value: string) {
        seen.push(value.slice(0, 24))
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
    await rasterizeToPng(svg)
    expect(seen[0]).toBe('data:image/svg+xml;base6')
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
