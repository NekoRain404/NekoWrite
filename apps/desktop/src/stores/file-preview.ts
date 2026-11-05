/**
 * Which file the preview overlay is showing, if any.
 *
 * This is deliberately NOT a tab. A media file has no editor state, no dirty
 * flag and no save transaction, and modelling one as an `OpenTab` would put a
 * row in the tab bar that every save, autosave, session-restore and close path
 * has to learn to skip. The overlay covers the editor area instead: the note
 * behind it keeps its editor instance, undo history and scroll position, and
 * closing the preview returns to exactly what was on screen before.
 *
 * `App.vue` closes the overlay when the active tab changes, so opening a note
 * from anywhere (tree, palette, recent list) is the one gesture that dismisses
 * it. The store itself does not do that: a store reaching into the tab store
 * would be the second owner of "which surface is in front".
 */

import { defineStore } from 'pinia'
import { ref } from 'vue'
import { baseName } from '../services/paths'
import { previewKindOf, type PreviewKind } from '../services/file-preview'

export interface FilePreviewRequest {
  path: string
  name: string
  kind: PreviewKind
}

export const useFilePreviewStore = defineStore('filePreview', () => {
  const request = ref<FilePreviewRequest | null>(null)
  /**
   * The file a click asked for while the overlay held unsaved edits. The store
   * cannot answer "is this file dirty" — that belongs to the editor the overlay
   * owns — so the overlay installs a leave guard and the click is parked here
   * until the reader answers the discard question. A click that replaced the
   * request directly would discard those edits without ever asking.
   */
  const pendingPath = ref<string | null>(null)
  /** Asked before a different file replaces the current one. Returns false when
   *  the overlay has shown its own confirmation instead. */
  let leaveGuard: (() => boolean) | null = null

  function setLeaveGuard(guard: (() => boolean) | null): void {
    leaveGuard = guard
  }

  function open(path: string): void {
    if (request.value?.path === path) return
    if (request.value !== null && leaveGuard !== null && !leaveGuard()) {
      pendingPath.value = path
      return
    }
    request.value = { path, name: baseName(path) || path, kind: previewKindOf(path) }
  }

  function close(): void {
    request.value = null
    pendingPath.value = null
  }

  function clearPending(): void {
    pendingPath.value = null
  }

  /** Take the file parked by a refused open. Resolves false when nothing was
   *  waiting; the caller then closes instead. */
  function consumePending(): boolean {
    const path = pendingPath.value
    pendingPath.value = null
    if (path === null) return false
    request.value = { path, name: baseName(path) || path, kind: previewKindOf(path) }
    return true
  }

  return { request, pendingPath, setLeaveGuard, open, close, clearPending, consumePending }
})
