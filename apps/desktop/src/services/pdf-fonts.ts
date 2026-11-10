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
export const PDF_MATH_FONT = 'KaTeXMain'
export const PDF_MATH_ITALIC_FONT = 'KaTeXMathItalic'
/** KaTeX's AMS face: the relations its main face does not carry (`≳`, `≲`,
 *  `⩾`, `≦`, `★` …). A formula that writes `\gtrsim` produced a blank cell
 *  until this face was bundled — the character exists in no other one. */
export const PDF_MATH_AMS_FONT = 'KaTeXAMSFont'

export const PDF_FONT_FILES = {
  cjk: 'noto-sans-cjk-tc-big5.otf',
  latinRegular: 'inter-latin-regular.ttf',
  latinBold: 'inter-latin-bold.ttf',
  latinItalic: 'inter-latin-italic.ttf',
  latinBoldItalic: 'inter-latin-bold-italic.ttf',
  math: 'katex-main-regular.ttf',
  mathItalic: 'katex-math-italic.ttf',
  mathAms: 'katex-ams-regular.ttf',
} as const

/** Every file the export registers up front. The two math faces are NOT here:
 *  they are fetched on demand, by `ensureMathFonts`, only for a document that
 *  contains a formula — a note without math must not pay for them. */
export const PDF_FONT_FILE_LIST: readonly string[] = [
  PDF_FONT_FILES.cjk,
  PDF_FONT_FILES.latinRegular,
  PDF_FONT_FILES.latinBold,
  PDF_FONT_FILES.latinItalic,
  PDF_FONT_FILES.latinBoldItalic,
]

/** The faces a document containing formulas needs on top of the base set. */
export const PDF_MATH_FONT_FILE_LIST: readonly string[] = [
  PDF_FONT_FILES.math,
  PDF_FONT_FILES.mathItalic,
  PDF_FONT_FILES.mathAms,
]

/** The code points KaTeX Main draws, as inclusive ranges. Measured from the
 *  bundled file, not assumed: the subset covers Latin, punctuation, Greek
 *  capitals and the operator blocks, and stops well short of "all of Unicode".
 *  A character outside these ranges must be routed elsewhere or it renders as
 *  a blank cell. */
const MATH_MAIN_RANGES: ReadonlyArray<readonly [number, number]> = [
  [0x0020, 0x005f], [0x0061, 0x007e], [0x00a0, 0x00a0], [0x00a3, 0x00a3], [0x00a7, 0x00a8],
  [0x00ac, 0x00ac], [0x00b0, 0x00b1], [0x00b6, 0x00b6], [0x00b8, 0x00b8], [0x00c6, 0x00c6],
  [0x00d7, 0x00d8], [0x00df, 0x00df], [0x00e6, 0x00e6], [0x00f7, 0x00f8], [0x0131, 0x0131],
  [0x0152, 0x0153], [0x0237, 0x0237], [0x02c6, 0x02c7], [0x02c9, 0x02cb], [0x02d8, 0x02da],
  [0x02dc, 0x02dd], [0x0393, 0x0394], [0x0398, 0x0398], [0x039b, 0x039b], [0x039e, 0x039e],
  [0x03a0, 0x03a0], [0x03a3, 0x03a3], [0x03a5, 0x03a6], [0x03a8, 0x03a9], [0x2002, 0x2006],
  [0x2009, 0x200a], [0x2013, 0x2014], [0x2018, 0x2019], [0x201c, 0x201d], [0x2020, 0x2021],
  [0x2026, 0x2026], [0x2032, 0x2032], [0x20d7, 0x20d7], [0x210f, 0x210f], [0x2111, 0x2111],
  [0x2113, 0x2113], [0x2118, 0x2118], [0x211c, 0x211c], [0x2135, 0x2135], [0x2190, 0x2199],
  [0x21a6, 0x21a6], [0x21a9, 0x21aa], [0x21bc, 0x21bd], [0x21c0, 0x21c1], [0x21cc, 0x21cc],
  [0x21d0, 0x21d5], [0x2200, 0x2200], [0x2202, 0x2203], [0x2205, 0x2205], [0x2207, 0x2208],
  [0x220b, 0x220b], [0x2212, 0x2213], [0x2215, 0x221a], [0x221d, 0x221e], [0x2220, 0x2220],
  [0x2223, 0x2223], [0x2225, 0x2225], [0x2227, 0x222b], [0x223c, 0x223c], [0x2240, 0x2240],
  [0x2243, 0x2243], [0x2245, 0x2245], [0x2248, 0x2248], [0x224d, 0x224d], [0x2250, 0x2250],
  [0x2261, 0x2261], [0x2264, 0x2265], [0x226a, 0x226b], [0x227a, 0x227b], [0x2282, 0x2283],
  [0x2286, 0x2287], [0x228e, 0x228e], [0x2291, 0x2299], [0x22a2, 0x22a5], [0x22a8, 0x22a8],
  [0x22c4, 0x22c6], [0x22c8, 0x22c8], [0x22ee, 0x22ef], [0x22f1, 0x22f1], [0x2308, 0x230b],
  [0x2322, 0x2323], [0x23b0, 0x23b1], [0x25b3, 0x25b3], [0x25b9, 0x25b9], [0x25bd, 0x25bd],
  [0x25c3, 0x25c3], [0x25ef, 0x25ef], [0x2660, 0x2663], [0x266d, 0x266f], [0x27e8, 0x27e9],
  [0x27ee, 0x27ef], [0x27f5, 0x27fa], [0x27fc, 0x27fc], [0x2a3f, 0x2a3f], [0x2aaf, 0x2ab0],
  [0xe020, 0xe020],
]

