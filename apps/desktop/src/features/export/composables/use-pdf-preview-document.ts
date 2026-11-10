/**
 * The document behind the export preview: its source, its bytes, and the two
 * commands that send them somewhere.
 *
 * Split out of the dialog because the state and the commands are not the
 * surface: the dialog owns focus, the modal stack and the toolbar, while this
 * file owns the sequence-numbered render (a margin moved twice can finish its
 * first layout last), the target-note read, and Save/Print. The split also
 * keeps the component under §13.1's line rung.
 *
 * Every read is aimed at `targetPath` when one was set — a note card opens the
 * note it was right-clicked on, which is usually not the active tab — and at
 * the active tab only when the settings section opened the preview. The active
 * tab is never a fallback for a named target.
 */
import { computed, ref, watch, type ComputedRef, type Ref, type WritableComputedRef } from 'vue'
import type { SelectOption } from '../../../components/SelectMenu.vue'
import { t } from '../../../i18n'
import { fsService } from '../../../platform/gateways/fs'
import { announce } from '../../../services/announcer'
import { flushEdits } from '../../../services/editor-ownership'
import { describeExportError, notifyError } from '../../../services/errors'
import {
  EXPORT_PAGE_SIZES,
  clampMarginMm,
  type ExportOrientation,
  type ExportPageSize,
} from '../../../services/export-page'
import { exportBaseName, exportFileName, forceExportExtension } from '../../../services/export-name'
import {
  prepareSource,
  renderDocumentAsync,
  toRenderOptions,
} from '../../../services/export-render'
import { toExportRefs } from '../../../services/export-refs'
import {
  PdfExportError,
  createPdfBytes,
  printPdfBytes,
  savePdfToVault,
} from '../../../services/pdf-export'
import {
  noteActionTarget,
  readTargetContent,
  type NoteActionDeps,
} from '../../../services/note-actions'
import { samePath } from '../../../services/paths'
import { useExportPreviewStore } from '../../../stores/export-preview'
import { useRefsStore } from '../../../stores/refs'
import { useSettingsStore } from '../../../stores/settings'
import { useTabsStore } from '../../../stores/tabs'
import { isPathWithinVault } from '../../attachments'

/** Moving a control should settle before the layout runs; this is the same
 *  250ms the app uses for other typed-before-rendered surfaces. */
const DEBOUNCE_MS = 250

export interface PdfPreviewDocument {
  /** The note the dialog was opened for, or `null` for the active tab. */
  targetPath: ComputedRef<string | null>
  pageSize: WritableComputedRef<ExportPageSize>
  orientation: WritableComputedRef<ExportOrientation>
  marginMm: WritableComputedRef<number>
  frontmatter: WritableComputedRef<boolean>
  pageSizeChoices: ComputedRef<SelectOption[]>
  orientationChoices: ComputedRef<SelectOption[]>
  hasNote: ComputedRef<boolean>
  pdfName: ComputedRef<string>
  /** The blob URL the viewer is showing, and the bytes Save and Print send —
   *  the same array, so what was previewed is what leaves the app. */
  pdfUrl: Ref<string | null>
  bytes: Ref<Uint8Array | null>
  busy: Ref<boolean>
  printing: Ref<boolean>
  error: Ref<string | null>
  /** Render once for the newly opened dialog, flushing pending keystrokes. */
  start(): void
  /** Debounced re-render after a paper control changes. */
  schedule(): void
  /** Cancel pending work and drop the bytes; the dialog has closed. */
  reset(): void
  /** Remember that the next render must flush the editor's debounced text. */
  markFlush(): void
  setMargin(event: Event): void
  save(): Promise<void>
  print(): Promise<void>
  /** Release the debounce and blob URL on unmount. */
  dispose(): void
}

