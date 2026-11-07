/**
 * Switching the view mode without losing the pane being left.
 *
 * Both editors publish through their own debounce timer, and the incoming pane
 * reads `tab.content` when it mounts. Flipping `view.mode` first tears the old
 * pane down before its serialization lands, so the last characters typed before
 * the click never reach the new pane — or reach it as a second, later document
 * that resets the caret. This lives beside the two panes rather than in the
 * view store so the store keeps no dependency on the editor services.
 */
import { flushEdits } from '../services/editor-ownership'
import type { useViewStore, ViewMode } from '../stores/view'

export async function switchViewMode(
  view: ReturnType<typeof useViewStore>,
  mode: ViewMode,
): Promise<void> {
  if (mode === view.mode) return
  await flushEdits()
  view.setMode(mode)
}
