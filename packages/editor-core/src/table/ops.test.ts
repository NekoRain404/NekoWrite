import { afterEach, describe, expect, it } from 'vitest'
import { undo, undoDepth } from '@milkdown/prose/history'
import { TextSelection } from '@milkdown/prose/state'
import type { Node } from '@milkdown/prose/model'
import type { EditorView } from '@milkdown/prose/view'
import { selectedRect } from '@milkdown/prose/tables'

import { basicPlugins, createEditor } from '../editor'
import {
  addColumnAfter,
  addColumnBefore,
  addRowAfter,
  deleteColumnAtCursor,
  deleteRowAtCursor,
  deleteTableAtCursor,
  setCellAlignment,
  setColumnWidth,
  tableColCount,
  tableRowCount,
  toggleHeaderRow,
} from './ops'

afterEach(() => {
  document.body.innerHTML = ''
})

interface Harness {
  editor: ReturnType<typeof createEditor>
  view: EditorView
}

async function makeTable(rows = 3, cols = 3): Promise<Harness> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const editor = createEditor(el, { plugins: basicPlugins })
  await editor.open('')
  const view = editor.getView()

  const cells = Array.from({ length: cols }, () =>
    view.state.schema.nodes.table_cell.createAndFill(),
  ).filter((n): n is Node => n !== null)
  const headerCells = Array.from({ length: cols }, () =>
    view.state.schema.nodes.table_header.createAndFill(),
  ).filter((n): n is Node => n !== null)
  const rowNodes = Array.from({ length: rows }, (_, i) =>
    i === 0
      ? view.state.schema.nodes.table_header_row.create(null, headerCells)
      : view.state.schema.nodes.table_row.create(null, cells),
  )
  const table = view.state.schema.nodes.table.create(null, rowNodes)
  // Setup is not a user edit: keep it out of undo history so each op below is
  // an isolated single undo step (matching the single-undo-per-gesture policy).
  view.dispatch(view.state.tr.replaceSelectionWith(table).setMeta('addToHistory', false))

  // Drop the cursor into the first header cell so selectedRect() resolves.
  let tablePos: number | null = null
  view.state.doc.descendants((n, p) => {
    if (n.type.name === 'table') {
      tablePos = p
      return false
    }
    return true
  })
  view.dispatch(
    view.state.tr
      .setSelection(TextSelection.create(view.state.doc, tablePos! + 3))
      .setMeta('addToHistory', false),
  )
  return { editor, view }
}

function placeCursor(view: EditorView, row: number, col: number): void {
  const rect = selectedRect(view.state)
  const cellPos = rect.tableStart + rect.map.positionAt(row, col, rect.table)
  view.dispatch(
    view.state.tr.setSelection(TextSelection.create(view.state.doc, cellPos + 1)),
  )
}

function cellType(view: EditorView, row: number, col: number): string | null {
  const rect = selectedRect(view.state)
  const cellPos = rect.tableStart + rect.map.positionAt(row, col, rect.table)
  return view.state.doc.nodeAt(cellPos)?.type.name ?? null
}


/**
 * Open a real Markdown table, the way a note reaches the editor.
 *
 * The `makeTable` harness above builds cells from the schema instead, and
 * `createAndFill()` takes the schema's `alignment` DEFAULT (`'left'`, not
 * null) — so every column of a schema-built table already carries an explicit
 * left marker and there is no unmarked column left to tell a stray write
 * apart from. A table parsed from Markdown is what the user has.
 */
async function openTable(md: string): Promise<Harness> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const editor = createEditor(el, { plugins: basicPlugins })
  await editor.open(md)
  return { editor, view: editor.getView() }
}

/**
 * The saved delimiter row as one colon shape per column: `:-` left, `-:`
 * right, `:-:` center, `-` neither. Runs of hyphens collapse to one, because
 * how MANY hyphens a column gets is remark-stringify's re-padding and belongs
 * to `serialize-fuzz.test.ts`; what this file is about is the colons — which
 * column got them, and which side of the hyphens they sit on.
 */
async function delimiterColons(editor: Harness['editor']): Promise<string[]> {
  return (await editor.save())
    .trim()
    .split('\n')[1]
    .split('|')
    .map((cell) => cell.trim())
    .filter((cell) => cell !== '')
    .map((cell) => cell.replace(/-+/g, '-'))
}

