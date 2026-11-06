import { describe, expect, it } from 'vitest'
import {
  captureReadingAnchor,
  READING_ANCHOR_TOLERANCE_PX,
  restoreReadingAnchor,
  type ReadingAnchorBlock,
  type ReadingAnchorView,
  type ReadingAnchorWriter,
} from './reading-anchor'

/**
 * The anchor is the block at the top of the viewport and the offset into it.
 * These cases state two layouts and prove the restore speaks about the same
 * block in both — the property a raw `scrollTop` does not have.
 */

function view(
  blocks: ReadingAnchorBlock[],
  scrollTop: number,
  range: number,
): ReadingAnchorWriter & { writes: number[] } {
  const writes: number[] = []
  const state = { scrollTop }
  return {
    writes,
    getScrollTop: () => state.scrollTop,
    getScrollRange: () => range,
    getBlocks: () => blocks,
    setScrollTop: (top: number) => {
      writes.push(top)
      state.scrollTop = top
    },
  }
}

function readOnly(
  blocks: ReadingAnchorBlock[],
  scrollTop: number,
  range: number,
): ReadingAnchorView {
  return view(blocks, scrollTop, range)
}

const OLD_LAYOUT: ReadingAnchorBlock[] = [
  { top: 0, height: 100 },
  { top: 100, height: 100 },
  { top: 200, height: 100 },
]

describe('captureReadingAnchor', () => {
  it('anchors the first block touching the viewport, with the offset into it', () => {
    const anchor = captureReadingAnchor(readOnly(OLD_LAYOUT, 150, 200))
    expect(anchor).toEqual({ blockIndex: 1, offsetInBlock: 50, scrollTop: 150 })
  })

  it('keeps a gap above the block as a negative offset instead of snapping to it', () => {
    // A collapsed margin: the viewport top sits between block 0 and block 1.
    const anchor = captureReadingAnchor(
      readOnly(
        [
          { top: 0, height: 100 },
          { top: 120, height: 100 },
        ],
        110,
        120,
      ),
    )
    expect(anchor).toEqual({ blockIndex: 1, offsetInBlock: -10, scrollTop: 110 })
  })

  it('has no anchor for a pane with nothing to scroll', () => {
    expect(captureReadingAnchor(readOnly(OLD_LAYOUT, 0, 0))).toBeNull()
  })

  it('has no anchor when the viewport is in the trailing space below the last block', () => {
    expect(captureReadingAnchor(readOnly(OLD_LAYOUT, 350, 400))).toBeNull()
  })

  it('has no anchor for a document with no blocks', () => {
    expect(captureReadingAnchor(readOnly([], 10, 100))).toBeNull()
  })
})

