import { afterEach, describe, expect, it, vi } from 'vitest'
import { undo, undoDepth } from '@milkdown/prose/history'
import { TextSelection } from '@milkdown/prose/state'
import type { EditorView } from '@milkdown/prose/view'
import { CellSelection, selectedRect } from '@milkdown/prose/tables'

import { gridText, placeCursor, selectCells, tables, withEditor } from '../testkit'
import { tableNavigationPlugin } from './navigation'

/**
 * The grid every navigation test starts from: a header plus two data rows, so
 * each arrow has a neighbour on both sides and a table edge to stop at.
 */
const GRID =
  '| H1 | H2 | H3 |\n| - | - | - |\n| a | b | c |\n| d | e | f |\n'

afterEach(() => {
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

/** Put the caret in the first cell, whatever `open()` left selected. */
function enterTable(view: EditorView): void {
  const table = tables(view)[0]
  if (!table) throw new Error('test document has no table')
  view.dispatch(
    view.state.tr
      .setSelection(TextSelection.create(view.state.doc, table.pos + 4))
      .setMeta('addToHistory', false),
  )
}

/** The absolute position where a cell's text starts. */
function cellTextStart(view: EditorView, row: number, col: number): number {
  const rect = selectedRect(view.state)
  return rect.tableStart + rect.map.positionAt(row, col, rect.table) + 2
}

/** The absolute position at the end of a cell's paragraph. */
function cellTextEnd(view: EditorView, row: number, col: number): number {
  const rect = selectedRect(view.state)
  const cellPos = rect.tableStart + rect.map.positionAt(row, col, rect.table)
  const cell = view.state.doc.nodeAt(cellPos)
  if (!cell) throw new Error(`no cell at row ${row}, column ${col}`)
  return cellPos + cell.nodeSize - 2
}

/** The session through the view's keydown prop chain, as the browser would. */
function press(view: EditorView, key: string, init: KeyboardEventInit = {}): boolean {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init })
  return Boolean(view.someProp('handleKeyDown', (handler) => handler(view, event)))
}

/**
 * Ask THIS plugin only, not the stock prosemirror-tables keymap behind it.
 *
 * The fall-through cases cannot be measured through `someProp`: GFM's
 * `tableEditing` has its own Arrow and Enter bindings (and commonmark binds
 * plain Enter), so the prop chain legitimately reports "handled" right after
 * this plugin declines. Nothing intercepts means nothing here returns true —
 * the plugin leaves the built-in behaviour in place.
 */
function pressOnlyThisPlugin(
  view: EditorView,
  key: string,
  init: KeyboardEventInit = {},
): boolean {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init })
  const handler = tableNavigationPlugin.props.handleKeyDown as
    | ((view: EditorView, event: KeyboardEvent) => boolean | void)
    | undefined
  return Boolean(handler?.(view, event))
}

/** Pretend the caret is at the visual edge the plugin asks ProseMirror about. */
function atTextblockEdge(view: EditorView): void {
  vi.spyOn(view, 'endOfTextblock').mockReturnValue(true)
}

async function withGrid(fn: (view: EditorView) => void): Promise<void> {
  await withEditor(GRID, async (ed) => {
    const view = ed.getView()
    enterTable(view)
    fn(view)
  })
}