/** The code points KaTeX Math Italic draws: ASCII letters and digits, and the
 *  Greek that variables need. This is the face a reader expects for `p`, `K`,
 *  `σ` and `μ` — TeX sets variables in an italic math face. */
const MATH_ITALIC_RANGES: ReadonlyArray<readonly [number, number]> = [
  [0x0020, 0x0020], [0x0030, 0x0039], [0x0041, 0x005a], [0x0061, 0x007a], [0x00a0, 0x00a0],
  [0x0393, 0x0394], [0x0398, 0x0398], [0x039b, 0x039b], [0x039e, 0x039e], [0x03a0, 0x03a0],
  [0x03a3, 0x03a3], [0x03a5, 0x03a6], [0x03a8, 0x03a9], [0x03b1, 0x03c9], [0x03d1, 0x03d1],
  [0x03d5, 0x03d6], [0x03f1, 0x03f1], [0x03f5, 0x03f5], [0xe131, 0xe131], [0xe237, 0xe237],
]

/** The code points KaTeX AMS draws. Its coverage is the thin end of the
 *  mathematical operators the other faces leave out; measured from the file. */
const MATH_AMS_RANGES: ReadonlyArray<readonly [number, number]> = [
  [0x0020, 0x0020], [0x0041, 0x005a], [0x006b, 0x006b], [0x00a0, 0x00a0], [0x00a5, 0x00a5],
  [0x00ae, 0x00ae], [0x00f0, 0x00f0], [0x0127, 0x0127], [0x02c6, 0x02c6], [0x02dc, 0x02dc],
  [0x0302, 0x0303], [0x03dd, 0x03dd], [0x03f0, 0x03f0], [0x2035, 0x2035], [0x210f, 0x210f],
  [0x2127, 0x2127], [0x2132, 0x2132], [0x2136, 0x2138], [0x2141, 0x2141], [0x2190, 0x2190],
  [0x2192, 0x2192], [0x219a, 0x219b], [0x219e, 0x219e], [0x21a0, 0x21a0], [0x21a2, 0x21a3],
  [0x21ab, 0x21ae], [0x21b0, 0x21b1], [0x21b6, 0x21b7], [0x21ba, 0x21bb], [0x21be, 0x21bf],
  [0x21c2, 0x21c4], [0x21c6, 0x21cf], [0x21da, 0x21db], [0x21dd, 0x21dd], [0x21e0, 0x21e0],
  [0x21e2, 0x21e2], [0x2201, 0x2201], [0x2204, 0x2205], [0x220d, 0x220d], [0x2212, 0x2212],
  [0x2214, 0x2214], [0x2216, 0x2216], [0x221d, 0x221d], [0x2220, 0x2226], [0x2234, 0x2235],
  [0x223c, 0x223d], [0x2241, 0x2242], [0x2246, 0x2246], [0x2248, 0x2248], [0x224a, 0x224a],
  [0x224e, 0x224f], [0x2251, 0x2253], [0x2256, 0x2257], [0x225c, 0x225c], [0x2266, 0x2269],
  [0x226c, 0x226c], [0x226e, 0x2273], [0x2276, 0x2277], [0x227c, 0x2281], [0x2288, 0x228b],
  [0x228f, 0x2290], [0x229a, 0x229b], [0x229d, 0x22a1], [0x22a8, 0x22aa], [0x22ac, 0x22af],
  [0x22b2, 0x22b5], [0x22b8, 0x22b8], [0x22ba, 0x22bc], [0x22c5, 0x22c5], [0x22c7, 0x22c7],
  [0x22c9, 0x22d4], [0x22d6, 0x22db], [0x22de, 0x22e1], [0x22e6, 0x22ed], [0x2322, 0x2323],
  [0x24c8, 0x24c8], [0x250c, 0x250c], [0x2510, 0x2510], [0x2514, 0x2514], [0x2518, 0x2518],
  [0x2571, 0x2572], [0x25a0, 0x25a1], [0x25b2, 0x25b3], [0x25b6, 0x25b6], [0x25bc, 0x25bd],
  [0x25c0, 0x25c0], [0x25ca, 0x25ca], [0x2605, 0x2605], [0x2713, 0x2713], [0x2720, 0x2720],
  [0x29eb, 0x29eb], [0x2a5e, 0x2a5e], [0x2a7d, 0x2a7e], [0x2a85, 0x2a8c], [0x2a95, 0x2a96],
  [0x2ab5, 0x2aba], [0x2ac5, 0x2ac6], [0x2acb, 0x2acc], [0xe006, 0xe009], [0xe00c, 0xe011],
  [0xe016, 0xe01b],
]

