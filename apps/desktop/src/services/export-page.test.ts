/**
 * The page's arithmetic.
 *
 * These are the numbers the PDF layout and the paper controls both read, so a
 * case here is worth more than a screenshot of either: a preview whose page is
 * a different size from the saved PDF is worse than no preview at all, and the
 * only way to know they agree is to check the one function they share.
 */
import { describe, expect, it } from 'vitest'
import {
  EXPORT_MARGIN_MM_DEFAULT,
  EXPORT_PAGE_SIZES,
  clampMarginMm,
  pageSizeMm,
} from './export-page'

describe('the paper sizes', () => {
  it('offers the five the export supports and no others', () => {
    expect([...EXPORT_PAGE_SIZES]).toEqual(['A3', 'A4', 'A5', 'Letter', 'Legal'])
  })

  it('quotes every size in millimetres, portrait', () => {
    for (const size of EXPORT_PAGE_SIZES) {
      const { width, height } = pageSizeMm(size)
      expect(width).toBeGreaterThan(0)
      expect(height).toBeGreaterThan(width)
    }
  })

  it('is ISO for the A series and US for Letter and Legal', () => {
    expect(pageSizeMm('A4')).toEqual({ width: 210, height: 297 })
    expect(pageSizeMm('A3')).toEqual({ width: 297, height: 420 })
    expect(pageSizeMm('A5')).toEqual({ width: 148, height: 210 })
    expect(pageSizeMm('Letter')).toEqual({ width: 215.9, height: 279.4 })
    expect(pageSizeMm('Legal')).toEqual({ width: 215.9, height: 355.6 })
  })
})

describe('clampMarginMm', () => {
  it('clamps rather than rejecting: a margin is not worth failing an export over', () => {
    expect(clampMarginMm(-5)).toBe(0)
    expect(clampMarginMm(999)).toBe(50)
    expect(clampMarginMm(Number.NaN)).toBe(EXPORT_MARGIN_MM_DEFAULT)
  })
})
