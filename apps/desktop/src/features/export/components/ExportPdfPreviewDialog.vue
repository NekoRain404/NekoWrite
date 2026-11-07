<script setup lang="ts">
/**
 * The export preview: the note as a real PDF, page by page, with the paper
 * controls beside it.
 *
 * This is deliberately NOT part of the settings section. The preview is a
 * document surface with its own toolbar and its own Save/Print actions, and
 * embedding it in a settings column made both smaller than they need to be —
 * the old block could show four pages at 260px and could not print at all.
 * The section now only opens this dialog.
 *
 * The bytes come from the same renderer the other exporters use
 * (`renderDocumentAsync` with `imageSrcTarget: 'data'`, so pictures are
 * self-contained), and pdfmake turns that HTML into a PDF without a system
 * print dialog. The browser's own PDF viewer (the existing `PdfPreview`, backed
 * by pdfjs) displays what was produced, not a second rendering of the note.
 *
 * Every asynchronous step is generation-numbered. Moving a margin twice can
 * finish the first layout after the second, and the old bytes must not replace
 * the new ones — the same rule the PDF viewer follows for its own renders.
 */
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { t } from '../../../i18n'
import SelectMenu, { type SelectOption } from '../../../components/SelectMenu.vue'
import { useFocusTrap } from '../../../composables/use-focus-trap'
import { modalStack } from '../../../services/modal-stack'
import { fsService } from '../../../platform/gateways/fs'
import { flushEdits } from '../../../services/editor-ownership'
import { samePath } from '../../../services/paths'
import {
  noteActionTarget,
  readTargetContent,
  type NoteActionDeps,
} from '../../../services/note-actions'
import { describeExportError, notifyError } from '../../../services/errors'
import { announce } from '../../../services/announcer'
import { exportBaseName, exportFileName, forceExportExtension } from '../../../services/export-name'
import {
  prepareSource,
  renderDocumentAsync,
  toRenderOptions,
} from '../../../services/export-render'
import {
  EXPORT_MARGIN_MM_MAX,
  EXPORT_MARGIN_MM_MIN,
  EXPORT_PAGE_SIZES,
  clampMarginMm,
  type ExportOrientation,
  type ExportPageSize,
} from '../../../services/export-page'
import {
  PdfExportError,
  createPdfBytes,
  printPdfBytes,
  savePdfToVault,
} from '../../../services/pdf-export'
import { toExportRefs } from '../../../services/export-refs'
import { useExportPreviewStore } from '../../../stores/export-preview'
import { useRefsStore } from '../../../stores/refs'
import { useSettingsStore } from '../../../stores/settings'
import { useTabsStore } from '../../../stores/tabs'
import { isPathWithinVault } from '../../attachments'
import PdfPreview from '../../preview/components/PdfPreview.vue'

const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{ (e: 'close'): void }>()

/** Moving a control should settle before the layout runs; this is the same
 *  250ms the app uses for other typed-before-rendered surfaces. */
const DEBOUNCE_MS = 250

const tabs = useTabsStore()
const refs = useRefsStore()
const settings = useSettingsStore()
const preview = useExportPreviewStore()

/** The note the dialog was opened for, or `null` when it is the active tab.
 *  Settings → Export opens the open note; a note card opens the note it was
 *  right-clicked on, which is usually not the active one. */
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

const dialogEl = ref<HTMLElement | null>(null)
const active = computed(() => props.open)
useFocusTrap(dialogEl, active)

/** The blob URL the viewer is showing, and its bytes — the same array Save and
 *  Print send, so what was previewed is what leaves the app. */
const pdfUrl = ref<string | null>(null)
const bytes = ref<Uint8Array | null>(null)
const busy = ref(false)
const printing = ref(false)
const error = ref<string | null>(null)

let generation = 0
let timer: ReturnType<typeof setTimeout> | null = null
let modalToken: symbol | null = null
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
    // A dialog opened right after typing holds the tab's debounced text; flush
    // once per opening. Later control changes reuse the now-live content.
    // A target note that is not the active tab is read through
    // `readTargetContent`, which flushes only when its own tab is the mounted
    // one and reads the file otherwise.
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
        'data',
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
    // Copy into a plain ArrayBuffer: the viewer and the IPC path must not share
    // a buffer whose ownership pdfmake may still be holding.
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
  if (!props.open) return
  cancelPending()
  timer = setTimeout(() => {
    timer = null
    void generate()
  }, DEBOUNCE_MS)
}

