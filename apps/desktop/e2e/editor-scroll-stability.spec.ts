import { expect, test, type Page } from '@playwright/test'
import {
  openNote,
  placeRenderedCaretInParagraph,
  renderedCaret,
  showSplit,
  waitForRenderedCaretSettle,
} from './support/editorHarness'

/**
 * The editor must not move under the user while they edit.
 *
 * Four cases, each measuring the scroller itself:
 *   - ordinary typing in a middle paragraph, where a writer bound to
 *     `docChanged` would move it;
 *   - a long unbroken word inside a bottom table cell: the cell grows, and the
 *     engine must not have to scroll the caret into view;
 *   - the split-mode 300ms re-parse after source typing, which rebuilds the
 *     ProseMirror state for the whole document;
 *   - and a structural edit ABOVE the viewport, with ProseMirror's own
 *     element anchoring removed — the state the app-level reading anchor
 *     exists for.
 *
 * The third case is also where the engine's built-in anchoring
 * (`storeScrollPos`/`resetScrollPos`) does the work: with plugins unchanged
 * and the selection moved, it keeps the element at the viewport top in place.
 * The fourth switches that mechanism off (`overflow-anchor`) so the app's own
 * restore is exercised rather than masked by it.
 *
 * These cases measure the scroller, not a proxy for it. Every number is printed
 * first: the assertions are about which world the run is in.
 */

const PARAGRAPHS = Array.from(
  { length: 60 },
  (_, i) =>
    `paragraph ${i + 1} — a sentence long enough to wrap at least once in the rendered column, ` +
    'so the document has real height and a mid-document anchor has something to hold on to.',
)

const FIRST_TABLE = [
  '| name | value |',
  '| --- | --- |',
  '| alpha | beta |',
  '| gamma | delta |',
].join('\n')

/** The bottom of the note, and the cell case (b) types into. */
const BOTTOM_TABLE = ['| key | cell |', '| --- | --- |', '| row | cell-target |'].join('\n')

const LONG_DOC =
  `# Stability\n\n${PARAGRAPHS.join('\n\n')}\n\n${FIRST_TABLE}\n\n` +
  `tail paragraph\n\n${BOTTOM_TABLE}\n`

interface ScrollSample {
  top: number
  at: number
}

/**
 * Record every scroll offset the pane takes, including the ones a single
 * after-the-fact read would miss (a jump that is corrected before the assertion
 * runs is still a jump the reader sees).
 */
async function recordRenderedScroll(page: Page): Promise<void> {
  await page.evaluate(() => {
    const el = document.querySelector('.rendered-pane') as HTMLElement | null
    if (!el) throw new Error('the rendered pane is not mounted')
    const w = window as unknown as { __nkwStabilitySamples?: ScrollSample[] }
    w.__nkwStabilitySamples = []
    el.addEventListener('scroll', () => {
      w.__nkwStabilitySamples!.push({ top: el.scrollTop, at: performance.now() })
    })
  })
}

function readScrollSamples(page: Page): Promise<ScrollSample[]> {
  return page.evaluate(() => {
    const w = window as unknown as { __nkwStabilitySamples?: ScrollSample[] }
    return w.__nkwStabilitySamples ?? []
  })
}

interface RenderedViewport {
  top: number
  range: number
  /** The first top-level block whose bottom edge is inside the viewport. */
  firstBlockText: string
  firstBlockIndex: number
  /** Content-space top of that block. */
  firstBlockTop: number
}

function readRenderedViewport(page: Page): Promise<RenderedViewport> {
  return page.evaluate(() => {
    const pane = document.querySelector('.rendered-pane') as HTMLElement | null
    const root = pane?.querySelector('.ProseMirror') as HTMLElement | null
    if (!pane || !root) {
      return { top: -1, range: -1, firstBlockText: '', firstBlockIndex: -1, firstBlockTop: -1 }
    }
    const paneRect = pane.getBoundingClientRect()
    const blocks = Array.from(root.children) as HTMLElement[]
    const index = blocks.findIndex((block) => block.getBoundingClientRect().bottom > paneRect.top + 1)
    const block = index >= 0 ? blocks[index] : null
    return {
      top: pane.scrollTop,
      range: pane.scrollHeight - pane.clientHeight,
      firstBlockText: block?.textContent ?? '',
      firstBlockIndex: index,
      firstBlockTop: block ? block.getBoundingClientRect().top - paneRect.top + pane.scrollTop : -1,
    }
  })
}

