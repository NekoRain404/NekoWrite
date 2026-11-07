/**
 * Which note the export preview is laying out, if any.
 *
 * The preview is a document surface, not a settings field. Settings → Export
 * and a note card's own "Export PDF" open the same dialog, so its visibility
 * belongs to neither caller's component state: a dialog mounted inside the
 * settings section could not be reached from the note list at all.
 *
 * `notePath` is `null` for "the active tab" — the settings entry point exports
 * the open note — and a path for the note a card menu was opened on. The path
 * is read when the dialog opens, not now: the dialog owns the latest-text
 * rule (`readTargetContent`), exactly as the HTML export does.
 */
import { defineStore } from 'pinia'
import { ref } from 'vue'

export const useExportPreviewStore = defineStore('exportPreview', () => {
  const open = ref(false)
  const notePath = ref<string | null>(null)

  /** Open the preview for `path`, or for the active tab when it is omitted. */
  function openFor(path: string | null = null): void {
    notePath.value = path
    open.value = true
  }

  function close(): void {
    open.value = false
  }

  return { open, notePath, openFor, close }
})
