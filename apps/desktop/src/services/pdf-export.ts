/**
 * PDF bytes inside the app, with no print dialog in the loop.
 *
 * pdfmake and the PDFKit stack behind it are large and are wanted only when a
 * user asks for a preview or a saved PDF, so both are reached through dynamic
 * `import()` from inside {@link createPdfBytes}; nothing here is imported by a
 * startup module. The bundled CJK font is fetched for the same reason — the
 * 2.2 MB TTF is a cost this path pays only when it is used.
 *
 * Two faces are registered: a static Inter instance for Latin text and a static
 * Noto Sans CJK TC instance for everything else, subset to GB2312 plus Big5 so
 * both simplified and traditional Hanzi are covered. The CJK subset's cmap has
 * no ASCII, so a one-font document drew Latin as glyph 0; the walker splits
 * each text node into runs and names the face per run. Both files are static
 * instances rather than the UI's variable WOFF2 files: PDFKit can read a
 * variable WOFF2 for metrics, but the glyphs it embeds from one render empty.
 *
 * Korean is the one known gap. The bundled CJK subset has no Hangul
 * syllables, and PDFKit would draw empty boxes rather than fail loudly, so
 * {@link createPdfBytes} refuses a document that contains Hangul with a
 * visible, actionable error instead of shipping tofu.
 */
import { invoke } from '@tauri-apps/api/core'
import type { TDocumentDefinitions, TFontDictionary, TVirtualFileSystem } from 'pdfmake/interfaces'
import { htmlToPdfContent } from './pdf-html'
import {
  PDF_CJK_FONT,
  PDF_FONT_FILE_LIST,
  PDF_FONT_FILES,
  PDF_LATIN_FONT,
  PDF_MATH_AMS_FONT,
  PDF_MATH_FONT,
  PDF_MATH_FONT_FILE_LIST,
  PDF_MATH_ITALIC_FONT,
} from './pdf-fonts'
import {
  clampMarginMm,
  pageSizeMm,
  type ExportOrientation,
  type ExportPageSize,
} from './export-page'

/** PDF points per millimetre (72 / 25.4). The paper sizes and the margins are
 *  stored in millimetres; pdfmake takes points. */
export const MM_TO_PT = 2.834645669

/** Hangul syllables, Jamo and compatibility Jamo. The bundled subset covers
 *  Chinese and kana but none of these blocks. */
const HANGUL_RANGES = /[\u1100-\u11FF\u3130-\u318F\uA960-\uA97F\uAC00-\uD7AF\uD7B0-\uD7FF]/

/** Why a PDF could not be produced, kept apart because each one has a
 *  different next move for the user. */
export type PdfExportErrorCode = 'hangul-unsupported' | 'font-load-failed' | 'generation-failed'

export class PdfExportError extends Error {
  readonly code: PdfExportErrorCode

  constructor(code: PdfExportErrorCode, message: string, options?: { cause?: unknown }) {
    super(message, options)
    this.name = 'PdfExportError'
    this.code = code
  }
}

export interface PdfExportOptions {
  pageSize: ExportPageSize
  orientation: ExportOrientation
  /** Uniform margin on all four sides, in millimetres. */
  marginMm: number
  /** PDF metadata title. The visible document does not repeat it. */
  title?: string
}

/** The paper in points. Landscape swaps the two sides, exactly as
 *  `@page { size: A4 landscape }` does — the paper is not re-quoted. */
export function pageSizePt(
  size: ExportPageSize,
  orientation: ExportOrientation,
): { width: number; height: number } {
  const mm = pageSizeMm(size)
  return orientation === 'landscape'
    ? { width: mm.height * MM_TO_PT, height: mm.width * MM_TO_PT }
    : { width: mm.width * MM_TO_PT, height: mm.height * MM_TO_PT }
}

