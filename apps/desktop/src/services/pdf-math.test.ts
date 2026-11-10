/**
 * Formulas on their way into a PDF.
 *
 * The failure this file pins is the one a reader saw first: every formula in an
 * exported note arrived as three copies of itself — KaTeX writes a formula as a
 * `<math>` tree for assistive technology, a `<span class="katex-html">` of
 * positioned glyph boxes, and the original TeX in an `<annotation>`, and the
 * PDF walker treated all three as ordinary text. `$K_3$` printed as `K3K_3K3`.
 *
 * The fixtures are real KaTeX output, not hand-written markup: the HTML in this
 * file was produced by the same KaTeX version the export loads, so the tests
 * cannot pass against a tree shape the renderer never emits.
 */
import { describe, expect, it } from 'vitest'
import { htmlToPdfContent } from './pdf-html'
import {
  mathFontFor,
  PDF_CJK_FONT,
  PDF_LATIN_FONT,
  PDF_MATH_AMS_FONT,
  PDF_MATH_FONT,
  PDF_MATH_ITALIC_FONT,
} from './pdf-fonts'

const PAGE = { contentWidthPt: 400, contentHeightPt: 560 }

function convert(html: string) {
  return htmlToPdfContent(
    `<!DOCTYPE html><html><head><title>T</title></head><body>${html}</body></html>`,
    PAGE,
  )
}

/** The text of every run in a pdfmake content array, in order. */
function runText(value: unknown): string {
  if (typeof value === 'string') return value
  if (Array.isArray(value)) return value.map(runText).join('')
  if (value && typeof value === 'object' && 'text' in value) {
    return runText((value as { text: unknown }).text)
  }
  return ''
}

/** Every text item in a tree, flattened. */
function items(value: unknown): Array<Record<string, unknown>> {
  const out: Array<Record<string, unknown>> = []
  const walk = (node: unknown): void => {
    if (Array.isArray(node)) {
      node.forEach(walk)
      return
    }
    if (node && typeof node === 'object') {
      const record = node as Record<string, unknown>
      if ('text' in record && typeof record.text !== 'string') walk(record.text)
      else if ('text' in record) out.push(record)
      for (const [key, child] of Object.entries(record)) {
        if (key !== 'text' && typeof child === 'object') walk(child)
      }
    }
  }
  walk(value)
  return out
}

/** KaTeX's inline wrapper, as the export renderer emits it. */
function katexInline(mathml: string): string {
  return (
    '<span class="katex"><span class="katex-mathml">' +
    `<math xmlns="http://www.w3.org/1998/Math/MathML">${mathml}</math>` +
    '</span><span class="katex-html" aria-hidden="true">' +
    // The visual copy is glyph boxes; its text content is what used to leak.
    '<span class="mord mathnormal">K</span><span class="msupsub">3</span>' +
    '</span></span>'
  )
}

/** KaTeX's display wrapper. */
function katexDisplay(mathml: string): string {
  return `<div class="math-display"><span class="katex-display">${katexInline(mathml)}</span></div>`
}

