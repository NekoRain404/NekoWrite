import { describe, expect, it } from 'vitest'

import { MATH_PALETTE, MATH_PALETTE_GROUPS } from './palette'

describe('math palette data', () => {
  it('has the three groups in rendering order', () => {
    expect(MATH_PALETTE_GROUPS).toEqual(['structure', 'common', 'greek'])
    for (const group of MATH_PALETTE_GROUPS) {
      expect(MATH_PALETTE.some((item) => item.group === group)).toBe(true)
    }
    expect(new Set(MATH_PALETTE.map((item) => item.group))).toEqual(new Set(MATH_PALETTE_GROUPS))
  })

  it('covers the requested structures, operators and Greek letters', () => {
    const latex = new Set(MATH_PALETTE.map((item) => item.latex))
    const required = [
      '\\frac{}{}',
      '\\sqrt{}',
      '\\sqrt[n]{}',
      'x^{}',
      'x_{}',
      '\\overline{}',
      '\\underbrace{}_{}',
      '\\sum_{}^{}',
      '\\prod_{}^{}',
      '\\int_{}^{}',
      '\\lim_{x \\to }',
      '\\partial',
      '\\nabla',
      '\\infty',
      '\\pm',
      '\\times',
      '\\div',
      '\\cdot',
      '\\le',
      '\\ge',
      '\\ne',
      '\\approx',
      '\\to',
      '\\Rightarrow',
      '\\Leftrightarrow',
      '\\alpha',
      '\\beta',
      '\\gamma',
      '\\delta',
      '\\theta',
      '\\lambda',
      '\\mu',
      '\\pi',
      '\\sigma',
      '\\phi',
      '\\omega',
      '\\Gamma',
      '\\Delta',
      '\\Theta',
      '\\Lambda',
      '\\Pi',
      '\\Sigma',
      '\\Phi',
      '\\Omega',
    ]
    for (const entry of required) {
      expect(latex.has(entry), `${entry} is missing from the palette`).toBe(true)
    }
    // The three environments are templates, so the exact filler content is not
    // part of the contract; the delimiters are.
    for (const environment of ['matrix', 'cases', 'aligned']) {
      expect(
        MATH_PALETTE.some((item) => item.latex.startsWith(`\\begin{${environment}}`)),
        `${environment} is missing from the palette`,
      ).toBe(true)
    }
  })

  it('gives every item a non-empty label, latex and accessible name', () => {
    for (const item of MATH_PALETTE) {
      expect(item.label.trim(), `label of ${item.latex}`).not.toBe('')
      expect(item.latex.trim(), `latex of ${item.label}`).not.toBe('')
      const accessible = item.aria ?? item.label
      expect(accessible.trim(), `aria label of ${item.latex}`).not.toBe('')
    }
  })

  it('has no duplicate LaTeX entries', () => {
    const latex = MATH_PALETTE.map((item) => item.latex)
    expect(new Set(latex).size).toBe(latex.length)
  })

  it('keeps the group sizes the dialog lays out', () => {
    const counts = Object.fromEntries(
      MATH_PALETTE_GROUPS.map((group) => [
        group,
        MATH_PALETTE.filter((item) => item.group === group).length,
      ]),
    )
    expect(counts).toEqual({ structure: 10, common: 18, greek: 19 })
  })
})
