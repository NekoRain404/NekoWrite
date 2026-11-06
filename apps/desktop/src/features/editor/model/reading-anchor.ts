/**
 * Where the rendered viewport was, expressed in the document and not in pixels.
 *
 * The rendered pane keeps one scroll container across every model rebuild
 * (`open()` replaces the ProseMirror state, and a split-mode preview resync
 * does that on every typing pause). A pixel offset is not a reading position in
 * a document that has just been re-laid out: the same `scrollTop` can show a
 * different block once one above the viewport has grown, shrunk or been
 * replaced. The block the reader is looking at, and how far into it they are,
 * ARE that position — the block keeps its identity across the re-parse, and its
 * new top is measurable once the model is in place.
 *
 * Measurement arrives through `ReadingAnchorView` rather than being read from
 * the DOM here, for two reasons: the caller already knows which element is the
 * scroller and which children are the document's blocks, and layout does not
 * exist in the unit environment — a fake view can state the two layouts and
 * prove the restore without a browser.
 *
 * What this module deliberately does NOT do is guess. A captured anchor is
 * restored only when the live offset is still where it was captured: a reader
 * who scrolled while the model was being rebuilt has already chosen a position,
 * and writing over it would be the same defect in the other direction.
 */

/** One top-level block of the rendered document, in content space (the space
 *  `scrollTop` is measured in; the pane's own top padding is the origin). */
export interface ReadingAnchorBlock {
  top: number
  height: number
  /**
   * Optional identity for the block (its element name, text length and leading
   * text).
   *
   * `blockIndex` alone is a position in the OLD layout: an edit above the
   * viewport that adds or removes a whole block shifts every index below it.
   * The restore looks the identity up in the new layout first, so the reader's
   * block is found where it actually went; only when nothing carries the
   * identity does it fall back to the index, and then it refuses to write if
   * the index now names a different block.
   */
  signature?: string
}

/** What a capture needs from the pane. */
export interface ReadingAnchorView {
  getScrollTop(): number
  /** The scrollable extent — 0 while the pane is hidden or the note fits. */
  getScrollRange(): number
  /** The document's top-level blocks, in document order. */
  getBlocks(): ReadonlyArray<ReadingAnchorBlock>
  /**
   * An opaque handle to the block at `index` that can be asked for its top
   * AGAIN after the rebuild. The DOM adapter returns the block's element: when
   * the update reuses that node (the common, small-edit path), it is the
   * strongest identity available and its new top is exact. When the node was
   * replaced instead, the adapter answers null and the identity search below
   * finds the block by its content.
   *
   * Optional: a view without layout (the unit fakes) omits it.
   */
  captureBlockHandle?(index: number): unknown
  /**
   * The content-space top of a captured block after the rebuild, or null when
   * that block no longer exists, was reused for different content, or the view
   * cannot measure it. Only called with a handle `captureBlockHandle`
   * returned; `signature` is the identity captured beside it, so an adapter
   * can refuse a handle whose block was rewritten.
   */
  blockHandleTop?(handle: unknown, signature?: string): number | null
}

/** What a restore additionally needs: a writer for the one offset. */
export interface ReadingAnchorWriter extends ReadingAnchorView {
  setScrollTop(top: number): void
}

export interface ReadingAnchor {
  /** Index of the first visible top-level block at capture time. */
  blockIndex: number
  /** Distance from that block's content-space top to the viewport top. Kept
   *  fractional: a block taller than the pane is a position too. */
  offsetInBlock: number
  /** The live offset at capture. The restore refuses to write if the pane is
   *  no longer within {@link READING_ANCHOR_TOLERANCE_PX} of it. */
  scrollTop: number
  /** The captured block's identity, when the view can provide one. */
  blockSignature?: string
  /** The view's own handle to the captured block; opaque here. */
  blockHandle?: unknown
}

/** How far the live offset may have moved from the captured one and still be
 *  treated as "nobody touched it": an engine quantum, not a scroll. */
export const READING_ANCHOR_TOLERANCE_PX = 2

/** Below this, a write is the engine's own rounding rather than a move. */
const NO_MOVE_PX = 0.5

/**
 * Record the block at the top of the viewport and how far into it the reader
 * is. `null` when there is nothing to anchor: no layout (hidden pane, empty
 * document), or the viewport is in the trailing space below the last block —
 * the document has no position there for `use-reading-position`'s line model
 * to restore either.
 */
