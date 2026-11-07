<script setup lang="ts">
/**
 * The export preview: the note as a real PDF, page by page, with the paper
 * controls beside it.
 *
 * This is deliberately NOT part of the settings section. The preview is a
 * document surface with its own toolbar and its own Save/Print actions, and
 * embedding it in a settings column made both smaller than they need to be —
 * the old block could show four pages at 260px and could not print at all.
 * The section now only opens this dialog, and so does a note card's own
 * "Export PDF"; the shared `export-preview` store is the door both use.
 *
 * The bytes come from the same renderer the other exporters use
 * (`renderDocumentAsync` with `imageSrcTarget: 'data'`, so pictures are
 * self-contained), and pdfmake turns that HTML into a PDF without a system
 * print dialog. The browser's own PDF viewer (the existing `PdfPreview`, backed
 * by pdfjs) displays what was produced, not a second rendering of the note.
 *
 * The document pipeline — the target-note read, the sequence-numbered render,
 * Save and Print — lives in `use-pdf-preview-document`; what is left here is
 * the surface: focus, the modal stack and the toolbar.
 */
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import SelectMenu from '../../../components/SelectMenu.vue'
import { t } from '../../../i18n'
import { useFocusTrap } from '../../../composables/use-focus-trap'
import { modalStack } from '../../../services/modal-stack'
import {
  EXPORT_MARGIN_MM_MAX,
  EXPORT_MARGIN_MM_MIN,
  type ExportOrientation,
  type ExportPageSize,
} from '../../../services/export-page'
import { useTabsStore } from '../../../stores/tabs'
import PdfPreview from '../../preview/components/PdfPreview.vue'
import { usePdfPreviewDocument } from '../composables/use-pdf-preview-document'

const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{ (e: 'close'): void }>()

const tabs = useTabsStore()

const {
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
  reset,
  setMargin,
  save,
  print,
  dispose,
} = usePdfPreviewDocument(() => props.open)

const dialogEl = ref<HTMLElement | null>(null)
const active = computed(() => props.open)
useFocusTrap(dialogEl, active)

let modalToken: symbol | null = null

function close(): void {
  emit('close')
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape') return
  if (!modalStack.isTopModal(modalToken)) return
  event.preventDefault()
  close()
}

watch(
  () => props.open,
  (open) => {
    if (open) {
      modalToken = modalStack.claimModal('export-pdf-preview')
      void nextTick(() => dialogEl.value?.focus())
      start()
    } else {
      reset()
      modalStack.releaseModal(modalToken)
      modalToken = null
    }
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  dispose()
  modalStack.releaseModal(modalToken)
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