/** True when the text has a character this build's font cannot draw. */
export function containsHangul(text: string): boolean {
  return HANGUL_RANGES.test(text)
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

/** The pdfmake API this module uses. The browser build is a singleton with
 *  default-less CommonJS exports, so the shape is named here rather than
 *  borrowed from the package's `index.d.ts`, which describes the Node build. */
interface PdfMakeApi {
  addVirtualFileSystem(vfs: TVirtualFileSystem): void
  addFonts(fonts: TFontDictionary): void
  createPdf(definition: TDocumentDefinitions): { getBuffer(): Promise<unknown> }
}

function moduleDefault<T>(module: unknown): T {
  const candidate = module as { default?: T }
  return (candidate.default ?? module) as T
}

/**
 * The font, base64, as pdfmake's virtual filesystem wants it.
 *
 * `document.baseURI` and not a leading `/fonts/...`: the packaged app serves
 * the renderer from an application origin, and the dev server from another;
 * resolving against the document's own URL is the form that works in both.
 */
async function loadFontBase64(file: string): Promise<string> {
  const url = new URL(`fonts/${file}`, document.baseURI).toString()
  let response: Response
  try {
    response = await fetch(url)
  } catch (error) {
    throw new PdfExportError(
      'font-load-failed',
      `Could not load the PDF font (${url}): ${errorMessage(error)}`,
      { cause: error },
    )
  }
  if (!response.ok) {
    throw new PdfExportError(
      'font-load-failed',
      `Could not load the PDF font (${url}): the server answered ${response.status}.`,
    )
  }
  return bytesToBase64(new Uint8Array(await response.arrayBuffer()))
}

/** One load, shared by every export in the session. A failed load clears the
 *  cache so the next attempt is a real attempt rather than a cached rejection. */
let pdfMakePromise: Promise<PdfMakeApi> | null = null

/** Whether the two math faces have been registered on the shared instance.
 *  They are fetched only for a document that contains a formula: a note
 *  without math must not pay 85 KB of TrueType for it. */
let mathFontsRegistered = false

/**
 * Register the math faces on demand.
 *
 * `addFonts` and `addVirtualFileSystem` merge into the instance, so this can
 * run after the base faces on the first document that needs it. The flag is
 * set only on success: a failed fetch has to be retried, not remembered.
 */
async function ensureMathFonts(pdfMake: PdfMakeApi): Promise<void> {
  if (mathFontsRegistered) return
  const files = PDF_MATH_FONT_FILE_LIST
  const fonts = await Promise.all(
    files.map(async (file) => [file, await loadFontBase64(file)] as const),
  )
  pdfMake.addVirtualFileSystem(Object.fromEntries(fonts))
  pdfMake.addFonts({
    // KaTeX Main: the upright face for operators, digits and punctuation. It
    // has no Greek lower case and no bold/italic variants, so each style maps
    // to the one instance rather than to a file that is not bundled.
    [PDF_MATH_FONT]: {
      normal: PDF_FONT_FILES.math,
      bold: PDF_FONT_FILES.math,
      italics: PDF_FONT_FILES.math,
      bolditalics: PDF_FONT_FILES.math,
    },
    // KaTeX Math Italic: the variable face. It carries the Greek letters
    // (σ, μ, λ …) that neither Inter nor Main has.
    [PDF_MATH_ITALIC_FONT]: {
      normal: PDF_FONT_FILES.mathItalic,
      bold: PDF_FONT_FILES.mathItalic,
      italics: PDF_FONT_FILES.mathItalic,
      bolditalics: PDF_FONT_FILES.mathItalic,
    },
    // KaTeX AMS: the relations the other two do not carry. `≳` and `≲` are in
    // this file and nowhere else in the bundle, and a formula that writes
    // `\gtrsim` rendered as a blank cell without it.
    [PDF_MATH_AMS_FONT]: {
      normal: PDF_FONT_FILES.mathAms,
      bold: PDF_FONT_FILES.mathAms,
      italics: PDF_FONT_FILES.mathAms,
      bolditalics: PDF_FONT_FILES.mathAms,
    },
  })
  mathFontsRegistered = true
}

async function loadPdfMake(): Promise<PdfMakeApi> {
  if (!pdfMakePromise) {
    pdfMakePromise = (async () => {
      const [pdfMakeModule, vfsModule] = await Promise.all([
        import('pdfmake/build/pdfmake'),
        import('pdfmake/build/vfs_fonts'),
      ])
      const pdfMake = moduleDefault<PdfMakeApi>(pdfMakeModule)
      const vfs = moduleDefault<TVirtualFileSystem>(vfsModule)
      // The default VFS carries Roboto, which pdfmake's stylesheet names before
      // our font is selected; registering it costs nothing at runtime beyond
      // the memory it already occupied, and keeps a stray no-font content item
      // from throwing. The CJK face is added under its own name on top.
      pdfMake.addVirtualFileSystem(vfs)
      // Every face the walker may name. The CJK subset has no Latin letters;
      // the Latin subset is a static Inter instance, because PDFKit embeds a
      // variable WOFF2 in a form whose glyphs render empty.
      const fonts = await Promise.all(
        PDF_FONT_FILE_LIST.map(async (file) => [file, await loadFontBase64(file)] as const),
      )
      pdfMake.addVirtualFileSystem(Object.fromEntries(fonts))
      pdfMake.addFonts({
        [PDF_LATIN_FONT]: {
          normal: PDF_FONT_FILES.latinRegular,
          bold: PDF_FONT_FILES.latinBold,
          italics: PDF_FONT_FILES.latinItalic,
          bolditalics: PDF_FONT_FILES.latinBoldItalic,
        },
        // One CJK face for every weight: the subset has a single instance, and
        // a second embedded copy would double the output for a face this
        // document does not need.
        [PDF_CJK_FONT]: {
          normal: PDF_FONT_FILES.cjk,
          bold: PDF_FONT_FILES.cjk,
          italics: PDF_FONT_FILES.cjk,
          bolditalics: PDF_FONT_FILES.cjk,
        },
      })
      return pdfMake
    })().catch((error) => {
      pdfMakePromise = null
      throw error
    })
  }
  return pdfMakePromise
}

/**
 * The document, as PDF bytes. Nothing is printed and nothing is saved: the
 * caller owns the destination, which is what lets the preview and the Save
 * button share exactly one rendering path.
 */
export async function createPdfBytes(html: string, options: PdfExportOptions): Promise<Uint8Array> {
  const paper = pageSizePt(options.pageSize, options.orientation)
  const margin = clampMarginMm(options.marginMm) * MM_TO_PT
  const converted = htmlToPdfContent(html, {
    contentWidthPt: Math.max(1, paper.width - margin * 2),
    contentHeightPt: Math.max(1, paper.height - margin * 2),
  })

  if (containsHangul(converted.plainText)) {
    throw new PdfExportError(
      'hangul-unsupported',
      'This build does not bundle a Korean font. Korean text would print as empty boxes; ' +
        'save the note as HTML, or remove the Korean text before exporting a PDF.',
    )
  }

  let pdfMake: PdfMakeApi
  try {
    pdfMake = await loadPdfMake()
  } catch (error) {
    if (error instanceof PdfExportError) throw error
    throw new PdfExportError(
      'generation-failed',
      `Could not load the PDF engine: ${errorMessage(error)}`,
      { cause: error },
    )
  }
  if (converted.hasMath) {
    try {
      await ensureMathFonts(pdfMake)
    } catch (error) {
      throw new PdfExportError(
        'font-load-failed',
        `Could not load the PDF math font: ${errorMessage(error)}`,
        { cause: error },
      )
    }
  }

  const definition: TDocumentDefinitions = {
    pageSize: { width: paper.width, height: paper.height },
    pageMargins: [margin, margin, margin, margin],
    defaultStyle: {
      font: PDF_LATIN_FONT,
      fontSize: 11,
      lineHeight: 1.35,
      color: '#222222',
    },
    ...(options.title ? { info: { title: options.title } } : {}),
    // An empty note still has a valid page; an empty array makes pdfmake
    // produce a document with no pages at all.
    content: converted.content.length > 0 ? converted.content : [{ text: '' }],
  }

  try {
    return toBytes(await pdfMake.createPdf(definition).getBuffer())
  } catch (error) {
    if (error instanceof PdfExportError) throw error
    throw new PdfExportError(
      'generation-failed',
      `Could not generate the PDF: ${errorMessage(error)}`,
      { cause: error },
    )
  }
}

/** pdfmake 0.3 answers `getBuffer()` with a promise; the value is a Node
 *  `Buffer` in its Node build and the browser bundle's polyfill in this one.
 *  Both are byte views, and every shape is copied so the caller cannot alias
 *  pdfmake's internal pool. */
function toBytes(value: unknown): Uint8Array {
  if (value instanceof Uint8Array) return new Uint8Array(value)
  if (value instanceof ArrayBuffer) return new Uint8Array(value)
  if (ArrayBuffer.isView(value)) {
    return new Uint8Array(value.buffer, value.byteOffset, value.byteLength).slice()
  }
  if (value && typeof value === 'object' && 'buffer' in value) {
    const buffer = (value as { buffer?: unknown }).buffer
    if (buffer instanceof ArrayBuffer) return new Uint8Array(buffer)
  }
  throw new PdfExportError('generation-failed', 'pdfmake returned no binary buffer.')
}

/** Base64 for the IPC hop. `String.fromCharCode` in chunks because spreading
 *  two million bytes into one call overflows the argument list. */
export function bytesToBase64(bytes: Uint8Array): string {
  const chunks: string[] = []
  const CHUNK = 0x8000
  for (let offset = 0; offset < bytes.length; offset += CHUNK) {
    chunks.push(String.fromCharCode(...bytes.subarray(offset, offset + CHUNK)))
  }
  return btoa(chunks.join(''))
}

/**
 * Write the PDF into the opened vault.
 *
 * The command is vault-confined exactly like the text saves, so the caller
 * must have checked the destination with the same rule the rest of the export
 * path uses. The backend still resolves the path itself — this is the second
 * check, not the only one.
 */
export async function savePdfToVault(
  vaultRoot: string,
  path: string,
  bytes: Uint8Array,
): Promise<string> {
  return invoke<string>('write_export_file', {
    vault_root: vaultRoot,
    path,
    base64: bytesToBase64(bytes),
  })
}

export interface PdfPrintResult {
  /** CUPS's job id when `lp` reported one; `null` when it printed without one. */
  job_id: string | null
  /** `lp`'s own stdout, shown when no id could be parsed. */
  message: string
}

/** Send the PDF to CUPS's default printer. The backend owns the temp file and
 *  the `lp` invocation; the window never shells out. */
export async function printPdfBytes(bytes: Uint8Array): Promise<PdfPrintResult> {
  return invoke<PdfPrintResult>('print_pdf', { base64: bytesToBase64(bytes) })
}
