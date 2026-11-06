/**
 * Office-style keyboard movement inside GFM tables.
 *
 * prosemirror-tables' stock arrow binding already crosses cells, but at the
 * table's outer edge it deliberately walks the caret OUT of the table, and its
 * horizontal move is a "nearest text position" search rather than a cell move.
 * That is the jumping this plugin removes: at a cell's visual edge the matching
 * arrow crosses into the neighbouring cell, wraps between rows in reading
 * order, and at the table's outer edge there is no cell to cross into, so the
 * key is consumed and the caret stays where it is.
 *
 * The structural shortcuts (Mod-Enter / Mod-Shift-Enter) live here too because
 * they share the same guards: they must not fire outside a table, over a
 * CellSelection, or while an IME composition is running. Each inserts a row
 * through `ops.ts`, so one gesture is still one undo step.
 */

import type { Node } from '@milkdown/prose/model'
import { Plugin, PluginKey, TextSelection } from '@milkdown/prose/state'
import type { EditorState } from '@milkdown/prose/state'
import type { EditorView } from '@milkdown/prose/view'
import { CellSelection, isInTable, selectedRect } from '@milkdown/prose/tables'

import { addRowAfter, addRowBefore } from './ops'

export const TABLE_NAVIGATION_PLUGIN_KEY = 'nekowite.tableNavigation'

/** The four arrows this plugin understands, mapped to `endOfTextblock` names. */
const ARROW_DIRECTIONS = {
  ArrowUp: 'up',
  ArrowDown: 'down',
  ArrowLeft: 'left',
  ArrowRight: 'right',
} as const

type ArrowKey = keyof typeof ARROW_DIRECTIONS
type Direction = (typeof ARROW_DIRECTIONS)[ArrowKey]

function isArrowKey(key: string): key is ArrowKey {
  return key in ARROW_DIRECTIONS
}

/**
 * A modifier held with an arrow means selection motion (Shift), word or line
 * motion (Ctrl/Alt) or a window gesture (Meta). None of those is cell
 * navigation, and swallowing Shift would break extending a selection across
 * cells, so every modified arrow falls through untouched.
 */
function hasModifier(event: KeyboardEvent): boolean {
  return event.shiftKey || event.ctrlKey || event.metaKey || event.altKey
}

/**
 * Offset 0 of the cell's paragraph.
 *
 * Two opening tokens sit before a cell's text: the cell's own and the
 * paragraph's (`cellContent: 'paragraph'` in the GFM schema). Positions here
 * are absolute document positions, which is what `TextSelection.create` wants.
 */
function firstTextPosition(cellPos: number): number {
  return cellPos + 2
}

/**
 * The end of the cell paragraph's content.
 *
 * The cell's `nodeSize` covers the cell's own two tokens plus the paragraph's
 * two; subtracting both closing tokens lands on the position between the last
 * inline node and the paragraph's closing token — where a caret sits after
 * typing in that cell.
 */
function endOfTextPosition(doc: Node, cellPos: number): number | null {
  const cell = doc.nodeAt(cellPos)
  if (!cell) return null
  return cellPos + cell.nodeSize - 2
}

/**
 * The selection an arrow should produce, or `null` at the table's outer edge,
 * where the caller consumes the key without moving.
 *
 * Horizontal movement follows reading order: Right enters the next cell and
 * wraps to the first cell of the row below; Left enters the previous cell and
 * wraps to the last cell of the row above. Vertical movement holds the column.
 * Only Left lands at the END of its destination (Office puts the caret after
 * the text you came from); every other arrow lands at the start.
 *
 * The row after a cell is `rect.bottom` (not `top + 1`), so a cell that spans
 * rows wraps past its whole span instead of landing inside itself again.
 */
function selectionForArrow(
  state: EditorState,
  direction: Direction,
): TextSelection | null {
  const rect = selectedRect(state)
  const { map, table, tableStart } = rect
  const cellAt = (row: number, col: number): number =>
    tableStart + map.positionAt(row, col, table)

  switch (direction) {
    case 'right': {
      if (rect.right < map.width) {
        const target = cellAt(rect.top, rect.right)
        return TextSelection.create(state.doc, firstTextPosition(target))
      }
      if (rect.bottom >= map.height) return null
      return TextSelection.create(state.doc, firstTextPosition(cellAt(rect.bottom, 0)))
    }
    case 'left': {
      let target: number | null = null
      if (rect.left > 0) target = cellAt(rect.top, rect.left - 1)
      else if (rect.top > 0) target = cellAt(rect.top - 1, map.width - 1)
      if (target === null) return null
      const end = endOfTextPosition(state.doc, target)
      return end === null ? null : TextSelection.create(state.doc, end)
    }
    case 'up': {
      if (rect.top <= 0) return null
      const target = cellAt(rect.top - 1, rect.left)
      return TextSelection.create(state.doc, firstTextPosition(target))
    }
    case 'down': {
      if (rect.bottom >= map.height) return null
      const target = cellAt(rect.bottom, rect.left)
      return TextSelection.create(state.doc, firstTextPosition(target))
    }
  }
}

/**
 * Move the caret across a cell boundary. Returns false whenever the keystroke
 * is not ours, so ProseMirror and the browser keep their normal behaviour.
 *
 * `endOfTextblock` is the visual test: it is true only when the caret is at the
 * edge of the rendered text, so arrow keys still move WITHIN a cell (including
 * across wrapped lines) until the visual edge is reached.
 */
function navigate(view: EditorView, event: KeyboardEvent): boolean {
  if (hasModifier(event)) return false
  const key = event.key
  if (!isArrowKey(key)) return false
  const { selection } = view.state
  // A CellSelection or an extended TextSelection is a range, not a caret; the
  // arrow belongs to the selection, not to cell navigation.
  if (!(selection instanceof TextSelection) || !selection.empty) return false
  if (!isInTable(view.state)) return false
  if (!view.endOfTextblock(ARROW_DIRECTIONS[key])) return false

  const target = selectionForArrow(view.state, ARROW_DIRECTIONS[key])
  if (target === null) {
    // The outer edge: nowhere to go. Consume the key rather than returning
    // false, because the next handler in line is the stock table keymap, whose
    // vertical arrows deliberately move the caret OUT of the table.
    return true
  }
  view.dispatch(view.state.tr.setSelection(target).scrollIntoView())
  return true
}

/**
 * Mod-Enter inserts a row below the current one; Mod-Shift-Enter inserts one
 * above. Both go through the structural ops (one transaction), and neither
 * fires over a CellSelection: "insert after the selected rows" would silently
 * pick one edge of a multi-row selection the user did not choose.
 */
function structure(view: EditorView, event: KeyboardEvent): boolean {
  if (event.key !== 'Enter') return false
  if (!event.ctrlKey && !event.metaKey) return false
  if (event.altKey) return false
  if (view.state.selection instanceof CellSelection) return false
  if (!isInTable(view.state)) return false
  return event.shiftKey ? addRowBefore(view) : addRowAfter(view)
}

export const tableNavigationPlugin = new Plugin({
  key: new PluginKey(TABLE_NAVIGATION_PLUGIN_KEY),
  props: {
    handleKeyDown(view: EditorView, event: KeyboardEvent): boolean {
      // While an IME composes, the arrow keys belong to the composition (and
      // Enter commits it). Moving the caret ourselves would tear the syllable
      // being typed apart.
      if (view.composing) return false
      if (structure(view, event)) return true
      return navigate(view, event)
    },
  },
})
