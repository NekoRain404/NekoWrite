/**
 * The PDF service: page arithmetic, the font registration, and the two IPC
 * calls. pdfmake itself is mocked — loading the real 2 MB PDFKit bundle in a
 * DOM test would measure the test runner, not this module — but the definition
 * it is handed is the real one, so the conversion result and the page geometry
 * are still checked.
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'

const pdfMakeMock = vi.hoisted(() => ({
  addVirtualFileSystem: vi.fn(),
  addFonts: vi.fn(),
  createPdf: vi.fn(),
}))
const invokeMock = vi.hoisted(() => vi.fn())

vi.mock('pdfmake/build/pdfmake', () => ({ default: pdfMakeMock }))
vi.mock('pdfmake/build/vfs_fonts', () => ({ default: { 'Roboto-Regular.ttf': 'AAAA' } }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))

const fetchMock = vi.fn()

async function load() {
  return import('./pdf-export')
}

beforeEach(() => {
  vi.resetModules()
  vi.unstubAllGlobals()
  pdfMakeMock.addVirtualFileSystem.mockReset()
  pdfMakeMock.addFonts.mockReset()
  pdfMakeMock.createPdf.mockReset()
  pdfMakeMock.createPdf.mockReturnValue({
    getBuffer: vi.fn(async () => new Uint8Array([0x25, 0x50, 0x44, 0x46]).buffer),
  })
  invokeMock.mockReset()
  fetchMock.mockReset()
  fetchMock.mockResolvedValue({
    ok: true,
    status: 200,
    arrayBuffer: async () => new Uint8Array([1, 2, 3, 4]).buffer,
  })
  vi.stubGlobal('fetch', fetchMock)
})

describe('page size', () => {
  it('converts the stored millimetres to points and swaps landscape sides', async () => {
    const { MM_TO_PT, pageSizePt } = await load()
    expect(MM_TO_PT).toBe(2.834645669)
    const a4 = pageSizePt('A4', 'portrait')
    expect(a4.width).toBeCloseTo(210 * MM_TO_PT, 6)
    expect(a4.height).toBeCloseTo(297 * MM_TO_PT, 6)
    const landscape = pageSizePt('A4', 'landscape')
    expect(landscape.width).toBeCloseTo(a4.height, 6)
    expect(landscape.height).toBeCloseTo(a4.width, 6)
    const letter = pageSizePt('Letter', 'portrait')
    expect(letter.width).toBeCloseTo(215.9 * MM_TO_PT, 6)
  })
})

describe('font coverage', () => {
  it('recognises Hangul syllables and jamo, and not Chinese or kana', async () => {
    const { containsHangul } = await load()
    expect(containsHangul('한국어')).toBe(true)
    expect(containsHangul('한')).toBe(true)
    expect(containsHangul('中文和かな')).toBe(false)
    expect(containsHangul('plain latin')).toBe(false)
  })

  it('refuses a Korean document instead of emitting tofu', async () => {
    const { createPdfBytes, PdfExportError } = await load()
    await expect(
      createPdfBytes('<p>안녕하세요</p>', {
        pageSize: 'A4',
        orientation: 'portrait',
        marginMm: 20,
      }),
    ).rejects.toMatchObject({ code: 'hangul-unsupported' })
    expect(pdfMakeMock.createPdf).not.toHaveBeenCalled()
    expect(fetchMock).not.toHaveBeenCalled()
    expect(PdfExportError).toBeTypeOf('function')
  })
})

describe('createPdfBytes', () => {
  it('registers the bundled font and builds the page in points', async () => {
    const { createPdfBytes, bytesToBase64 } = await load()
    const bytes = await createPdfBytes('<h1>Hello</h1><p>world</p>', {
      pageSize: 'A4',
      orientation: 'portrait',
      marginMm: 20,
      title: 'Doc',
    })
    expect(Array.from(bytes)).toEqual([0x25, 0x50, 0x44, 0x46])

    // One CJK face and four Latin styles, all from the app's public
    // directory. The CJK subset has no ASCII and the UI's variable WOFF2
    // embeds empty glyphs, so the PDF path loads static TTF instances.
    expect(fetchMock).toHaveBeenCalledTimes(5)
    const urls = fetchMock.mock.calls.map((call) => String(call[0]))
    expect(urls).toContainEqual(expect.stringContaining('fonts/noto-sans-cjk-tc-big5.otf'))
    expect(urls).toContainEqual(expect.stringContaining('fonts/inter-latin-regular.ttf'))
    expect(pdfMakeMock.addVirtualFileSystem).toHaveBeenCalledTimes(2)
    const fontVfs = pdfMakeMock.addVirtualFileSystem.mock.calls[1]?.[0] as Record<string, string>
    expect(fontVfs['noto-sans-cjk-tc-big5.otf']).toBe(
      bytesToBase64(new Uint8Array([1, 2, 3, 4])),
    )
    expect(fontVfs['inter-latin-regular.ttf']).toBe(bytesToBase64(new Uint8Array([1, 2, 3, 4])))
    expect(pdfMakeMock.addFonts).toHaveBeenCalledWith({
      InterLatin: {
        normal: 'inter-latin-regular.ttf',
        bold: 'inter-latin-bold.ttf',
        italics: 'inter-latin-italic.ttf',
        bolditalics: 'inter-latin-bold-italic.ttf',
      },
      NotoSansCJKtc: {
        normal: 'noto-sans-cjk-tc-big5.otf',
        bold: 'noto-sans-cjk-tc-big5.otf',
        italics: 'noto-sans-cjk-tc-big5.otf',
        bolditalics: 'noto-sans-cjk-tc-big5.otf',
      },
    })

    const definition = pdfMakeMock.createPdf.mock.calls[0]?.[0] as {
      pageSize: { width: number; height: number }
      pageMargins: number[]
      defaultStyle: { font: string }
      content: unknown[]
      info?: { title: string }
    }
    expect(definition.pageSize.width).toBeCloseTo(210 * 2.834645669, 4)
    expect(definition.pageSize.height).toBeCloseTo(297 * 2.834645669, 4)
    for (const margin of definition.pageMargins) expect(margin).toBeCloseTo(20 * 2.834645669, 4)
    expect(definition.defaultStyle.font).toBe('InterLatin')
    expect(definition.info?.title).toBe('Doc')
    expect(JSON.stringify(definition.content)).toContain('Hello')
  })

  it('fetches the math faces only for a document that has formulas', async () => {
    const { createPdfBytes } = await load()
    await createPdfBytes('<p>no formulas here</p>', {
      pageSize: 'A4',
      orientation: 'portrait',
      marginMm: 20,
    })
    const prose = fetchMock.mock.calls.map((call) => String(call[0]))
    expect(prose.some((url) => url.includes('katex-main-regular.ttf'))).toBe(false)

    // A formula pulls them in, registered on the shared instance rather than
    // fetched per document.
    await createPdfBytes(
      '<p><span class="katex"><math><mi>x</mi></math></span></p>',
      { pageSize: 'A4', orientation: 'portrait', marginMm: 20 },
    )
    const withMath = fetchMock.mock.calls.map((call) => String(call[0]))
    expect(withMath.some((url) => url.includes('katex-main-regular.ttf'))).toBe(true)
    expect(withMath.some((url) => url.includes('katex-math-italic.ttf'))).toBe(true)
    // The AMS face is what makes `\gtrsim`/`\lesssim` draw: they are in no
    // other bundled file.
    expect(withMath.some((url) => url.includes('katex-ams-regular.ttf'))).toBe(true)
    expect(pdfMakeMock.addFonts).toHaveBeenLastCalledWith({
      KaTeXMain: {
        normal: 'katex-main-regular.ttf',
        bold: 'katex-main-regular.ttf',
        italics: 'katex-main-regular.ttf',
        bolditalics: 'katex-main-regular.ttf',
      },
      KaTeXMathItalic: {
        normal: 'katex-math-italic.ttf',
        bold: 'katex-math-italic.ttf',
        italics: 'katex-math-italic.ttf',
        bolditalics: 'katex-math-italic.ttf',
      },
      KaTeXAMSFont: {
        normal: 'katex-ams-regular.ttf',
        bold: 'katex-ams-regular.ttf',
        italics: 'katex-ams-regular.ttf',
        bolditalics: 'katex-ams-regular.ttf',
      },
    })
  })

  it('reports a readable error when the font cannot be fetched', async () => {
    fetchMock.mockRejectedValueOnce(new Error('offline'))
    const { createPdfBytes } = await load()
    await expect(
      createPdfBytes('<p>x</p>', {
        pageSize: 'A4',
        orientation: 'portrait',
        marginMm: 20,
      }),
    ).rejects.toMatchObject({ code: 'font-load-failed' })
  })

  it('wraps a pdfmake failure instead of swallowing it', async () => {
    pdfMakeMock.createPdf.mockReturnValue({
      getBuffer: vi.fn(async () => {
        throw new Error('layout exploded')
      }),
    })
    const { createPdfBytes } = await load()
    await expect(
      createPdfBytes('<p>x</p>', {
        pageSize: 'A4',
        orientation: 'portrait',
        marginMm: 20,
      }),
    ).rejects.toMatchObject({
      code: 'generation-failed',
      message: expect.stringContaining('layout exploded'),
    })
  })
})

describe('IPC calls', () => {
  it('writes the bytes through the vault-confined command', async () => {
    invokeMock.mockResolvedValue('/vault/out.pdf')
    const { savePdfToVault } = await load()
    await expect(savePdfToVault('/vault', 'out.pdf', new Uint8Array([1, 2, 3]))).resolves.toBe(
      '/vault/out.pdf',
    )
    expect(invokeMock).toHaveBeenCalledWith('write_export_file', {
      vault_root: '/vault',
      path: 'out.pdf',
      base64: 'AQID',
    })
  })

  it('sends the bytes to the print command', async () => {
    invokeMock.mockResolvedValue({ job_id: 'Office-1', message: '' })
    const { printPdfBytes } = await load()
    await expect(printPdfBytes(new Uint8Array([1, 2, 3]))).resolves.toEqual({
      job_id: 'Office-1',
      message: '',
    })
    expect(invokeMock).toHaveBeenCalledWith('print_pdf', { base64: 'AQID' })
  })
})