/** Scroll so the paragraph carrying `text` sits `offsetFromTop` px into the pane. */
async function scrollParagraphIntoPane(
  page: Page,
  text: string,
  offsetFromTop: number,
): Promise<void> {
  await page.evaluate(
    ({ text, offsetFromTop }) => {
      const pane = document.querySelector('.rendered-pane') as HTMLElement | null
      if (!pane) throw new Error('the rendered pane is not mounted')
      const paragraph = Array.from(
        document.querySelectorAll('.pane.rendered .ProseMirror p'),
      ).find((el) => el.textContent === text)
      if (!paragraph) throw new Error(`no paragraph reading "${text}"`)
      const delta = paragraph.getBoundingClientRect().top - pane.getBoundingClientRect().top
      pane.scrollTop = Math.max(0, pane.scrollTop + delta - offsetFromTop)
    },
    { text, offsetFromTop },
  )
  await page.waitForTimeout(150)
}

function paragraphIndexByText(page: Page, text: string): Promise<number> {
  return page.evaluate((text) => {
    return Array.from(document.querySelectorAll('.pane.rendered .ProseMirror p')).findIndex(
      (el) => el.textContent === text,
    )
  }, text)
}

/**
 * Put the caret inside the cell whose paragraph reads `text`, at character
 * `at`, through the editor's own model (a click resolved against a table's
 * box can land in the cell wall rather than in the paragraph).
 */
async function placeCaretInCell(page: Page, text: string, at: number): Promise<void> {
  const result = await page.evaluate(
    async ({ text, at }) => {
      const mod = (await import('/src/features/editor/session-manager.ts')) as unknown as {
        editorSessionManager: {
          getView(): {
            dom: HTMLElement
            posAtDOM(node: Node, offset: number): number
            state: {
              doc: { resolve(position: number): unknown }
              selection: {
                head: number
                constructor: { near(pos: unknown, bias?: number): unknown }
              }
              tr: { setSelection(selection: unknown): unknown }
            }
            dispatch(tr: unknown): void
            focus(): void
          } | null
        }
      }
      const view = mod.editorSessionManager.getView()
      if (!view) return { error: 'the editor has no view' }
      const cells = Array.from(
        document.querySelectorAll(
          '.pane.rendered .ProseMirror td p, .pane.rendered .ProseMirror th p',
        ),
      ) as HTMLElement[]
      const cell = cells.find((el) => el.textContent === text)
      if (!cell) return { error: `no table cell reading "${text}"` }
      const walker = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT)
      let node = walker.nextNode()
      let remaining = at
      let target: { node: Node; offset: number } | null = null
      while (node) {
        const length = node.textContent?.length ?? 0
        if (remaining <= length) {
          target = { node, offset: remaining }
          break
        }
        remaining -= length
        node = walker.nextNode()
      }
      if (!target) return { error: `the cell has no character ${at}` }
      const pos = view.posAtDOM(target.node, target.offset)
      const Selection = view.state.selection.constructor
      view.dispatch(view.state.tr.setSelection(Selection.near(view.state.doc.resolve(pos), 1)))
      view.focus()
      return { head: view.state.selection.head, pos }
    },
    { text, at },
  )
  if ('error' in result) throw new Error(`placeCaretInCell: ${result.error}`)
  expect(result.head).toBe(result.pos)
  await waitForRenderedCaretSettle(page)
}