export function usePdfPreviewDocument(isOpen: () => boolean): PdfPreviewDocument {
  const tabs = useTabsStore()
  const refs = useRefsStore()
  const settings = useSettingsStore()
  const preview = useExportPreviewStore()

  const targetPath = computed(() => preview.notePath)

  const pageSize = computed<ExportPageSize>({
    get: () => settings.exportPdfPageSize,
    set: (value) => {
      settings.exportPdfPageSize = value
    },
  })
  const orientation = computed<ExportOrientation>({
    get: () => settings.exportPdfOrientation,
    set: (value) => {
      settings.exportPdfOrientation = value
    },
  })
  const marginMm = computed<number>({
    get: () => settings.exportMarginMm,
    set: (value) => {
      settings.exportMarginMm = clampMarginMm(value)
    },
  })
  const frontmatter = computed<boolean>({
    get: () => settings.exportIncludeFrontmatter,
    set: (value) => {
      settings.exportIncludeFrontmatter = value
    },
  })

  const pageSizeChoices = computed<SelectOption[]>(() =>
    EXPORT_PAGE_SIZES.map((size) => ({ value: size, label: t(`settings.export.pageSize${size}`) })),
  )
  const orientationChoices = computed<SelectOption[]>(() => [
    { value: 'portrait', label: t('settings.export.portrait') },
    { value: 'landscape', label: t('settings.export.landscape') },
  ])

  const hasNote = computed(() => {
    if (targetPath.value !== null) return true
    const tab = tabs.activeTab
    return tab !== null && tab.loading !== true
  })
  const pdfName = computed(() =>
    exportFileName(targetPath.value ?? tabs.activeTab?.path ?? null, 'pdf'),
  )

  const pdfUrl = ref<string | null>(null)
  const bytes = ref<Uint8Array | null>(null)
  const busy = ref(false)
  const printing = ref(false)
  const error = ref<string | null>(null)

  let generation = 0
  let timer: ReturnType<typeof setTimeout> | null = null
  let needsFlush = false

  function replaceUrl(next: string | null): void {
    if (pdfUrl.value) URL.revokeObjectURL(pdfUrl.value)
    pdfUrl.value = next
  }

  function cancelPending(): void {
    if (timer !== null) {
      clearTimeout(timer)
      timer = null
    }
  }

  function describePdfError(cause: unknown): string {
    if (cause instanceof PdfExportError) {
      if (cause.code === 'hangul-unsupported') return t('settings.export.pdfKoreanUnsupported')
      if (cause.code === 'font-load-failed') {
        return t('settings.export.pdfFontFailed', { message: cause.message })
      }
    }
    return describeExportError(cause)
  }

  /** The dependencies `readTargetContent` resolves a right-clicked note with;
   *  the tab lookup keys on the target path, never on the active tab. */
  function targetDeps(): NoteActionDeps {
    return {
      read: (vault, path) => fsService.read(vault, path),
      findTab: (path) =>
        tabs.tabs.find((tab) => tab.path !== null && samePath(tab.path, path)) ?? null,
      flushEdits: () => flushEdits(),
      openTab: (path) => tabs.openTab(path),
    }
  }

  /** Render the note and then the PDF. One path for the initial open and every
   *  control change; the sequence check makes the later of two overlapping runs
   *  the only one allowed to publish its bytes. */
  async function generate(): Promise<void> {
    const current = ++generation
    cancelPending()
    error.value = null

    const target = targetPath.value
    const tab = target === null ? tabs.activeTab : null
    if (target === null && (!tab || tab.loading === true)) {
      busy.value = false
      bytes.value = null
      replaceUrl(null)
      return
    }

    busy.value = true
    try {
      // A dialog opened right after typing holds the tab's debounced text;
      // flush once per opening. A target note that is not the active tab is
      // read through `readTargetContent`, which flushes only when its own tab
      // is the mounted one and reads the file otherwise.
      if (tab !== null && needsFlush) {
        await flushEdits()
        needsFlush = false
      }
      if (current !== generation) return

      const path = target ?? tab?.path ?? null
      const source =
        target !== null
          ? await readTargetContent(targetDeps(), tabs.vault, noteActionTarget(target))
          : tab!.content
      if (current !== generation) return

      const html = await renderDocumentAsync(
        prepareSource(source, frontmatter.value),
        toRenderOptions(
          {
            title: exportBaseName(path),
            refs: toExportRefs(refs.refs.values()),
            notePath: path,
          },
          // `'pdf'`, not `'data'`: the engine embeds PNG and JPEG only, so the
          // resolver has to hand it a format it can decode rather than the one
          // a browser could display.
          'pdf',
        ),
      )
      if (current !== generation) return

      const next = await createPdfBytes(html, {
        pageSize: pageSize.value,
        orientation: orientation.value,
        marginMm: marginMm.value,
        title: exportBaseName(path),
      })
      if (current !== generation) return

      bytes.value = next
      // Copy into a plain ArrayBuffer: the viewer and the IPC path must not
      // share a buffer whose ownership pdfmake may still be holding.
      const copy = new Uint8Array(next)
      replaceUrl(URL.createObjectURL(new Blob([copy.buffer], { type: 'application/pdf' })))
    } catch (cause) {
      if (current !== generation) return
      bytes.value = null
      replaceUrl(null)
      error.value = describePdfError(cause)
    } finally {
      if (current === generation) busy.value = false
    }
  }

  function schedule(): void {
    if (!isOpen()) return
    cancelPending()
    timer = setTimeout(() => {
      timer = null
      void generate()
    }, DEBOUNCE_MS)
  }

  function start(): void {
    needsFlush = true
    void generate()
  }

  function reset(): void {
    cancelPending()
    generation += 1
    bytes.value = null
    error.value = null
    busy.value = false
    replaceUrl(null)
  }

  function markFlush(): void {
    needsFlush = true
  }

  function setMargin(event: Event): void {
    marginMm.value = Number((event.target as HTMLInputElement).value)
  }

  async function save(): Promise<void> {
    const data = bytes.value
    if (!data) return
    const path = targetPath.value ?? tabs.activeTab?.path ?? null
    const vault = tabs.vault
    try {
      const chosen = await fsService.saveFileDialog(exportFileName(path, 'pdf'), vault ?? undefined)
      if (!chosen) return
      const savePath = forceExportExtension(chosen, 'pdf')
      if (!vault || !isPathWithinVault(savePath, vault)) {
        notifyError(t('error.exportOutsideVault'))
        return
      }
      const written = await savePdfToVault(vault, savePath, data)
      announce(t('settings.export.pdfSaved', { path: written }))
    } catch (cause) {
      // A rejected native dialog used to escape as an unhandled rejection and
      // look exactly like Save doing nothing.
      notifyError(describeExportError(cause))
    }
  }

  async function print(): Promise<void> {
    const data = bytes.value
    if (!data || printing.value) return
    printing.value = true
    try {
      const result = await printPdfBytes(data)
      const job = result.job_id || result.message
      announce(job ? t('settings.export.pdfPrintJob', { job }) : t('settings.export.pdfPrinting'))
    } catch (cause) {
      notifyError(describeExportError(cause))
    } finally {
      printing.value = false
    }
  }

  watch([pageSize, orientation, marginMm, frontmatter], schedule)
  watch(
    () => tabs.activeId,
    () => {
      // A note card's own target does not change when the user switches tabs.
      if (!isOpen() || targetPath.value !== null) return
      markFlush()
      schedule()
    },
  )
  watch(
    () => tabs.activeTab?.loading,
    (loading) => {
      // The dialog opened while the note was still reading; the event that
      // makes it exportable is the read finishing, not a control change.
      if (!isOpen() || targetPath.value !== null || loading !== false) return
      markFlush()
      schedule()
    },
  )

  function dispose(): void {
    cancelPending()
    generation += 1
    replaceUrl(null)
  }

  return {
    targetPath,
    pageSize,
    orientation,
    marginMm,
    frontmatter,
    pageSizeChoices,
    orientationChoices,
    hasNote,
    pdfName,
    pdfUrl,
    bytes,
    busy,
    printing,
    error,
    start,
    schedule,
    reset,
    markFlush,
    setMargin,
    save,
    print,
    dispose,
  }
}
