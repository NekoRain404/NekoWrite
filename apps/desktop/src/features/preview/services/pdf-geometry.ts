/**
 * Where the pages sit, as arithmetic.
 *
 * The viewer lays every page out at the same column width, so the whole scroll
 * surface is a list of heights and nothing has to be measured to know which
 * pages are on screen. Keeping that as pure functions is what makes the range
 * logic testable: a DOM measurement cannot be driven from a unit test, and the
 * bugs in a lazy list are always in the range arithmetic (one page off at the
 * seam, a page rendered twice, the last page never released).
 *
 * A page's height comes from its PDF box, not from a guess, as soon as the box
 * is known. Until then the A-series ratio is used — the exported documents this
 * viewer mostly shows are A4, and a placeholder that is slightly too tall is a
 * smaller error than a blank gap that jumps when the real box arrives.
 */

/** A page's intrinsic size in PDF points. */
export interface PageBox {
  width: number
  height: number
}

/** The height a page occupies at a given column width, in CSS pixels. */
export function pageDisplayHeight(box: PageBox | null, columnWidth: number): number {
  if (!(columnWidth > 0)) return 0
  if (!box || box.width <= 0 || box.height <= 0) return columnWidth * Math.SQRT2
  return (columnWidth * box.height) / box.width
}

/** Every page's height at the column width, unknown boxes falling back to A4. */
export function pageHeights(boxes: Array<PageBox | null>, columnWidth: number): number[] {
  return boxes.map((box) => pageDisplayHeight(box, columnWidth))
}

/** The top offset of every page, given the gap between them. `start` is the
 *  space above the first page; the scroll surface has no padding of its own,
 *  so every offset here is also a `scrollTop` value. */
export function pageTops(heights: number[], gap: number, start = 0): number[] {
  const tops: number[] = []
  let top = start
  for (const height of heights) {
    tops.push(top)
    top += height + gap
  }
  return tops
}

export interface PageRange {
  /** Zero-based, inclusive. */
  first: number
  /** Zero-based, inclusive; `-1` when nothing is in range. */
  last: number
}

/**
 * The pages a viewport shows, widened by `overscan` pages on both sides.
 *
 * Overscan is counted in pages, not pixels, because that is what the caller
 * can decide from: a screenful of a small page is many pages, a screenful of a
 * poster is one.
 */
export function visiblePages(
  tops: number[],
  heights: number[],
  scrollTop: number,
  viewportHeight: number,
  overscan: number,
): PageRange {
  if (tops.length === 0) return { first: 0, last: -1 }
  const top = Math.max(0, scrollTop)
  const bottom = top + Math.max(0, viewportHeight)
  let first = tops.length - 1
  let last = 0
  let any = false
  for (let index = 0; index < tops.length; index += 1) {
    const pageTop = tops[index]!
    const pageBottom = pageTop + (heights[index] ?? 0)
    if (pageBottom <= top || pageTop >= bottom) continue
    first = Math.min(first, index)
    last = Math.max(last, index)
    any = true
  }
  if (!any) {
    // Past the end of a shrunk document: keep the last page in range rather
    // than leaving the viewport blank with nothing scheduled.
    const index = top >= (tops[tops.length - 1] ?? 0) ? tops.length - 1 : 0
    first = index
    last = index
  }
  return {
    first: Math.max(0, first - Math.max(0, overscan)),
    last: Math.min(tops.length - 1, last + Math.max(0, overscan)),
  }
}

/** The page whose body contains `scrollTop`, clamped to `[0, count)`. Used for
 *  the toolbar's "page x / y" while the reader scrolls. */
export function pageAtOffset(tops: number[], heights: number[], scrollTop: number): number {
  if (tops.length === 0) return 0
  const top = Math.max(0, scrollTop)
  for (let index = 0; index < tops.length; index += 1) {
    const pageTop = tops[index]!
    // Half a page of tolerance: a page that has just slid mostly off the top
    // is still "the page you are on" until the next one owns the viewport.
    if (top < pageTop + (heights[index] ?? 0) * 0.5) return index
  }
  return tops.length - 1
}