describe('arrow navigation crosses cell boundaries', () => {
  it('ArrowRight at the end of a cell moves to the next cell start', async () => {
    await withGrid((view) => {
      placeCursor(view, 1, 0)
      atTextblockEdge(view)
      expect(press(view, 'ArrowRight')).toBe(true)
      expect(view.state.selection.from).toBe(cellTextStart(view, 1, 1))
      expect(view.state.selection.empty).toBe(true)
    })
  })

  it('ArrowRight at the end of a row wraps to the first cell of the next row', async () => {
    await withGrid((view) => {
      placeCursor(view, 1, 2)
      atTextblockEdge(view)
      expect(press(view, 'ArrowRight')).toBe(true)
      expect(view.state.selection.from).toBe(cellTextStart(view, 2, 0))
    })
  })

  it('ArrowRight at the last cell is a no-op', async () => {
    await withGrid((view) => {
      placeCursor(view, 2, 2)
      atTextblockEdge(view)
      const before = view.state.selection.from
      expect(press(view, 'ArrowRight')).toBe(true)
      expect(view.state.selection.from).toBe(before)
    })
  })

  it('ArrowLeft at the start of a cell moves to the previous cell end', async () => {
    await withGrid((view) => {
      placeCursor(view, 1, 1)
      atTextblockEdge(view)
      expect(press(view, 'ArrowLeft')).toBe(true)
      expect(view.state.selection.from).toBe(cellTextEnd(view, 1, 0))
    })
  })

  it('ArrowLeft at the start of a row wraps to the last cell of the row above', async () => {
    await withGrid((view) => {
      placeCursor(view, 2, 0)
      atTextblockEdge(view)
      expect(press(view, 'ArrowLeft')).toBe(true)
      expect(view.state.selection.from).toBe(cellTextEnd(view, 1, 2))
    })
  })

  it('ArrowLeft at the first cell is a no-op', async () => {
    await withGrid((view) => {
      placeCursor(view, 0, 0)
      atTextblockEdge(view)
      const before = view.state.selection.from
      expect(press(view, 'ArrowLeft')).toBe(true)
      expect(view.state.selection.from).toBe(before)
    })
  })

  it('ArrowUp moves to the same column in the row above', async () => {
    await withGrid((view) => {
      placeCursor(view, 2, 1)
      atTextblockEdge(view)
      expect(press(view, 'ArrowUp')).toBe(true)
      expect(view.state.selection.from).toBe(cellTextStart(view, 1, 1))
    })
  })

  it('ArrowUp in the header row is a no-op', async () => {
    await withGrid((view) => {
      placeCursor(view, 0, 1)
      atTextblockEdge(view)
      const before = view.state.selection.from
      expect(press(view, 'ArrowUp')).toBe(true)
      expect(view.state.selection.from).toBe(before)
    })
  })

  it('ArrowDown moves to the same column in the row below', async () => {
    await withGrid((view) => {
      placeCursor(view, 0, 2)
      atTextblockEdge(view)
      expect(press(view, 'ArrowDown')).toBe(true)
      expect(view.state.selection.from).toBe(cellTextStart(view, 1, 2))
    })
  })

  it('ArrowDown in the last row is a no-op', async () => {
    await withGrid((view) => {
      placeCursor(view, 2, 1)
      atTextblockEdge(view)
      const before = view.state.selection.from
      expect(press(view, 'ArrowDown')).toBe(true)
      expect(view.state.selection.from).toBe(before)
    })
  })

  it('an arrow that is not at the visual edge stays inside the text', async () => {
    await withGrid((view) => {
      placeCursor(view, 1, 1)
      // endOfTextblock false is what the browser reports mid-line; the plugin
      // must not jump a whole cell while the caret still has text to cross.
      vi.spyOn(view, 'endOfTextblock').mockReturnValue(false)
      const before = view.state.selection.from
      expect(pressOnlyThisPlugin(view, 'ArrowRight')).toBe(false)
      expect(view.state.selection.from).toBe(before)
    })
  })
})