function inRanges(codePoint: number, ranges: ReadonlyArray<readonly [number, number]>): boolean {
  // Binary search: a formula is measured character by character, and a linear
  // scan over a hundred ranges per glyph is the kind of cost that turns a
  // page of equations into a visible pause.
  let low = 0
  let high = ranges.length - 1
  while (low <= high) {
    const mid = (low + high) >> 1
    const [start, end] = ranges[mid]!
    if (codePoint < start) high = mid - 1
    else if (codePoint > end) low = mid + 1
    else return true
  }
  return false
}

/** Marks only the CJK face carries in this build. `≠`, `·`, `″` and `℃` are
 *  absent from both KaTeX faces, and `∑`/`∏` live only in its Size fonts,
 *  which are not bundled — so these route to Noto, which has all of them. */
const CJK_MATH_MARKS = new Set([0x2260, 0x00b7, 0x2033, 0x2103, 0x2211, 0x220f])

/**
 * The face a math character must be set in.
 *
 * `italic` is the caller's TeX-level decision (a variable is italic, an
 * operator is not), and it only decides between the two KaTeX faces: a symbol
 * cannot be italic even inside an italic branch, because the italic face has
 * no operators at all.
 */
export function mathFontFor(codePoint: number, italic: boolean): string {
  if (CJK_MATH_MARKS.has(codePoint)) return PDF_CJK_FONT
  if (italic && inRanges(codePoint, MATH_ITALIC_RANGES)) return PDF_MATH_ITALIC_FONT
  if (inRanges(codePoint, MATH_MAIN_RANGES)) return PDF_MATH_FONT
  if (inRanges(codePoint, MATH_AMS_RANGES)) return PDF_MATH_AMS_FONT
  // Anything the math faces do not draw: the CJK subset is the widest face in
  // the export and carries Greek, arrows and most operators the other four
  // lack. A character none of them has at least fails visibly in one place
  // rather than silently in the middle of a formula.
  return PDF_CJK_FONT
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
/** The Latin block itself. Everything above it that Inter still carries lives
 *  in {@link LATIN_EXTRA_RANGES}, so each range has exactly one owner. */
function isLatin(codePoint: number): boolean {
  return codePoint <= 0x024f
}

/**
 * The Unicode characters a note writes instead of typing LaTeX: superscript and
 * subscript digits and signs (`10⁻¹⁰`, `m³`), written directly or produced by
 * the editor's own math input.
 *
 * No bundled face has them — measured, not assumed: Inter, the CJK subset and
 * both KaTeX faces all report them missing — so they are drawn as ordinary
 * digits with pdfmake's own sup/sub, which the engine lays out at 0.58× and
 * offsets from the baseline. That is the same rendering the math walker uses
 * for `p_1^2`, so a `10⁻¹⁰` in a sentence and one in a formula look alike.
 */
const SUPERSCRIPT: Record<string, string> = {
  '⁰': '0', '¹': '1', '²': '2', '³': '3', '⁴': '4',
  '⁵': '5', '⁶': '6', '⁷': '7', '⁸': '8', '⁹': '9',
  '⁺': '+', '⁻': '-', '⁼': '=', '⁽': '(', '⁾': ')',
  'ⁿ': 'n', 'ⁱ': 'i',
}
const SUBSCRIPT: Record<string, string> = {
  '₀': '0', '₁': '1', '₂': '2', '₃': '3', '₄': '4',
  '₅': '5', '₆': '6', '₇': '7', '₈': '8', '₉': '9',
  '₊': '+', '₋': '-', '₌': '=', '₍': '(', '₎': ')',
}

/** One run of text set in one face. */
export interface PdfTextRun {
  text: string
  font: string
  /** True when the run is a character with no glyph anywhere in this build and
   *  was replaced by its plain equivalent; the run is then set as a
   *  superscript or subscript by the caller. */
  script?: 'sup' | 'sub'
}

/** Code points Inter carries outside the Latin block. Measured from the file:
 *  the Latin ranges themselves are complete, but `−` (U+2212), `⁄`, `€`,
 *  `‰` and a handful of spacing marks and combining accents sit above U+024F.
 *  Routing those to Noto put them in a face that has none of them — the
 *  minus sign in `(2−α)/α` vanished from the exported PDF that way. */
const LATIN_EXTRA_RANGES: ReadonlyArray<readonly [number, number]> = [
  [0x02bb, 0x02bc],
  [0x02c6, 0x02c6],
  [0x02da, 0x02da],
  [0x02dc, 0x02dc],
  [0x0300, 0x0301],
  [0x0303, 0x0304],
  [0x0308, 0x0309],
  [0x0323, 0x0323],
  [0x2002, 0x2003],
  [0x2009, 0x2009],
  [0x200b, 0x200b],
  [0x2013, 0x2014],
  [0x2018, 0x201b],
  [0x201c, 0x201f],
  [0x2022, 0x2022],
  [0x2026, 0x2026],
  [0x2032, 0x2033],
  [0x2039, 0x203a],
  [0x2044, 0x2044],
  [0x20ac, 0x20ac],
  [0x2122, 0x2122],
  [0x2191, 0x2191],
  [0x2193, 0x2193],
  [0x2212, 0x2212],
  [0xfeff, 0xfeff],
]

/** The face for one body character. Inter carries the Latin ranges and the
 *  small extra set above; everything else goes to Noto, which is what makes
 *  `≈ ≤ ≥ ≠ ∞ →` draw at all — they sit outside both Inter's Latin ranges and
 *  its extra set, and are present in the CJK subset. */
function runFont(codePoint: number): string {
  if (isLatin(codePoint)) return PDF_LATIN_FONT
  if (inRanges(codePoint, LATIN_EXTRA_RANGES)) return PDF_LATIN_FONT
  return PDF_CJK_FONT
}

/** Split text into the runs one face can set, in order. */
export function pdfTextRuns(text: string): PdfTextRun[] {
  const runs: PdfTextRun[] = []
  const push = (piece: string, font: string, script?: 'sup' | 'sub'): void => {
    if (piece === '') return
    const last = runs[runs.length - 1]
    if (last && last.font === font && (last.script ?? '') === (script ?? '')) last.text += piece
    else runs.push({ text: piece, font, ...(script ? { script } : {}) })
  }
  for (const character of text) {
    const superDigit = SUPERSCRIPT[character]
    if (superDigit !== undefined) {
      push(superDigit, runFont(superDigit.codePointAt(0) ?? 0), 'sup')
      continue
    }
    const subDigit = SUBSCRIPT[character]
    if (subDigit !== undefined) {
      push(subDigit, runFont(subDigit.codePointAt(0) ?? 0), 'sub')
      continue
    }
    const codePoint = character.codePointAt(0) ?? 0
    push(character, runFont(codePoint))
  }
  return runs
}
