/**
 * The math dialog's template palette.
 *
 * Kept as data rather than markup so the host can walk it to build its own UI,
 * translate labels, or add a group without touching the dialog. `label` is what
 * a button shows (a short LaTeX snippet or a unicode glyph); `latex` is what
 * gets inserted at the caret. They differ on purpose: `\alpha` reads better as
 * `α` on a button, and the empty braces of `\frac{}{}` are a hint about where
 * the caret-aware editor will put the arguments.
 *
 * `aria` is optional. When it is absent the accessible name falls back to
 * `label`, which is still meaningful for `\frac{}{}` and `α`, but a screen
 * reader should hear "Fraction" rather than the source notation.
 */
export interface MathPaletteItem {
  group: string
  label: string
  latex: string
  aria?: string
}

/** Rendering order. Groups are headings in this order, each a horizontal row. */
export const MATH_PALETTE_GROUPS = ['structure', 'common', 'greek'] as const

export type MathPaletteGroup = (typeof MATH_PALETTE_GROUPS)[number]

export const MATH_PALETTE: readonly MathPaletteItem[] = [
  // Structures: containers the user fills in. The LaTeX is inserted verbatim,
  // so the braces stay empty and the caret follows the insertion.
  { group: 'structure', label: '\\frac{}{}', latex: '\\frac{}{}', aria: 'Fraction' },
  { group: 'structure', label: '\\sqrt{}', latex: '\\sqrt{}', aria: 'Square root' },
  { group: 'structure', label: '\\sqrt[n]{}', latex: '\\sqrt[n]{}', aria: 'Nth root' },
  { group: 'structure', label: 'x^{}', latex: 'x^{}', aria: 'Superscript' },
  { group: 'structure', label: 'x_{}', latex: 'x_{}', aria: 'Subscript' },
  { group: 'structure', label: '\\overline{}', latex: '\\overline{}', aria: 'Overline' },
  { group: 'structure', label: '\\underbrace{}_{}', latex: '\\underbrace{}_{}', aria: 'Underbrace' },
  {
    group: 'structure',
    label: 'matrix',
    latex: '\\begin{matrix} a & b \\\\ c & d \\end{matrix}',
    aria: 'Matrix',
  },
  {
    group: 'structure',
    label: 'cases',
    latex: '\\begin{cases} a \\\\ b \\end{cases}',
    aria: 'Cases',
  },
  {
    group: 'structure',
    label: 'aligned',
    latex: '\\begin{aligned} a &= b \\\\ c &= d \\end{aligned}',
    aria: 'Aligned equations',
  },

  // Common operators. Labels use their printable glyphs; the accessible name
  // says what the symbol is for, which the glyph alone cannot.
  { group: 'common', label: '∑_{}^{}', latex: '\\sum_{}^{}', aria: 'Sum' },
  { group: 'common', label: '∏_{}^{}', latex: '\\prod_{}^{}', aria: 'Product' },
  { group: 'common', label: '∫_{}^{}', latex: '\\int_{}^{}', aria: 'Integral' },
  { group: 'common', label: 'lim', latex: '\\lim_{x \\to }', aria: 'Limit' },
  { group: 'common', label: '∂', latex: '\\partial', aria: 'Partial derivative' },
  { group: 'common', label: '∇', latex: '\\nabla', aria: 'Nabla' },
  { group: 'common', label: '∞', latex: '\\infty', aria: 'Infinity' },
  { group: 'common', label: '±', latex: '\\pm', aria: 'Plus minus' },
  { group: 'common', label: '×', latex: '\\times', aria: 'Times' },
  { group: 'common', label: '÷', latex: '\\div', aria: 'Divide' },
  { group: 'common', label: '·', latex: '\\cdot', aria: 'Dot product' },
  { group: 'common', label: '≤', latex: '\\le', aria: 'Less than or equal' },
  { group: 'common', label: '≥', latex: '\\ge', aria: 'Greater than or equal' },
  { group: 'common', label: '≠', latex: '\\ne', aria: 'Not equal' },
  { group: 'common', label: '≈', latex: '\\approx', aria: 'Approximately equal' },
  { group: 'common', label: '→', latex: '\\to', aria: 'Right arrow' },
  { group: 'common', label: '⇒', latex: '\\Rightarrow', aria: 'Implies' },
  { group: 'common', label: '⇔', latex: '\\Leftrightarrow', aria: 'If and only if' },

  // Greek letters: lowercase first, then the capitals that differ from Latin.
  { group: 'greek', label: 'α', latex: '\\alpha', aria: 'Alpha' },
  { group: 'greek', label: 'β', latex: '\\beta', aria: 'Beta' },
  { group: 'greek', label: 'γ', latex: '\\gamma', aria: 'Gamma' },
  { group: 'greek', label: 'δ', latex: '\\delta', aria: 'Delta' },
  { group: 'greek', label: 'θ', latex: '\\theta', aria: 'Theta' },
  { group: 'greek', label: 'λ', latex: '\\lambda', aria: 'Lambda' },
  { group: 'greek', label: 'μ', latex: '\\mu', aria: 'Mu' },
  { group: 'greek', label: 'π', latex: '\\pi', aria: 'Pi' },
  { group: 'greek', label: 'σ', latex: '\\sigma', aria: 'Sigma' },
  { group: 'greek', label: 'φ', latex: '\\phi', aria: 'Phi' },
  { group: 'greek', label: 'ω', latex: '\\omega', aria: 'Omega' },
  { group: 'greek', label: 'Γ', latex: '\\Gamma', aria: 'Capital gamma' },
  { group: 'greek', label: 'Δ', latex: '\\Delta', aria: 'Capital delta' },
  { group: 'greek', label: 'Θ', latex: '\\Theta', aria: 'Capital theta' },
  { group: 'greek', label: 'Λ', latex: '\\Lambda', aria: 'Capital lambda' },
  { group: 'greek', label: 'Π', latex: '\\Pi', aria: 'Capital pi' },
  { group: 'greek', label: 'Σ', latex: '\\Sigma', aria: 'Capital sigma' },
  { group: 'greek', label: 'Φ', latex: '\\Phi', aria: 'Capital phi' },
  { group: 'greek', label: 'Ω', latex: '\\Omega', aria: 'Capital omega' },
]