describe('table structural ops', () => {
  it('addRowAfter grows the table by one data row, single undo', async () => {
    const { editor, view } = await makeTable(3, 3)
    placeCursor(view, 1, 0)
    expect(tableRowCount(view)).toBe(3)
    const before = undoDepth(view.state)

    const ok = addRowAfter(view)
    expect(ok).toBe(true)
    expect(tableRowCount(view)).toBe(4)
    expect(undoDepth(view.state)).toBe(before + 1)
    expect((await editor.save()).trim().split('\n')).toHaveLength(5)
    editor.destroy()
  })

  it('deleteRowAtCursor only removes a non-header, non-last data row', async () => {
    const { editor, view } = await makeTable(4, 3)
    placeCursor(view, 1, 0)
    let ok = deleteRowAtCursor(view)
    expect(ok).toBe(true)
    expect(tableRowCount(view)).toBe(3)

    // Still 2 data rows left: deletable again -> header + 1 data row.
    placeCursor(view, 1, 0)
    ok = deleteRowAtCursor(view)
    expect(ok).toBe(true)
    expect(tableRowCount(view)).toBe(2)

    // Now only the header + 1 data row remains: the last data row is protected.
    placeCursor(view, 1, 0)
    ok = deleteRowAtCursor(view)
    expect(ok).toBe(false)
    expect(tableRowCount(view)).toBe(2)
    editor.destroy()
  })

  it('deleteRowAtCursor refuses the header row', async () => {
    const { editor, view } = await makeTable(3, 3)
    placeCursor(view, 0, 0)
    const ok = deleteRowAtCursor(view)
    expect(ok).toBe(false)
    expect(tableRowCount(view)).toBe(3)
    editor.destroy()
  })

  it('addColumnAfter inserts a column, single undo', async () => {
    const { editor, view } = await makeTable(3, 2)
    placeCursor(view, 1, 0)
    expect(tableColCount(view)).toBe(2)
    const before = undoDepth(view.state)
    const ok = addColumnAfter(view)
    expect(ok).toBe(true)
    expect(tableColCount(view)).toBe(3)
    expect(undoDepth(view.state)).toBe(before + 1)
    editor.destroy()
  })

  it('addColumnAfter and addColumnBefore leave the new column unaligned', async () => {
    // `addColumn` fills the new column through `createAndFill()` (the schema's
    // `'left'` default) or copies a neighbouring cell's attrs, so a column added
    // to the right of `| - | - | - |` came out `:---` while the columns either
    // side stayed `-`. A column the author has not marked has to look like one.
    // Both ends as well as the middle: at a table edge `addColumn` takes its
    // OTHER branch (`refColumn == null`, a bare `createAndFill()`), and it is
    // that branch the reported `:-----` came out of.
    for (const [add, col, expected] of [
      [addColumnAfter, 0, ['-', '-', '-', '-']],
      [addColumnAfter, 2, ['-', '-', '-', '-']],
      [addColumnBefore, 0, ['-', '-', '-', '-']],
      [addColumnBefore, 2, ['-', '-', '-', '-']],
    ] as const) {
      const { editor, view } = await openTable('| A | B | C |\n| - | - | - |\n| 1 | 2 | 3 |\n')
      placeCursor(view, 1, col)
      expect(add(view)).toBe(true)
      expect(await delimiterColons(editor)).toEqual(expected)
      editor.destroy()
    }
  })

  it('an added column inherits no alignment from its neighbour either', async () => {
    // The middle-insert path copies a reference cell's attrs, so this is the
    // other half: a right-aligned neighbour must not donate its alignment to a
    // column the author has not marked.
    const { editor, view } = await openTable('| A | B | C |\n| --- | ---: | :-: |\n| 1 | 2 | 3 |\n')
    placeCursor(view, 1, 1)

    expect(addColumnAfter(view)).toBe(true)
    expect(await delimiterColons(editor)).toEqual(['-', '-:', '-', ':-:'])
    editor.destroy()
  })

  it('deleteColumnAtCursor removes a column but never the last', async () => {
    const { editor, view } = await makeTable(3, 3)
    placeCursor(view, 1, 1)
    let ok = deleteColumnAtCursor(view)
    expect(ok).toBe(true)
    expect(tableColCount(view)).toBe(2)

    placeCursor(view, 1, 0)
    ok = deleteColumnAtCursor(view)
    expect(ok).toBe(true)
    expect(tableColCount(view)).toBe(1)

    placeCursor(view, 1, 0)
    ok = deleteColumnAtCursor(view)
    expect(ok).toBe(false)
    expect(tableColCount(view)).toBe(1)
    editor.destroy()
  })

  it('toggleHeaderRow promotes the selected row to the header', async () => {
    const { editor, view } = await makeTable(4, 3)
    expect(cellType(view, 0, 0)).toBe('table_header')
    expect(cellType(view, 2, 0)).toBe('table_cell')

    placeCursor(view, 2, 0)
    const ok = toggleHeaderRow(view)
    expect(ok).toBe(true)

    // Original header demoted to data, the selected row promoted to header.
    expect(cellType(view, 0, 0)).toBe('table_header')
    expect(cellType(view, 2, 0)).toBe('table_cell')
    expect(await editor.save()).toContain('|')
    editor.destroy()
  })

  /**
   * Which COLUMN the alignment landed on, and which way its colons lean.
   *
   * The earlier form of this case was `expect(md).toMatch(/\| :---: |/)` — a
   * pattern any column satisfies, so it passed whichever column the op picked
   * and whichever direction it wrote. It named a column and asserted none. The
   * three cases below are the same action on three different columns: between
   * them an off-by-one column, or `left` and `right` swapped, fails here.
   */
  it('setCellAlignment writes the colons of the chosen column, and only there', async () => {
    // One case per column. `left` and `right` are read as the colons GFM puts
    // BEFORE and AFTER the hyphens (`:--`, `--:`, `:-:` — markdown-table's own
    // mapping), which is the direction the report is about.
    for (const [col, align, expected] of [
      [0, 'right', ['-:', '-', '-']],
      [1, 'center', ['-', ':-:', '-']],
      [2, 'right', ['-', '-', '-:']],
    ] as const) {
      const { editor, view } = await openTable('| a | b | c |\n| - | - | - |\n| 1 | 2 | 3 |\n')
      placeCursor(view, 1, col)
      expect(setCellAlignment(view, align)).toBe(true)
      expect(await delimiterColons(editor)).toEqual(expected)
      editor.destroy()
    }
  })

  it('setCellAlignment leaves every other column exactly as it found it', async () => {
    // A table the author aligned by hand, with one column deliberately
    // unmarked: aligning the first column must not respell the other two.
    const { editor, view } = await openTable('| a | b | c |\n| :-: | --- | --: |\n| 1 | 2 | 3 |\n')
    placeCursor(view, 1, 0)

    expect(setCellAlignment(view, 'right')).toBe(true)
    expect(await delimiterColons(editor)).toEqual(['-:', '-', '-:'])
    editor.destroy()
  })

  it('an aligned file saved without an edit keeps every colon', async () => {
    // The other half of the same contract, and a data one: `:---` (explicit
    // left), `:---:` (center), `---:` (right) and a bare `---` (none) are the
    // author's, and opening the note and saving it must not respell any of
    // them. Only the hyphen padding moves, which is remark-stringify's own
    // re-spacing of the delimiter row (`serialize-fuzz.test.ts` pins that too).
    const { editor } = await openTable('| l | c | r | n |\n| :--- | :---: | ---: | --- |\n| 1 | 2 | 3 | 4 |\n')

    expect(await delimiterColons(editor)).toEqual([':-', ':-:', '-:', '-'])
    editor.destroy()
  })

  it('setCellAlignment is a single undo step', async () => {
    const { editor, view } = await makeTable(3, 3)
    placeCursor(view, 1, 0)
    const before = undoDepth(view.state)
    setCellAlignment(view, 'right')
    expect(undoDepth(view.state)).toBe(before + 1)
    editor.destroy()
  })

  it('deleteTableAtCursor removes the whole table in one undo step', async () => {
    // Ends with the table so open() leaves the caret inside it; the paragraph
    // before it must survive, and the undo must bring the table back whole.
    const { editor, view } = await openTable('before\n\n| A | B |\n| - | - |\n| 1 | 2 |\n')
    expect(tableRowCount(view)).toBe(2)
    const before = undoDepth(view.state)

    expect(deleteTableAtCursor(view)).toBe(true)
    expect(tableRowCount(view)).toBe(0)
    expect(undoDepth(view.state)).toBe(before + 1)
    expect(await editor.save()).toContain('before')

    expect(undo(view.state, view.dispatch)).toBe(true)
    expect(tableRowCount(view)).toBe(2)
    editor.destroy()
  })

  it('deleteTableAtCursor returns false outside a table', async () => {
    const { editor, view } = await openTable('plain text\n')
    expect(deleteTableAtCursor(view)).toBe(false)
    expect(await editor.save()).toBe('plain text\n')
    editor.destroy()
  })

  it('setColumnWidth writes colwidth attrs on the column cells', async () => {
    const { view } = await makeTable(3, 3)
    placeCursor(view, 1, 1)
    const ok = setColumnWidth(view, 1, 120)
    expect(ok).toBe(true)
    const rect = selectedRect(view.state)
    const cellPos = rect.tableStart + rect.map.positionAt(0, 1, rect.table)
    const cell = view.state.doc.nodeAt(cellPos) as Node
    expect(cell.attrs.colwidth).toEqual([120])
  })
})
