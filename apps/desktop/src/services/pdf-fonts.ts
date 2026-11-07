/**
 * The two faces a PDF may use, and the rule that chooses between them.
 *
 * The bundled CJK face is Noto Sans CJK TC, subset to the union of GB2312 and
 * Big5: Han, kana, Greek and Cyrillic, simplified and traditional. Its cmap
 * starts after ASCII (the Latin half of the document is set in Inter, and a
 * mixed run becomes a pdfmake text array with one entry per face). An earlier
 * GB2312-only subset had no traditional characters at all, so a zh-Hant note
 * exported as blank cells; Big5 coverage is what closes that.
 *
 * The files are static instances, not the variable WOFF2 files: PDFKit parses a
 * variable WOFF2 for metrics but embeds a subset whose glyphs render empty.
 */
export const PDF_CJK_FONT = 'NotoSansCJKtc'
export const PDF_LATIN_FONT = 'InterLatin'

export const PDF_FONT_FILES = {
  cjk: 'noto-sans-cjk-tc-big5.otf',
  latinRegular: 'inter-latin-regular.ttf',
  latinBold: 'inter-latin-bold.ttf',
  latinItalic: 'inter-latin-italic.ttf',
  latinBoldItalic: 'inter-latin-bold-italic.ttf',
} as const

/** Every file the export registers, once each. */
export const PDF_FONT_FILE_LIST: readonly string[] = [
  PDF_FONT_FILES.cjk,
  PDF_FONT_FILES.latinRegular,
  PDF_FONT_FILES.latinBold,
  PDF_FONT_FILES.latinItalic,
  PDF_FONT_FILES.latinBoldItalic,
]

/** One run of text set in one face. */
export interface PdfTextRun {
  text: string
  font: string
}

/**
 * Whether this code point belongs to the Latin face.
 *
 * Basic Latin and Latin-1/Extended-A cover words, digits, spaces and the
 * punctuation a writer types directly. The listed general-punctuation marks are
 * the ones the Inter subset actually carries (dashes, curly quotes, bullet,
 * ellipsis, primes, guillemets, euro); routing an uncovered mark to Inter would
 * trade a blank CJK glyph for a blank Latin one, so everything else stays with
 * the CJK face.
 */
function isLatin(codePoint: number): boolean {
  if (codePoint <= 0x024f) return true
  if (codePoint >= 0x2013 && codePoint <= 0x2014) return true
  if (codePoint >= 0x2018 && codePoint <= 0x201a) return true
  if (codePoint >= 0x201c && codePoint <= 0x201e) return true
  if (codePoint === 0x2022 || codePoint === 0x2026) return true
  if (codePoint >= 0x2032 && codePoint <= 0x2033) return true
  if (codePoint >= 0x2039 && codePoint <= 0x203a) return true
  if (codePoint === 0x20ac) return true
  return false
}

/** Split text into the runs one face can set, in order. */
export function pdfTextRuns(text: string): PdfTextRun[] {
  const runs: PdfTextRun[] = []
  for (const character of text) {
    const font = isLatin(character.codePointAt(0) ?? 0) ? PDF_LATIN_FONT : PDF_CJK_FONT
    const last = runs[runs.length - 1]
    if (last && last.font === font) last.text += character
    else runs.push({ text: character, font })
  }
  return runs
}