test.describe('rendered pane scroll stability', () => {
  test('typing 20 characters in a middle paragraph leaves the viewport alone', async ({ page }) => {
    await openNote(page, { doc: LONG_DOC })
    await expect(page.locator('.pane.rendered .ProseMirror')).toContainText('paragraph 60')

    await scrollParagraphIntoPane(page, PARAGRAPHS[29], 280)
    const before = await readRenderedViewport(page)
    const index = await paragraphIndexByText(page, PARAGRAPHS[29])
    expect(index).toBeGreaterThanOrEqual(0)
    await placeRenderedCaretInParagraph(page, index, PARAGRAPHS[29].length)
    const caretBefore = await renderedCaret(page)
    expect(caretBefore.paragraphIndex).toBe(index)

    await recordRenderedScroll(page)
    for (let i = 0; i < 20; i += 1) await page.keyboard.type('x')
    await waitForRenderedCaretSettle(page)
    await page.waitForTimeout(300)

    const after = await readRenderedViewport(page)
    const caretAfter = await renderedCaret(page)
    const samples = await readScrollSamples(page)
    const tops = [before.top, ...samples.map((sample) => sample.top), after.top]
    const drift = Math.max(...tops) - Math.min(...tops)
    console.log(
      `[measure] case a: before=${JSON.stringify(before)} after=${JSON.stringify(after)} ` +
        `samples=${JSON.stringify(samples)} drift=${drift} caret=${caretBefore.paragraphIndex}->${caretAfter.paragraphIndex}`,
    )

    expect(drift).toBeLessThanOrEqual(2)
    expect(caretAfter.paragraphIndex).toBe(index)
    // `blocks` is the editor's top-level children (the heading is index 0);
    // `paragraphIndex` counts `p` elements. Find the block by its text rather
    // than assume the two lists share an origin.
    expect(caretAfter.blocks.find((block) => block.text.startsWith(PARAGRAPHS[29]))?.text).toContain(
      'xxxxx',
    )
    expect(after.range).toBeGreaterThan(1000)
  })

  test('a long unbroken word inside a bottom table cell does not scroll the pane', async ({ page }) => {
    await openNote(page, { doc: LONG_DOC })
    await expect(page.locator('.pane.rendered .ProseMirror')).toContainText('cell-target')

    // The bottom table, parked near the top of the viewport: the cell can grow
    // several lines without the caret leaving the pane, so any scroll observed
    // here is the app's or the engine's reaction to the edit — not the viewport
    // following a caret that ran off the bottom edge.
    await page.evaluate(() => {
      const pane = document.querySelector('.rendered-pane') as HTMLElement | null
      if (!pane) throw new Error('the rendered pane is not mounted')
      const table = Array.from(
        document.querySelectorAll('.pane.rendered .ProseMirror table'),
      ).pop() as HTMLElement | undefined
      if (!table) throw new Error('no bottom table')
      const delta = table.getBoundingClientRect().top - pane.getBoundingClientRect().top
      pane.scrollTop = Math.max(0, pane.scrollTop + delta - 120)
    })
    await page.waitForTimeout(150)

    await placeCaretInCell(page, 'cell-target', 'cell-target'.length)
    const caretBefore = await renderedCaret(page)
    expect(caretBefore.path).toContain('TD')
    const cellIndex = await paragraphIndexByText(page, 'cell-target')
    expect(cellIndex).toBeGreaterThanOrEqual(0)
    const before = await readRenderedViewport(page)

    await recordRenderedScroll(page)
    const word = 'abcdefghij'.repeat(6)
    for (const char of word) await page.keyboard.type(char)
    await waitForRenderedCaretSettle(page)
    await page.waitForTimeout(300)

    const after = await readRenderedViewport(page)
    const caretAfter = await renderedCaret(page)
    const samples = await readScrollSamples(page)
    const tops = [before.top, ...samples.map((sample) => sample.top), after.top]
    const drift = Math.max(...tops) - Math.min(...tops)
    console.log(
      `[measure] case b: before=${JSON.stringify(before)} after=${JSON.stringify(after)} ` +
        `samples=${JSON.stringify(samples)} drift=${drift} caret=${caretBefore.paragraphIndex}->${caretAfter.paragraphIndex}`,
    )

    expect(drift).toBeLessThanOrEqual(2)
    expect(caretAfter.paragraphIndex).toBe(cellIndex)
    expect(caretAfter.path).toContain('TD')
    await expect(page.locator('.pane.rendered .ProseMirror td p').last()).toContainText(word)
  })
})