function close(): void {
  emit('close')
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape') return
  if (!modalStack.isTopModal(modalToken)) return
  event.preventDefault()
  close()
}

function setMargin(event: Event): void {
  marginMm.value = Number((event.target as HTMLInputElement).value)
}

async function save(): Promise<void> {
  const data = bytes.value
  if (!data) return
  const path = targetPath.value ?? tabs.activeTab?.path ?? null
  const vault = tabs.vault
  const chosen = await fsService.saveFileDialog(exportFileName(path, 'pdf'), vault ?? undefined)
  if (!chosen) return
  if (!vault || !isPathWithinVault(chosen, vault)) {
    notifyError(t('error.exportOutsideVault'))
    return
  }
  try {
    const written = await savePdfToVault(vault, forceExportExtension(chosen, 'pdf'), data)
    announce(t('settings.export.pdfSaved', { path: written }))
  } catch (cause) {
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

watch(
  () => props.open,
  (open) => {
    if (open) {
      modalToken = modalStack.claimModal('export-pdf-preview')
      needsFlush = true
      void nextTick(() => dialogEl.value?.focus())
      void generate()
    } else {
      cancelPending()
      generation += 1
      modalStack.releaseModal(modalToken)
      modalToken = null
      bytes.value = null
      error.value = null
      busy.value = false
      replaceUrl(null)
    }
  },
  { immediate: true },
)

watch([pageSize, orientation, marginMm, frontmatter], schedule)
watch(
  () => tabs.activeId,
  () => {
    // A note card's own target does not change when the user switches tabs.
    if (!props.open || targetPath.value !== null) return
    needsFlush = true
    schedule()
  },
)

onBeforeUnmount(() => {
  cancelPending()
  generation += 1
  modalStack.releaseModal(modalToken)
  replaceUrl(null)
})
</script>

<template>
  <!-- Deliberately NOT teleported to `body`: the appearance variables live on
       the shell, and a dialog outside it would open in the wrong theme. The
       overlay is `position: fixed`, so nesting it in the settings section does
       not change where it draws. -->
  <Transition
    name="dialog"
    type="transition"
  >
    <div
      v-if="open"
      class="dialog-overlay export-pdf-overlay"
      @keydown="onKeydown"
    >
      <div
        ref="dialogEl"
        class="dialog export-pdf-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="export-pdf-title"
        data-test="export-pdf-dialog"
        :data-note="targetPath ?? tabs.activeTab?.path ?? ''"
        tabindex="-1"
      >
        <header class="export-pdf-head">
          <h2
            id="export-pdf-title"
            class="export-pdf-title"
          >
            {{ t('settings.export.pdfDialogTitle') }}
          </h2>
          <button
            class="btn btn-ghost btn-sm"
            type="button"
            data-test="pdf-close"
            @click="close"
          >
            {{ t('common.close') }}
          </button>
        </header>

        <div class="export-pdf-controls">
          <label
            class="export-pdf-field"
            for="export-pdf-page-size"
          >
            <span>{{ t('settings.export.pageSize') }}</span>
            <SelectMenu
              id="export-pdf-page-size"
              class="input"
              :model-value="pageSize"
              :options="pageSizeChoices"
              @update:model-value="pageSize = $event as ExportPageSize"
            />
          </label>
          <label
            class="export-pdf-field"
            for="export-pdf-orientation"
          >
            <span>{{ t('settings.export.orientation') }}</span>
            <SelectMenu
              id="export-pdf-orientation"
              class="input"
              :model-value="orientation"
              :options="orientationChoices"
              @update:model-value="orientation = $event as ExportOrientation"
            />
          </label>
          <label
            class="export-pdf-field"
            for="export-pdf-margin"
          >
            <span>{{ t('settings.export.margin') }}</span>
            <input
              id="export-pdf-margin"
              class="input"
              type="number"
              inputmode="numeric"
              :min="EXPORT_MARGIN_MM_MIN"
              :max="EXPORT_MARGIN_MM_MAX"
              step="1"
              :value="marginMm"
              @change="setMargin"
            >
          </label>
          <label class="export-pdf-toggle">
            <input
              :checked="frontmatter"
              type="checkbox"
              class="checkbox"
              @change="frontmatter = ($event.target as HTMLInputElement).checked"
            >
            <span>{{ t('settings.export.frontmatter') }}</span>
          </label>
        </div>

        <div class="export-pdf-body">
          <p
            v-if="error"
            class="export-pdf-note is-error"
            data-test="export-pdf-error"
            role="alert"
          >
            {{ error }}
          </p>
          <p
            v-else-if="!hasNote"
            class="export-pdf-note"
          >
            {{ t('settings.export.none') }}
          </p>
          <p
            v-else-if="busy && !pdfUrl"
            class="export-pdf-note"
            role="status"
          >
            {{ t('settings.export.pdfGenerating') }}
          </p>
          <PdfPreview
            v-if="pdfUrl"
            :src="pdfUrl"
            :name="pdfName"
          />
          <div
            v-if="busy && pdfUrl"
            class="export-pdf-busy"
            role="status"
          >
            {{ t('settings.export.pdfGenerating') }}
          </div>
        </div>

        <footer class="export-pdf-foot">
          <span class="export-pdf-note">{{ t('settings.export.pdfPrintNote') }}</span>
          <div class="export-pdf-actions">
            <button
              class="btn btn-secondary btn-sm"
              type="button"
              data-test="pdf-print"
              :disabled="!bytes || busy || printing"
              @click="print"
            >
              {{ printing ? t('settings.export.pdfPrinting') : t('settings.export.pdfPrint') }}
            </button>
            <button
              class="btn btn-primary btn-sm"
              type="button"
              data-test="pdf-save"
              :disabled="!bytes || busy || printing"
              @click="save"
            >
              {{ t('settings.export.pdfSave') }}
            </button>
          </div>
        </footer>
      </div>
    </div>
  </Transition>
</template>

<style scoped>
.export-pdf-overlay {
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  box-sizing: border-box;
}
.export-pdf-dialog {
  display: flex;
  flex-direction: column;
  width: min(1040px, 94vw);
  height: min(820px, 90vh);
  min-height: 0;
  overflow: hidden;
}
.export-pdf-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex: none;
  padding: 12px 16px 8px;
}
.export-pdf-title {
  margin: 0;
  font-size: 14px;
  font-weight: 600;
  color: var(--app-text);
}
.export-pdf-controls {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: 10px 14px;
  flex: none;
  padding: 0 16px 10px;
  border-bottom: 1px solid var(--app-border);
}
.export-pdf-field {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 118px;
  font-size: 11px;
  color: var(--app-muted);
}
.export-pdf-toggle {
  display: flex;
  align-items: center;
  gap: 6px;
  padding-bottom: 5px;
  font-size: 12px;
  color: var(--app-text);
  cursor: pointer;
}
.export-pdf-toggle .checkbox {
  width: 15px;
  height: 15px;
  accent-color: var(--app-accent);
  cursor: pointer;
}
.export-pdf-body {
  position: relative;
  display: flex;
  flex: 1 1 auto;
  flex-direction: column;
  min-height: 0;
  background: var(--app-canvas);
}
.export-pdf-note {
  margin: 0;
  padding: 10px 16px;
  font-size: 11px;
  line-height: 1.5;
  color: var(--app-muted);
}
.export-pdf-note.is-error {
  color: var(--app-danger);
}
.export-pdf-busy {
  position: absolute;
  top: 10px;
  right: 16px;
  padding: 4px 10px;
  border: 1px solid var(--app-border);
  border-radius: var(--app-radius-sm);
  background: color-mix(in srgb, var(--app-elevated) 90%, transparent);
  color: var(--app-muted);
  font-size: 11px;
  pointer-events: none;
}
.export-pdf-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex: none;
  padding: 10px 16px;
  border-top: 1px solid var(--app-border);
}
.export-pdf-foot .export-pdf-note {
  padding: 0;
}
.export-pdf-actions {
  display: flex;
  gap: 8px;
  flex: none;
}
</style>