describe('arrow navigation guards', () => {
  it('never handles an arrow with Shift, Ctrl, Meta or Alt held', async () => {
    await withGrid((view) => {
      placeCursor(view, 1, 0)
      atTextblockEdge(view)
      for (const modifier of ['shiftKey', 'ctrlKey', 'metaKey', 'altKey'] as const) {
        const before = view.state.selection.from
        expect(pressOnlyThisPlugin(view, 'ArrowRight', { [modifier]: true }), modifier).toBe(false)
        expect(view.state.selection.from, modifier).toBe(before)
      }
    })
  })

  it('leaves Shift-Arrow to the stock cell-selection extension', async () => {
    await withGrid((view) => {
      placeCursor(view, 1, 0)
      atTextblockEdge(view)
      // Our plugin declines; the GFM table keymap's Shift-Arrow binding turns
      // the same keystroke into a CellSelection, which is what must keep
      // working when a user extends across cells.
      expect(press(view, 'ArrowRight', { shiftKey: true })).toBe(true)
      expect(view.state.selection).toBeInstanceOf(CellSelection)
    })
  })

  it('does not intercept a CellSelection', async () => {
    await withGrid((view) => {
      selectCells(view, 1, 0, 1, 1)
      expect(view.state.selection).toBeInstanceOf(CellSelection)
      atTextblockEdge(view)
      expect(pressOnlyThisPlugin(view, 'ArrowRight')).toBe(false)
      expect(view.state.selection).toBeInstanceOf(CellSelection)
    })
  })

  it('does not intercept a non-empty TextSelection', async () => {
    await withGrid((view) => {
      placeCursor(view, 1, 0)
      const from = view.state.selection.from
      view.dispatch(
        view.state.tr.setSelection(
          TextSelection.create(view.state.doc, from, from + 1),
        ),
      )
      atTextblockEdge(view)
      expect(pressOnlyThisPlugin(view, 'ArrowRight')).toBe(false)
      expect(view.state.selection.from).toBe(from)
      expect(view.state.selection.to).toBe(from + 1)
    })
  })

  it('does not intercept while an IME composition is running', async () => {
    await withGrid((view) => {
      placeCursor(view, 1, 0)
      atTextblockEdge(view)
      vi.spyOn(view, 'composing', 'get').mockReturnValue(true)
      const before = view.state.selection.from
      expect(pressOnlyThisPlugin(view, 'ArrowRight')).toBe(false)
      expect(view.state.selection.from).toBe(before)
    })
  })

  it('does not intercept arrows outside a table', async () => {
    await withEditor('plain text\n', async (ed) => {
      const view = ed.getView()
      atTextblockEdge(view)
      const before = view.state.selection.from
      expect(pressOnlyThisPlugin(view, 'ArrowRight')).toBe(false)
      expect(view.state.selection.from).toBe(before)
    })
  })
})

describe('structural shortcuts', () => {
  it('Mod-Enter inserts a row below the current one in one undo step', async () => {
    await withGrid((view) => {
      placeCursor(view, 1, 0)
      const before = undoDepth(view.state)
      expect(press(view, 'Enter', { ctrlKey: true })).toBe(true)
      expect(gridText(view)).toEqual(['H1', 'H2', 'H3', 'a', 'b', 'c', '', '', '', 'd', 'e', 'f'])
      expect(undoDepth(view.state)).toBe(before + 1)

      expect(undo(view.state, view.dispatch)).toBe(true)
      expect(gridText(view)).toEqual(['H1', 'H2', 'H3', 'a', 'b', 'c', 'd', 'e', 'f'])
    })
  })

  it('Mod-Shift-Enter inserts a row above the current one', async () => {
    await withGrid((view) => {
      placeCursor(view, 1, 0)
      expect(press(view, 'Enter', { metaKey: true, shiftKey: true })).toBe(true)
      expect(gridText(view)).toEqual(['H1', 'H2', 'H3', '', '', '', 'a', 'b', 'c', 'd', 'e', 'f'])
    })
  })

  it('does not intercept the shortcuts over a CellSelection', async () => {
    await withGrid((view) => {
      selectCells(view, 1, 0, 1, 1)
      const rows = gridText(view).length
      expect(pressOnlyThisPlugin(view, 'Enter', { ctrlKey: true })).toBe(false)
      expect(gridText(view)).toHaveLength(rows)
    })
  })

  it('does not intercept Enter or Mod-Enter outside a table', async () => {
    await withEditor('plain text\n', async (ed) => {
      const view = ed.getView()
      expect(pressOnlyThisPlugin(view, 'Enter')).toBe(false)
      expect(pressOnlyThisPlugin(view, 'Enter', { ctrlKey: true })).toBe(false)
      expect(gridText(view)).toEqual([])
    })
  })
})