test.describe('split-mode preview resync', () => {
  test('typing in the source pane does not move the preview', async ({ page }) => {
    await openNote(page, { doc: LONG_DOC })
    await showSplit(page)
    await expect(page.locator('.pane.rendered .ProseMirror')).toContainText('paragraph 60')
    // Let the entering-split alignment land before this case takes its reading.
    await page.waitForTimeout(500)

    // The middle of the note, so the top of the document and a different
    // paragraph are unmistakably different outcomes.
    await page.evaluate(() => {
      const pane = document.querySelector('.rendered-pane') as HTMLElement | null
      if (!pane) throw new Error('the rendered pane is not mounted')
      pane.scrollTop = Math.max(0, (pane.scrollHeight - pane.clientHeight) * 0.45)
    })
    await page.waitForTimeout(500)

    const before = await readRenderedViewport(page)
    expect(before.top).toBeGreaterThan(300)
    const sourceTopBefore = await page
      .locator('[data-testid="source-pane"] .cm-scroller')
      .evaluate((el) => el.scrollTop)
    expect(sourceTopBefore).toBeGreaterThan(0)

    // Type into a line that is ON SCREEN but not the top one: clicking the pane
    // centre lands the caret in the middle of the viewport, so the keystrokes
    // themselves cause no source scroll — the only thing that can move the
    // preview afterwards is the 300 ms resync.
    await page.locator('[data-testid="source-pane"] .cm-content').click()
    const marker = 'MARKER-0123456789'
    for (const char of marker) await page.keyboard.type(char)
    // The marker reaching the rendered model IS the resync having landed.
    await expect(page.locator('.pane.rendered .ProseMirror')).toContainText(marker, {
      timeout: 8000,
    })
    await page.waitForTimeout(400)

    const after = await readRenderedViewport(page)
    const sourceTopAfter = await page
      .locator('[data-testid="source-pane"] .cm-scroller')
      .evaluate((el) => el.scrollTop)
    console.log(
      `[measure] case c: before=${JSON.stringify(before)} after=${JSON.stringify(after)} ` +
        `sourceTop=${sourceTopBefore}->${sourceTopAfter}`,
    )

    // Not the top, and not a different part of the note: the first visible
    // block is the one that was there, and its content-space top has not moved
    // more than a couple of text lines.
    expect(after.top).toBeGreaterThan(300)
    expect(after.firstBlockText).toBe(before.firstBlockText)
    expect(Math.abs(after.firstBlockTop - before.firstBlockTop)).toBeLessThan(60)
  })

  test('a structural source edit above the viewport keeps the preview block', async ({ page }) => {
    // Auto-sync OFF for this case: the source pane's own scroll after an edit
    // above it would otherwise drive the preview through the split sync, and
    // that move is correct (the panes follow each other). What this case
    // isolates is the model rebuild itself.
    await openNote(page, { doc: LONG_DOC, appearance: { autoSyncScroll: false } })
    await showSplit(page)
    await expect(page.locator('.pane.rendered .ProseMirror')).toContainText('paragraph 60')
    await page.waitForTimeout(500)

    await page.evaluate(() => {
      const pane = document.querySelector('.rendered-pane') as HTMLElement | null
      if (!pane) throw new Error('the rendered pane is not mounted')
      pane.scrollTop = Math.max(0, (pane.scrollHeight - pane.clientHeight) * 0.45)
    })
    await page.waitForTimeout(500)

    // Take away the two native mechanisms that would otherwise hide the app's
    // own restore: ProseMirror's `storeScrollPos`/`resetScrollPos` (it skips
    // when `overflow-anchor` is set on the editor root) and the browser's
    // scroll anchoring for the same subtree. What is left is the raw rebuild —
    // the state the anchor exists for, and the one a layout engine that cannot
    // element-anchor a contenteditable leaves.
    await page.evaluate(() => {
      const root = document.querySelector('.pane.rendered .ProseMirror') as HTMLElement | null
      if (!root) throw new Error('the editor root is not mounted')
      root.style.overflowAnchor = 'none'
    })

    const before = await readRenderedViewport(page)
    expect(before.top).toBeGreaterThan(300)

    // A source edit ABOVE the reading position: 40 new paragraphs at the very
    // start, through the same CodeMirror view source typing uses. The visible
    // block is untouched; everything above it moved.
    const inserted = Array.from({ length: 40 }, (_, i) => `inserted ${i + 1}`).join('\n\n')
    await page.evaluate(async (text) => {
      const mod = (await import('/src/services/source-view.ts')) as unknown as {
        getSourceView(): { dispatch(spec: unknown): void } | null
      }
      const view = mod.getSourceView()
      if (!view) throw new Error('no source view')
      view.dispatch({ changes: { from: 0, insert: text + '\n\n' } })
    }, inserted)
    await expect(page.locator('.pane.rendered .ProseMirror')).toContainText('inserted 40', {
      timeout: 8000,
    })
    await page.waitForTimeout(500)

    const after = await readRenderedViewport(page)
    console.log(
      `[measure] case d: before=${JSON.stringify(before)} after=${JSON.stringify(after)}`,
    )

    // The block the reader was looking at is still at the same place in the
    // viewport. Its CONTENT-SPACE top moved down with everything below the
    // insertion (and the pane moved with it); what must not change is the
    // distance from the pane's top to the block's top.
    expect(after.firstBlockText).toBe(before.firstBlockText)
    const beforeOffset = before.firstBlockTop - before.top
    const afterOffset = after.firstBlockTop - after.top
    expect(Math.abs(afterOffset - beforeOffset)).toBeLessThan(40)
    expect(after.top).toBeGreaterThan(before.top + 1000)
  })
})
