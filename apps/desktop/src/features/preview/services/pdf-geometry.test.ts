/**
 * Page geometry for the scrolling PDF reader.
 *
 * The viewer lays every page out at one column width, so the scroll surface is
 * a list of heights and the range of pages on screen is arithmetic. Keeping
 * that arithmetic here rather than in the component is what makes it testable:
 * a DOM measurement cannot be driven from a unit test, and the bugs in a lazy
 * page list are always in the range logic (a page off at the seam, a page
 * rendered twice, the last page never released).
 *
 * A page's height comes from its real PDF box as soon as that is known. Until
 * then the A-series ratio is used: the exported documents this viewer mostly
 * shows are A4, and a placeholder slightly too tall is a smaller error than a
 * gap that jumps when the real box arrives.
 */
import { describe, expect, it } from 'vitest'
import {
  pageAtOffset,
  pageDisplayHeight,
  pageHeights,
  pageTops,
  visiblePages,
  type PageBox,
} from './pdf-geometry'

const A4: PageBox = { width: 595, height: 842 }

describe('pageDisplayHeight', () => {
  it('scales the PDF box to the column width', () => {
    expect(pageDisplayHeight(A4, 595)).toBeCloseTo(842, 6)
    expect(pageDisplayHeight(A4, 297.5)).toBeCloseTo(421, 6)
  })

  it('falls back to the A-series ratio while a box is unknown', () => {
    expect(pageDisplayHeight(null, 500)).toBeCloseTo(500 * Math.SQRT2, 6)
  })

  it('is zero for a column that has not been laid out', () => {
    expect(pageDisplayHeight(A4, 0)).toBe(0)
  })
})

describe('pageTops', () => {
  it('stacks pages with the gap between them', () => {
    expect(pageTops([100, 200, 50], 10)).toEqual([0, 110, 320])
  })

  it('can start below the top edge, so a scroll offset means a page top', () => {
    expect(pageTops([100, 200], 10, 16)).toEqual([16, 126])
  })

  it('is empty for a document with no pages', () => {
    expect(pageTops([], 10)).toEqual([])
  })
})

describe('visiblePages', () => {
  const heights = pageHeights(Array.from({ length: 10 }, () => A4), 400)
  const tops = pageTops(heights, 16)
  const pageHeight = heights[0]!

  it('reports the pages a viewport shows', () => {
    // At the top, a viewport one page tall sees page 0 (and its overscan
    // neighbours are clamped at the start).
    expect(visiblePages(tops, heights, 0, pageHeight, 0)).toEqual({ first: 0, last: 0 })
    // Centred on page 3.
    expect(visiblePages(tops, heights, tops[3]!, pageHeight, 0)).toEqual({ first: 3, last: 3 })
  })

  it('widens by the overscan and clamps at both ends', () => {
    expect(visiblePages(tops, heights, 0, pageHeight, 1)).toEqual({ first: 0, last: 1 })
    const lastTop = tops[tops.length - 1]!
    expect(visiblePages(tops, heights, lastTop, pageHeight, 1)).toEqual({
      first: 8,
      last: 9,
    })
  })

  it('covers a viewport taller than one page', () => {
    const range = visiblePages(tops, heights, 0, pageHeight * 2.5, 0)
    expect(range).toEqual({ first: 0, last: 2 })
  })

  it('keeps a page in range when the viewport is past a shrunk document', () => {
    // Zooming out shortens the pages while the scroll offset is still the old
    // one; the range must not come back empty or the reader would sit in front
    // of a blank column.
    const range = visiblePages(tops, heights, tops[tops.length - 1]! + 10_000, pageHeight, 1)
    expect(range).toEqual({ first: 8, last: 9 })
  })

  it('is empty for a document with no pages', () => {
    expect(visiblePages([], [], 0, 500, 1)).toEqual({ first: 0, last: -1 })
  })
})

describe('pageAtOffset', () => {
  const heights = pageHeights(Array.from({ length: 5 }, () => A4), 400)
  const tops = pageTops(heights, 16)
  const pageHeight = heights[0]!

  it('reads the page the top of the viewport is on', () => {
    expect(pageAtOffset(tops, heights, 0)).toBe(0)
    expect(pageAtOffset(tops, heights, tops[2]! + 10)).toBe(2)
  })

  it('keeps a page current until the next one owns most of the viewport', () => {
    // Past the halfway point of page 1, page 2 is what the reader is reading.
    expect(pageAtOffset(tops, heights, tops[1]! + pageHeight * 0.4)).toBe(1)
    expect(pageAtOffset(tops, heights, tops[1]! + pageHeight * 0.6)).toBe(2)
  })

  it('clamps past the end', () => {
    expect(pageAtOffset(tops, heights, tops[tops.length - 1]! + pageHeight * 10)).toBe(4)
    expect(pageAtOffset([], [], 0)).toBe(0)
  })
})
