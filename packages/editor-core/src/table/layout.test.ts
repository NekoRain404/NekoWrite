import { describe, expect, it } from 'vitest'
import type { EditorView } from '@milkdown/prose/view'

import { placeCursor, tables, typeText, withEditor } from '../testkit'
import { setColumnWidth } from './ops'
import { insertTable } from './plugin'

/**
 * Which rule decides how wide a table's columns are.
 *
 * The host stylesheet renders every table `width: 100%` with the initial
 * `table-layout: auto` (apps/desktop/src/styles/editor-blocks.css). Auto layout
 * derives each column from its content and the browser recomputes the whole
 * grid whenever any cell's content changes — which is why typing in one cell
 * visibly redistributes the others. Nothing in the document pins a width:
 * `colwidth` is null unless the user dragged a column divider or the toolbar
 * set one, and `columnResizing`'s table view only switches the table to fixed
 * pixel widths once EVERY column carries one.
 *
 * happy-dom has no layout engine, so a unit test cannot observe pixels or prove
 * a reflow happened. What it can pin is the precondition that makes the reflow
 * the browser's: the document holds no width for the browser to honour. These
 * tests measure that precondition, and that a width written by the explicit
 * resize path is session state — not something a saved Markdown file can carry.
 */

const TABLE = '| A | B |\n| - | - |\n| 1 | 2 |\n'

/** Every cell's `colwidth` attr, row-major across all tables in the document. */
function columnWidths(view: EditorView): Array<number[] | null> {
  const widths: Array<number[] | null> = []
  for (const { node } of tables(view)) {
    node.descendants((child) => {
      if (child.type.name === 'table_cell' || child.type.name === 'table_header') {
        widths.push(child.attrs.colwidth as number[] | null)
      }
      return true
    })
  }
  return widths
}

describe('table column widths are left to the browser', () => {
  it('a table the app inserts stores no width on any column', async () => {
    await withEditor('', async (ed) => {
      const view = ed.getView()
      insertTable(view, 2, 3)
      // `width: 100%` + `table-layout: auto` + no colwidth anywhere means the
      // browser alone decides how the available width is shared.
      expect(columnWidths(view)).toEqual([null, null, null, null, null, null])
    })
  })

  it('typing into a cell writes no width, so the browser re-lays the table out', async () => {
    await withEditor(TABLE, async (ed) => {
      const view = ed.getView()
      placeCursor(view, 1, 0)
      const from = view.state.selection.from

      typeText(view, ' a value much longer than the column', from)

      // If any keystroke had frozen a width, the model would now disagree with
      // the content-driven layout; it stays null, which is exactly why every
      // input can move the other columns.
      expect(columnWidths(view)).toEqual([null, null, null, null])
    })
  })

  it('a width set by the resize path is kept while typing but is session-only', async () => {
    await withEditor(TABLE, async (ed) => {
      const view = ed.getView()
      placeCursor(view, 1, 0)
      expect(setColumnWidth(view, 0, 777)).toBe(true)

      const from = view.state.selection.from
      typeText(view, 'x', from)
      // A width in the document survives content changes — the mechanism for a
      // stable layout exists; the choice is whether to populate it on insert.
      expect(columnWidths(view)).toEqual([[777], null, [777], null])

      const md = await ed.save()
      // GFM has no column-width syntax, so the width is not written to the file
      // and a reopened note starts with no widths again.
      expect(md).not.toContain('777')
      await ed.open(md)
      expect(columnWidths(view)).toEqual([null, null, null, null])
    })
  })
})