export function captureReadingAnchor(view: ReadingAnchorView): ReadingAnchor | null {
  const scrollTop = view.getScrollTop()
  const range = view.getScrollRange()
  if (!Number.isFinite(scrollTop) || scrollTop < 0) return null
  if (!Number.isFinite(range) || range <= 0) return null
  const blocks = view.getBlocks()
  if (blocks.length === 0) return null
  // The first block whose bottom edge is still below the viewport top. A block
  // ending exactly at (or a rounding error above) the top edge is not visible.
  const blockIndex = blocks.findIndex((block) => block.top + block.height > scrollTop + NO_MOVE_PX)
  if (blockIndex < 0) return null
  const block = blocks[blockIndex]
  const handle = view.captureBlockHandle?.(blockIndex)
  return {
    blockIndex,
    offsetInBlock: scrollTop - block.top,
    scrollTop,
    ...(block.signature === undefined ? {} : { blockSignature: block.signature }),
    ...(handle === undefined ? {} : { blockHandle: handle }),
  }
}

/**
 * Put the viewport back on the captured block's top plus the captured offset.
 *
 * Returns whether a write was made. Nothing is written when:
 *  - the pane moved since the capture (the reader's own scroll wins);
 *  - the document no longer has any block to anchor (empty or hidden);
 *  - the anchor already resolves to the live offset (the common case: the
 *    engine and ProseMirror preserved the position themselves).
 *
 * There is no animation, on purpose: this restores a position that was true a
 * moment ago, it is not a transition between two positions.
 */
export function restoreReadingAnchor(
  anchor: ReadingAnchor,
  view: ReadingAnchorWriter,
  tolerancePx: number = READING_ANCHOR_TOLERANCE_PX,
): boolean {
  const live = view.getScrollTop()
  if (!Number.isFinite(live)) return false
  // The reader moved the pane after the anchor was taken. Their position is
  // the one on screen; restoring ours would move the document under them.
  if (Math.abs(live - anchor.scrollTop) > tolerancePx) return false
  // The block's own element first: the state update reuses nodes it can, so
  // the element IS the same document position even when an edit above the
  // viewport shifted every numeric index. When the element is gone (the node
  // was replaced, or the view cannot measure it), fall back to the index.
  let blockTop =
    anchor.blockHandle !== undefined && view.blockHandleTop
      ? view.blockHandleTop(anchor.blockHandle, anchor.blockSignature)
      : null
  if (blockTop === null) {
    const blocks = view.getBlocks()
    if (blocks.length === 0) return false
    // A block index from the old layout is still the right block: the apply
    // that rebuilds the model is a re-parse of the SAME document, so structure
    // at the top of the note does not move on its own. When it does (an edit
    // above the viewport added or removed whole blocks), the index is no
    // longer the block the reader was in — but the block itself usually still
    // exists, and its identity does not change with its index. Find it first.
    const index = Math.min(Math.max(Math.trunc(anchor.blockIndex), 0), blocks.length - 1)
    let block = blocks[index]
    if (anchor.blockSignature !== undefined) {
      const matches: Array<{ block: ReadingAnchorBlock; index: number }> = []
      blocks.forEach((candidate, candidateIndex) => {
        if (candidate.signature === anchor.blockSignature) {
          matches.push({ block: candidate, index: candidateIndex })
        }
      })
      if (matches.length > 0) {
        // Several identical blocks (repeated headings, empty lines) are
        // indistinguishable by content; the one closest to where the reader
        // was is the least surprising choice.
        block = matches.reduce((best, candidate) =>
          Math.abs(candidate.index - anchor.blockIndex) <
          Math.abs(best.index - anchor.blockIndex)
            ? candidate
            : best,
        ).block
      } else if (
        block.signature !== undefined &&
        block.signature !== anchor.blockSignature
      ) {
        // The block at the old index is a different one and the reader's block
        // is gone: standing down is better than moving them to a neighbour.
        return false
      }
    }
    blockTop = block.top
  }
  if (!Number.isFinite(blockTop)) return false
  const range = view.getScrollRange()
  const maxTop = Number.isFinite(range) ? Math.max(0, range) : 0
  const target = Math.max(0, Math.min(blockTop + anchor.offsetInBlock, maxTop))
  if (!Number.isFinite(target)) return false
  if (Math.abs(live - target) < NO_MOVE_PX) return false
  view.setScrollTop(target)
  return true
}