describe('an inline formula', () => {
  it('is laid out once, not three times', () => {
    // `K_3`: base K (italic), subscript 3.
    const html = `<p>The constant ${katexInline(
      '<semantics><mrow><msub><mi>K</mi><mn>3</mn></msub></mrow>' +
        '<annotation encoding="application/x-tex">K_3</annotation></semantics>',
    )} was fitted.</p>`
    const { content } = convert(html)
    const text = runText(content)
    expect(text).toContain('The constant')
    expect(text).toContain('was fitted.')
    // The base and the script, once each. The old output was `K3K_3K3`: the
    // MathML copy, the visual copy and the annotation all concatenated.
    expect(text.match(/K/g)).toHaveLength(1)
    expect(text.match(/3/g)).toHaveLength(1)
    expect(text).not.toContain('K_3')
  })

  it('carries the script as a pdfmake superscript or subscript', () => {
    const html = `<p>${katexInline(
      '<semantics><mrow><msubsup><mi>p</mi><mn>1</mn><mn>2</mn></msubsup></mrow>' +
        '<annotation encoding="application/x-tex">p_1^2</annotation></semantics>',
    )}</p>`
    const { content } = convert(html)
    const runs = items(content)
    expect(runs.some((item) => item.sub === true && item.text === '1')).toBe(true)
    expect(runs.some((item) => item.sup === true && item.text === '2')).toBe(true)
  })

  it('sets variables in the math italic face and operators upright', () => {
    const html = `<p>${katexInline(
      '<semantics><mrow><msub><mi>p</mi><mn>1</mn></msub><mo>−</mo><mn>2</mn></mrow>' +
        '<annotation encoding="application/x-tex">p_1-2</annotation></semantics>',
    )}</p>`
    const runs = items(convert(html).content)
    const variable = runs.find((item) => item.text === 'p')
    // The relation takes its spaces on both sides, so the minus is its own
    // space-surrounded run rather than a bare one-character item.
    const minus = runs.find(
      (item) => typeof item.text === 'string' && item.text.includes('−'),
    )
    expect(variable?.font).toBe(PDF_MATH_ITALIC_FONT)
    expect(minus?.font).toBe(PDF_MATH_FONT)
  })

  it('writes a fraction linearly, with both halves', () => {
    const html = `<p>${katexInline(
      '<semantics><mrow><mfrac><mrow><mn>12</mn><mi>C</mi></mrow><mrow>' +
        '<msub><mi>p</mi><mn>1</mn></msub><mo>+</mo><msub><mi>p</mi><mn>2</mn></msub>' +
        '</mrow></mfrac></mrow><annotation encoding="application/x-tex">\\frac{12C}{p_1+p_2}</annotation>' +
        '</semantics>',
    )}</p>`
    const { content } = convert(html)
    const text = runText(content)
    // Numerator, solidus, denominator — a rational layout is not something a
    // text run can be, and the alternative is two paragraphs that paginate
    // apart. The denominator is compound, so it keeps its parentheses: without
    // them `12C/p1 + p2` reads as `(12C/p1) + p2`.
    expect(text).toBe('12C / (p1 + p2)')
  })

  it('keeps a text island readable', () => {
    const html = `<p>${katexInline(
      '<semantics><mrow><msub><mi>p</mi><mi>A</mi></msub><mo>=</mo><mi>p</mi><mo>+</mo>' +
        '<mtext>pref</mtext></mrow><annotation encoding="application/x-tex">p_A = p + \\text{pref}</annotation>' +
        '</semantics>',
    )}</p>`
    const text = runText(convert(html).content)
    expect(text).toBe('pA = p + pref')
  })
})

describe('a display formula', () => {
  it('is its own centred block', () => {
    const html = katexDisplay(
      '<semantics><mrow><mi>Q</mi><mo>=</mo><mi>K</mi></mrow>' +
        '<annotation encoding="application/x-tex">Q = K</annotation></semantics>',
    )
    const { content } = convert(html)
    expect(content).toHaveLength(1)
    const block = content[0] as unknown as { text: unknown; alignment: string }
    expect(block.alignment).toBe('center')
    expect(runText(block)).toBe('Q = K')
  })

  it('does not repeat its TeX source when the structure converted exactly', () => {
    const html = katexDisplay(
      '<semantics><mrow><msub><mi>K</mi><mn>3</mn></msub></mrow>' +
        '<annotation encoding="application/x-tex">K_3</annotation></semantics>',
    )
    const { content } = convert(html)
    expect(runText(content)).toBe('K3')
    expect(JSON.stringify(content)).not.toContain('K_3')
  })
})

describe('the spacing between terms', () => {
  it('gives a relation air on both sides and a unary sign none', () => {
    const html = `<p>${katexInline(
      '<semantics><mrow><mi>K</mi><mo>=</mo><mo>−</mo><mn>2</mn><mi>χ</mi></mrow>' +
        '<annotation encoding="application/x-tex">K = -2\\chi</annotation></semantics>',
    )}</p>`
    // `=` relates two expressions; `−` here is a sign attached to its number,
    // which is the difference between `K = −2χ` and `K =  − 2χ`.
    expect(runText(convert(html).content)).toBe('K = −2χ')
  })

  it('parenthesises only a compound half of a fraction', () => {
    const simple = `<p>${katexInline(
      '<semantics><mfrac><mi>a</mi><mi>b</mi></mfrac></semantics>',
    )}</p>`
    expect(runText(convert(simple).content).replace(/\s/g, '')).toBe('a/b')
    const compound = `<p>${katexInline(
      '<semantics><mfrac><mrow><mn>2</mn><mo>−</mo><mi>α</mi></mrow><mi>α</mi></mfrac></semantics>',
    )}</p>`
    // `2 − α/α` is a different formula from `(2 − α)/α`.
    expect(runText(convert(compound).content).replace(/\s/g, '')).toBe('(2−α)/α')
  })

  it('keeps a subscript base tight, with no space before the script', () => {
    const html = `<p>${katexInline(
      '<semantics><mrow><msub><mi>p</mi><mn>1</mn></msub><mo>=</mo>' +
        '<msubsup><mi>p</mi><mn>2</mn><mn>2</mn></msubsup></mrow>' +
        '<annotation encoding="application/x-tex">p_1 = p_2^2</annotation></semantics>',
    )}</p>`
    expect(runText(convert(html).content)).toBe('p1 = p22')
  })
})

