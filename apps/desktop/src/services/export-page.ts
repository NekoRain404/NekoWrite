/**
 * The page: paper size, orientation and margin, in the one unit every consumer
 * shares.
 *
 * The PDF layout (pdfmake) and the paper controls must not compute these twice
 * or they will disagree — a preview whose page is a different size from the
 * saved PDF is worse than no preview. So the numbers live here and every
 * consumer reads them.
 *
 * The unit is the millimetre, everywhere. A user reading the wrong
 * convention's numbers is a defect nobody reports: a paper size is quoted in
 * mm in the ISO system and in inches in the US one, so a single stored number
 * plus one displayed unit is the only way the label and the output cannot
 * drift. PDF points are derived at the call site, never stored.
 */

/** The paper sizes offered. `@page { size: … }` accepts all five natively. */
export const EXPORT_PAGE_SIZES = ['A3', 'A4', 'A5', 'Letter', 'Legal'] as const
export type ExportPageSize = (typeof EXPORT_PAGE_SIZES)[number]

export type ExportOrientation = 'portrait' | 'landscape'

/** The printable area's margin, in millimetres, uniform on all four sides.
 *
 * It replaces a literal that was doing this job by accident: the old rule was
 * `@page{margin:1cm}` on top of the exported document's own `body{padding:2rem}`,
 * so the paper margin a user saw was 10mm + 8.47mm = 18.47mm and there was no
 * way to change either. 20mm is that number rounded to the conventional one. */
export const EXPORT_MARGIN_MM_DEFAULT = 20
export const EXPORT_MARGIN_MM_MIN = 0
export const EXPORT_MARGIN_MM_MAX = 50

/** Portraits, in millimetres: the size as it is quoted. Landscape swaps them. */
const PAPER_MM: Record<ExportPageSize, { width: number; height: number }> = {
  A3: { width: 297, height: 420 },
  A4: { width: 210, height: 297 },
  A5: { width: 148, height: 210 },
  Letter: { width: 215.9, height: 279.4 },
  Legal: { width: 215.9, height: 355.6 },
}

export function pageSizeMm(size: ExportPageSize): { width: number; height: number } {
  return PAPER_MM[size]
}

/** Clamp rather than reject: a stored value outside the range came from an
 *  older build or a hand-edited store, and a whole export failing over a
 *  margin is a worse outcome than that margin being clamped. */
export function clampMarginMm(mm: number): number {
  if (!Number.isFinite(mm)) return EXPORT_MARGIN_MM_DEFAULT
  return Math.min(EXPORT_MARGIN_MM_MAX, Math.max(EXPORT_MARGIN_MM_MIN, mm))
}