describe('restoreReadingAnchor', () => {
  it('re-plants the block when content above the viewport changed height', () => {
    const anchor = captureReadingAnchor(readOnly(OLD_LAYOUT, 230, 300))
    expect(anchor).not.toBeNull()
    // The block at index 2 now starts 50px lower.
    const next = view(
      [
        { top: 0, height: 150 },
        { top: 150, height: 100 },
        { top: 250, height: 100 },
      ],
      230,
      300,
    )
    expect(restoreReadingAnchor(anchor!, next)).toBe(true)
    // Same block, same offset: 250 + 30, not the stale 230.
    expect(next.writes).toEqual([280])
  })

  it('does not argue with a reader who scrolled since the capture', () => {
    const anchor = captureReadingAnchor(readOnly(OLD_LAYOUT, 230, 300))!
    const next = view(
      [
        { top: 0, height: 150 },
        { top: 150, height: 100 },
        { top: 250, height: 100 },
      ],
      400,
      300,
    )
    expect(restoreReadingAnchor(anchor, next)).toBe(false)
    expect(next.writes).toEqual([])
  })

  it('treats a difference beyond the tolerance as a scroll, and one below it as the quantum', () => {
    const anchor = captureReadingAnchor(readOnly(OLD_LAYOUT, 230, 300))!
    const moved = view(OLD_LAYOUT, 230 + READING_ANCHOR_TOLERANCE_PX + 0.5, 300)
    expect(restoreReadingAnchor(anchor, moved)).toBe(false)
    expect(moved.writes).toEqual([])

    const nudged = view(OLD_LAYOUT, 231, 300)
    expect(restoreReadingAnchor(anchor, nudged)).toBe(true)
    expect(nudged.writes).toEqual([230])
  })

  it('writes nothing when the anchor already resolves to the live offset', () => {
    const anchor = captureReadingAnchor(readOnly(OLD_LAYOUT, 230, 300))!
    const next = view(OLD_LAYOUT, 230, 300)
    expect(restoreReadingAnchor(anchor, next)).toBe(false)
    expect(next.writes).toEqual([])
  })

  it('clamps the re-plant to the new scrollable extent', () => {
    const anchor = captureReadingAnchor(readOnly(OLD_LAYOUT, 230, 300))!
    const next = view(
      [
        { top: 0, height: 100 },
        { top: 100, height: 100 },
        { top: 200, height: 20 },
      ],
      230,
      100,
    )
    expect(restoreReadingAnchor(anchor, next)).toBe(true)
    expect(next.writes).toEqual([100])
  })

  it('falls back to the nearest block when the document got shorter', () => {
    const anchor = captureReadingAnchor(readOnly(OLD_LAYOUT, 230, 300))!
    const next = view([{ top: 0, height: 100 }], 230, 300)
    expect(restoreReadingAnchor(anchor, next)).toBe(true)
    expect(next.writes).toEqual([30])
  })

  it('has nothing to restore into an empty document', () => {
    const anchor = captureReadingAnchor(readOnly(OLD_LAYOUT, 230, 300))!
    const next = view([], 230, 300)
    expect(restoreReadingAnchor(anchor, next)).toBe(false)
    expect(next.writes).toEqual([])
  })

  it('stands down when the captured block no longer exists', () => {
    const oldBlocks: ReadingAnchorBlock[] = [
      { top: 0, height: 100, signature: 'P:alpha' },
      { top: 100, height: 100, signature: 'P:beta' },
      { top: 200, height: 100, signature: 'P:gamma' },
    ]
    const anchor = captureReadingAnchor(readOnly(oldBlocks, 120, 300))!
    expect(anchor).toMatchObject({ blockIndex: 1, offsetInBlock: 20, blockSignature: 'P:beta' })
    // Beta was deleted; index 1 now names alpha, and nothing carries beta's
    // identity. Moving the reader to alpha would be a different place.
    const next = view(
      [
        { top: 0, height: 100, signature: 'P:alpha' },
        { top: 100, height: 100, signature: 'P:gamma' },
      ],
      120,
      300,
    )
    expect(restoreReadingAnchor(anchor, next)).toBe(false)
    expect(next.writes).toEqual([])
  })

  it('restores the same block when its identity survives the re-parse', () => {
    const signed: ReadingAnchorBlock[] = [
      { top: 0, height: 100, signature: 'P:alpha' },
      { top: 100, height: 100, signature: 'P:beta' },
    ]
    const anchor = captureReadingAnchor(readOnly(signed, 120, 200))!
    const next = view(
      [
        // Only the first block's height changed; beta is still beta.
        { top: 0, height: 140, signature: 'P:alpha' },
        { top: 140, height: 100, signature: 'P:beta' },
      ],
      120,
      200,
    )
    expect(restoreReadingAnchor(anchor, next)).toBe(true)
    expect(next.writes).toEqual([140 + 20])
  })

  it('prefers the captured block element when an edit above shifted every index', () => {
    const signed: ReadingAnchorBlock[] = [
      { top: 0, height: 100, signature: 'P:alpha' },
      { top: 100, height: 100, signature: 'P:beta' },
      { top: 200, height: 100, signature: 'P:gamma' },
    ]
    const anchor = captureReadingAnchor({
      ...readOnly(signed, 120, 300),
      captureBlockHandle: (index) => `block-${index}`,
    })!
    expect(anchor).toMatchObject({ blockIndex: 1, blockHandle: 'block-1' })

    const writes: number[] = []
    // A block was inserted above: the element that was beta is still beta, but
    // it is index 2 now. The handle says where it went; the index cannot.
    const next = {
      getScrollTop: () => 120,
      getScrollRange: () => 300,
      getBlocks: () => [
        { top: 0, height: 100, signature: 'P:inserted' },
        { top: 100, height: 100, signature: 'P:alpha' },
        { top: 200, height: 100, signature: 'P:beta' },
        { top: 300, height: 100, signature: 'P:gamma' },
      ],
      captureBlockHandle: () => undefined,
      blockHandleTop: (handle: unknown) => (handle === 'block-1' ? 200 : null),
      setScrollTop: (top: number) => writes.push(top),
    }
    expect(restoreReadingAnchor(anchor, next)).toBe(true)
    expect(writes).toEqual([200 + 20])
  })

  it('finds the captured block by identity after a structural edit moved it', () => {
    const signed: ReadingAnchorBlock[] = [
      { top: 0, height: 100, signature: 'P:alpha' },
      { top: 100, height: 100, signature: 'P:beta' },
      { top: 200, height: 100, signature: 'P:gamma' },
    ]
    const anchor = captureReadingAnchor(readOnly(signed, 120, 300))!
    const writes: number[] = []
    const next = {
      getScrollTop: () => 120,
      getScrollRange: () => 300,
      // One block inserted above; the reader's block is now index 2.
      getBlocks: () => [
        { top: 0, height: 100, signature: 'P:inserted' },
        { top: 100, height: 100, signature: 'P:alpha' },
        { top: 200, height: 100, signature: 'P:beta' },
        { top: 300, height: 100, signature: 'P:gamma' },
      ],
      // No element survived the rebuild: identity is the only thing left.
      blockHandleTop: () => null,
      setScrollTop: (top: number) => writes.push(top),
    }
    expect(restoreReadingAnchor(anchor, next)).toBe(true)
    expect(writes).toEqual([200 + 20])
  })

  it('falls back to the index when the captured element is gone', () => {
    const signed: ReadingAnchorBlock[] = [
      { top: 0, height: 100, signature: 'P:alpha' },
      { top: 100, height: 100, signature: 'P:beta' },
    ]
    const anchor = captureReadingAnchor({
      ...readOnly(signed, 120, 200),
      captureBlockHandle: (index) => `block-${index}`,
    })!
    const writes: number[] = []
    const next = {
      getScrollTop: () => 120,
      getScrollRange: () => 200,
      // The rewrite produced a brand-new beta element; the handle is detached.
      getBlocks: () => [
        { top: 0, height: 120, signature: 'P:alpha' },
        { top: 120, height: 100, signature: 'P:beta' },
      ],
      blockHandleTop: () => null,
      setScrollTop: (top: number) => writes.push(top),
    }
    expect(restoreReadingAnchor(anchor, next)).toBe(true)
    expect(writes).toEqual([120 + 20])
  })
})