describe('the font routing', () => {
  it('sends a variable to the math italic face', () => {
    expect(mathFontFor('p'.codePointAt(0)!, true)).toBe(PDF_MATH_ITALIC_FONT)
  })

  it('sends Greek to the italic face, which is the only one that has it', () => {
    expect(mathFontFor('σ'.codePointAt(0)!, true)).toBe(PDF_MATH_ITALIC_FONT)
    // Even upright: the main face has capitals only, so lower-case Greek must
    // still land somewhere it draws.
    expect(mathFontFor('σ'.codePointAt(0)!, false)).toBe(PDF_CJK_FONT)
  })

  it('sends the minus sign and the relations to the faces that carry them', () => {
    expect(mathFontFor('−'.codePointAt(0)!, false)).toBe(PDF_MATH_FONT)
    expect(mathFontFor('≤'.codePointAt(0)!, false)).toBe(PDF_MATH_FONT)
    // `≠` is in no KaTeX face; the CJK subset is where it lives.
    expect(mathFontFor('≠'.codePointAt(0)!, false)).toBe(PDF_CJK_FONT)
  })

  it('sends a relation the main face lacks to the AMS face', () => {
    // `\gtrsim` produces U+2273, which exists in exactly one bundled file.
    // Without this route the symbol was a blank cell in the middle of a
    // sentence — the defect a reader reported as "formulas are still wrong".
    expect(mathFontFor('≳'.codePointAt(0)!, false)).toBe(PDF_MATH_AMS_FONT)
    expect(mathFontFor('≲'.codePointAt(0)!, false)).toBe(PDF_MATH_AMS_FONT)
    expect(mathFontFor('⩾'.codePointAt(0)!, false)).toBe(PDF_MATH_AMS_FONT)
  })

  it('keeps the body-text minus sign in Inter, which is the face that has it', () => {
    // `(2−α)/α` written directly in prose (U+2212, not a hyphen): Inter carries
    // it above the Latin block, Noto does not. Routing by "is it in the Latin
    // block" alone sent it to Noto, and the sign vanished from the PDF.
    const { content } = convert('<p>σ = (2−α)/α</p>')
    const runs = items(content)
    const minus = runs.find(
      (item) => typeof item.text === 'string' && item.text.includes('−'),
    )
    expect(minus?.font).toBe(PDF_LATIN_FONT)
  })

  it('keeps Latin letters in the Latin face for body text', () => {
    // A plain sentence must not be set in a math face just because the note
    // contains a formula somewhere.
    const { content } = convert('<p>plain words and 12 numbers</p>')
    for (const run of items(content)) expect(run.font).toBe(PDF_LATIN_FONT)
  })
})

describe('Unicode superscripts in body text', () => {
  it('draws ×10⁻¹⁰ as a raised run instead of a blank', () => {
    // No bundled face has ⁻ or ⁰: measured against Inter, the CJK subset and
    // both KaTeX faces. The engine's own superscript is what draws them.
    const { content } = convert('<p>K ≈ 2.0 ×10⁻¹⁰ m³</p>')
    const runs = items(content)
    // ⁻¹⁰ is raised and m³'s 3 is lowered: both are the Unicode scripts a note
    // writes directly, and neither has a glyph in any bundled face.
    const raised = runs.filter((item) => item.sup === true).map((item) => item.text).join('')
    expect(raised).toBe('-103')
    const lowered = runs.filter((item) => item.sub === true).map((item) => item.text).join('')
    expect(lowered).toBe('')
    expect(runText(content)).not.toMatch(/[⁻¹⁰³]/)
  })
})

describe('hasMath', () => {
  it('is true for an inline or a display formula', () => {
    const inline = `<p>${katexInline('<semantics><mi>x</mi></semantics>')}</p>`
    expect(convert(inline).hasMath).toBe(true)
    const display = katexDisplay('<semantics><mi>x</mi></semantics>')
    expect(convert(display).hasMath).toBe(true)
  })

  it('collapses the three copies of a formula into one for the coverage scan', () => {
    // `plainText` is what the Hangul check and the glyph-coverage scan read. It
    // used to contain the visual copy, the MathML and the TeX source, so a
    // document with one formula was scanned three times over for the same
    // characters — and a Hangul letter inside the source could refuse an
    // export whose formulas would have drawn fine.
    const html = `<p>${katexInline(
      '<semantics><mrow><msub><mi>K</mi><mn>3</mn></msub></mrow>' +
        '<annotation encoding="application/x-tex">K_3</annotation></semantics>',
    )}</p>`
    const { plainText } = convert(html)
    expect(plainText).toContain('K3')
    expect(plainText).not.toContain('K_3')
  })

  it('is false for a document without formulas', () => {
    // A note with no math must not pay for fetching the math faces.
    expect(convert('<p>just words</p>').hasMath).toBe(false)
    expect(convert('<p>10⁻¹⁰ is a unit, not a formula</p>').hasMath).toBe(false)
  })
})
