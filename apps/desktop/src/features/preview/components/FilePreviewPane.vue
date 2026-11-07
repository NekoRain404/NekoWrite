<script setup lang="ts">
/**
 * The file preview overlay: one non-document file, in front of the editor.
 *
 * This is an overlay rather than a tab on purpose. A media file has no editor
 * state, no dirty flag and no save transaction, and modelling one as an
 * `OpenTab` would put a row in the tab bar that every save, autosave,
 * session-restore and close path has to learn to skip. The note behind the
 * overlay keeps its editor instance, undo history and scroll position; closing
 * the preview returns to exactly what was on screen before.
 *
 * Text and HTML files also get an edit mode. The file on disk is still the
 * source of truth: `content` is what the editor holds, `savedContent` is what
 * the last successful read or write put there, and a save passes
 * `savedContent` as the expected bytes so a file changed under the reader is
 * refused rather than silently overwritten.
 */
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { FileText, X } from 'lucide-vue-next'
import { useFilePreviewStore } from '../../../stores/file-preview'
import type { FilePreviewRequest } from '../../../stores/file-preview'
import { useTabsStore } from '../../../stores/tabs'
import { useSettingsStore } from '../../../stores/settings'
import { fsService } from '../../../platform/gateways/fs'
import { notifyError } from '../../../services/errors'
import { useFocusTrap } from '../../../composables/use-focus-trap'
import { useModalEscape } from '../../../composables/use-modal-escape'
import { isEditablePreview } from '../../../services/file-preview'
import { t } from '../../../i18n'
import ImagePreview from './ImagePreview.vue'
import MediaPreview from './MediaPreview.vue'
import TextPreview from './TextPreview.vue'
import HtmlPreview from './HtmlPreview.vue'
import UnsupportedPreview from './UnsupportedPreview.vue'
import PdfPreview from './PdfPreview.vue'

// CodeMirror and four language packages are the largest thing the editor
// needs, and they are only reachable by pressing Edit. Loading the component
// lazily keeps them out of the preview chunk, which is itself lazy from the
// shell.
const CodeFileEditor = defineAsyncComponent(() => import('./CodeFileEditor.vue'))

/**
 * A text file larger than this is not previewed. The cap is about the window's
 * memory, not about the vault: a 2 MB string plus CodeMirror's rope is already
 * a noticeable allocation, and a log file can be gigabytes. The user is told
 * the limit rather than shown an empty pane.
 */
const MAX_TEXT_PREVIEW_BYTES = 2 * 1024 * 1024

const preview = useFilePreviewStore()
const tabs = useTabsStore()
const settings = useSettingsStore()

const root = ref<HTMLElement | null>(null)
const editor = ref<{ flush: () => string } | null>(null)
const active = ref(true)
useFocusTrap(root, active, { initialFocus: false })
useModalEscape('file-preview', () => {
  // Escape means "answer this question", not "ask it again".
  if (confirmDiscard.value) {
    keepEditing()
    return
  }
  requestClose()
})
nextTick(() => root.value?.focus())

const request = computed<FilePreviewRequest | null>(() => preview.request)
const mode = ref<'preview' | 'edit'>('preview')
const loading = ref(false)
const error = ref<string | null>(null)
const mediaUrl = ref<string | null>(null)
const content = ref('')
const savedContent = ref('')
const saving = ref(false)
const savedNotice = ref(false)
const confirmDiscard = ref(false)
/** The unsaved-changes question is its own modal: while it is up, Tab belongs
 *  to it, not to the controls it covers. Declared after `confirmDiscard` so the
 *  trap's immediate watch can read it. */
const confirmEl = ref<HTMLElement | null>(null)
const confirmActive = computed(() => confirmDiscard.value)
useFocusTrap(confirmEl, confirmActive)

const editable = computed(() => (request.value ? isEditablePreview(request.value.kind) : false))
const dirty = computed(() => editable.value && content.value !== savedContent.value)

let loadSeq = 0
let savedTimer: ReturnType<typeof setTimeout> | null = null

function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

function clearSavedNotice(): void {
  if (savedTimer !== null) {
    clearTimeout(savedTimer)
    savedTimer = null
  }
  savedNotice.value = false
}

function markSaved(): void {
  clearSavedNotice()
  savedNotice.value = true
  savedTimer = setTimeout(() => {
    savedTimer = null
    savedNotice.value = false
  }, 2000)
}

/**
 * Load the request's bytes. A sequence number is the cancellation: a click on
 * another file, or a close, bumps it, and the answer that lands afterwards
 * must not overwrite the state belonging to the file now on screen.
 */
async function load(req: FilePreviewRequest): Promise<void> {
  const seq = ++loadSeq
  loading.value = true
  error.value = null
  mediaUrl.value = null
  content.value = ''
  savedContent.value = ''
  mode.value = 'preview'
  confirmDiscard.value = false
  clearSavedNotice()

  const vault = tabs.vault
  if (!vault) {
    loading.value = false
    error.value = t('preview.loadFailed', { reason: 'no vault is open' })
    return
  }
  try {
    if (req.kind === 'image' || req.kind === 'pdf' || req.kind === 'video' || req.kind === 'audio') {
      const url = await fsService.resolveMediaPath(vault, req.path)
      if (seq === loadSeq) mediaUrl.value = url
    } else if (req.kind === 'text' || req.kind === 'html') {
      const stat = await fsService.stat(vault, req.path)
      if (stat.size > MAX_TEXT_PREVIEW_BYTES) {
        if (seq === loadSeq) {
          error.value = t('preview.textTooLarge', {
            limit: `${Math.round(MAX_TEXT_PREVIEW_BYTES / (1024 * 1024))} MB`,
          })
        }
        return
      }
      const text = await fsService.read(vault, req.path)
      if (seq === loadSeq) {
        content.value = text
        savedContent.value = text
      }
    }
  } catch (cause) {
    if (seq === loadSeq) error.value = t('preview.loadFailed', { reason: reasonOf(cause) })
  } finally {
    if (seq === loadSeq) loading.value = false
  }
}

watch(
  () => preview.request,
  (req) => {
    if (req) void load(req)
    else loadSeq += 1
  },
  { immediate: true },
)

function closeNow(): void {
  confirmDiscard.value = false
  preview.close()
}

function requestClose(): void {
  if (dirty.value) {
    confirmDiscard.value = true
    return
  }
  closeNow()
}

function discardAndClose(): void {
  content.value = savedContent.value
  confirmDiscard.value = false
  // A click on another file was parked by the leave guard; open it now. With
  // nothing waiting, Discard means close.
  if (!preview.consumePending()) preview.close()
}

function keepEditing(): void {
  confirmDiscard.value = false
  preview.clearPending()
}

async function save(): Promise<void> {
  const req = request.value
  const vault = tabs.vault
  if (!req || !vault || !editable.value || saving.value) return
  // Flush CodeMirror's debounce before reading `content`: the prop is updated
  // by the host's onChange, which can be up to 50 ms behind the keystroke.
  editor.value?.flush()
  if (!dirty.value) return
  saving.value = true
  error.value = null
  try {
    const warning = await fsService.write(
      vault,
      req.path,
      content.value,
      settings.maxHistory,
      savedContent.value,
    )
    if (warning) notifyError(warning)
    savedContent.value = content.value
    markSaved()
  } catch (cause) {
    error.value = t('preview.saveFailed', { reason: reasonOf(cause) })
  } finally {
    saving.value = false
  }
}

/**
 * Ctrl/Cmd+S belongs to the preview while it is open. The editor pane's own
 * handler is a bubble-phase listener on `window`, so this capture listener
 * stops it before it saves the note hidden behind the overlay. The overlay's
 * own key is not a browser default, hence the explicit preventDefault.
 */
function onKeydown(e: KeyboardEvent): void {
  if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== 's') return
  e.preventDefault()
  e.stopImmediatePropagation()
  void save()
}

onMounted(() => {
  window.addEventListener('keydown', onKeydown, true)
  // The store asks this before a click replaces the file on screen. A dirty
  // overlay answers by opening its own confirmation; the click is parked in
  // `pendingPath` until the reader chooses.
  preview.setLeaveGuard(() => {
    if (!dirty.value) return true
    confirmDiscard.value = true
    return false
  })
})
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown, true)
  preview.setLeaveGuard(null)
  clearSavedNotice()
  loadSeq += 1
})
</script>

<template>
  <div
    v-if="request"
    ref="root"
    class="file-preview"
    tabindex="-1"
    role="region"
    :aria-label="t('preview.title')"
  >
    <header class="fp-head">
      <div class="fp-title">
        <FileText
          :size="15"
          :stroke-width="1.8"
        />
        <span
          class="fp-name"
          :title="request.path"
        >{{ request.name }}</span>
        <span
          v-if="dirty"
          class="fp-dirty"
          :title="t('preview.unsavedTitle')"
        >●</span>
      </div>
      <div class="fp-actions">
        <div
          v-if="editable"
          class="fp-modes"
          role="group"
        >
          <button
            type="button"
            class="fp-mode"
            :class="{ active: mode === 'preview' }"
            @click="mode = 'preview'"
          >
            {{ t('preview.preview') }}
          </button>
          <button
            type="button"
            class="fp-mode"
            :class="{ active: mode === 'edit' }"
            @click="mode = 'edit'"
          >
            {{ t('preview.edit') }}
          </button>
        </div>
        <button
          v-if="editable && mode === 'edit'"
          type="button"
          class="btn btn-secondary btn-sm fp-save"
          :disabled="saving || !dirty"
          @click="save"
        >
          {{ saving ? t('preview.saving') : t('preview.save') }}
        </button>
        <span
          v-if="savedNotice"
          class="fp-saved"
          role="status"
        >{{ t('preview.saved') }}</span>
        <button
          type="button"
          class="fp-close"
          :title="t('preview.close')"
          :aria-label="t('preview.close')"
          @click="requestClose"
        >
          <X
            :size="16"
            :stroke-width="1.8"
          />
        </button>
      </div>
    </header>

    <div class="fp-body">
      <div
        v-if="loading"
        class="fp-state"
        role="status"
      >
        {{ t('preview.loading') }}
      </div>
      <div
        v-else-if="error"
        class="fp-state fp-error"
        role="alert"
      >
        {{ error }}
      </div>
      <template v-else>
        <CodeFileEditor
          v-if="editable && mode === 'edit'"
          ref="editor"
          v-model:doc="content"
          :path="request.path"
        />
        <ImagePreview
          v-else-if="request.kind === 'image' && mediaUrl"
          :src="mediaUrl"
          :name="request.name"
        />
        <PdfPreview
          v-else-if="request.kind === 'pdf' && mediaUrl"
          :src="mediaUrl"
          :name="request.name"
        />
        <MediaPreview
          v-else-if="(request.kind === 'video' || request.kind === 'audio') && mediaUrl"
          :src="mediaUrl"
          :kind="request.kind"
          :name="request.name"
        />
        <HtmlPreview
          v-else-if="request.kind === 'html'"
          :html="content"
        />
        <TextPreview
          v-else-if="request.kind === 'text'"
          :text="content"
        />
        <UnsupportedPreview
          v-else
          :name="request.name"
          :path="request.path"
        />
      </template>
    </div>

    <div
      v-if="confirmDiscard"
      class="fp-confirm-layer"
    >
      <div
        ref="confirmEl"
        class="fp-confirm"
        role="alertdialog"
        aria-modal="true"
        tabindex="-1"
      >
        <p class="fp-confirm-title">
          {{ t('preview.unsavedTitle') }}
        </p>
        <p class="fp-confirm-body">
          {{ t('preview.unsavedBody') }}
        </p>
        <div class="fp-confirm-actions">
          <button
            type="button"
            class="btn btn-secondary btn-sm"
            @click="keepEditing"
          >
            {{ t('preview.unsavedKeep') }}
          </button>
          <button
            type="button"
            class="btn btn-danger btn-sm"
            @click="discardAndClose"
          >
            {{ t('preview.discard') }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.file-preview {
  position: absolute;
  inset: 0;
  z-index: 20;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: var(--app-canvas);
  outline: none;
}
.fp-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex: none;
  height: 38px;
  padding: 0 10px 0 14px;
  border-bottom: 1px solid var(--app-border);
  background: var(--app-panel);
}
.fp-title {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  color: var(--app-text);
  font-size: 12px;
  font-weight: 600;
}
.fp-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.fp-dirty {
  flex: none;
  color: var(--app-accent);
  font-size: 10px;
}
.fp-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
}
.fp-modes {
  display: inline-flex;
  padding: 2px;
  border: 1px solid var(--app-border);
  border-radius: var(--app-radius-sm);
  background: color-mix(in srgb, var(--app-canvas) 55%, transparent);
}
.fp-mode {
  border: none;
  border-radius: calc(var(--app-radius-sm) - 1px);
  background: transparent;
  color: var(--app-muted);
  font-size: 11px;
  padding: 3px 9px;
  cursor: pointer;
}
.fp-mode.active {
  background: var(--app-elevated);
  color: var(--app-text);
  box-shadow: var(--app-shadow-card);
}
.fp-save {
  height: 24px;
}
.fp-saved {
  color: var(--app-muted);
  font-size: 11px;
}
.fp-close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border: none;
  border-radius: var(--app-radius-sm);
  background: transparent;
  color: var(--app-muted);
  cursor: pointer;
}
.fp-close:hover {
  background: color-mix(in srgb, var(--app-text) 8%, transparent);
  color: var(--app-text);
}
.fp-body {
  position: relative;
  flex: 1;
  display: flex;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}
.fp-state {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  height: 100%;
  padding: 24px;
  color: var(--app-muted);
  font-size: 12px;
  text-align: center;
}
.fp-error {
  color: var(--app-danger);
}
.fp-confirm-layer {
  position: absolute;
  inset: 0;
  z-index: 2;
  display: flex;
  align-items: center;
  justify-content: center;
  background: color-mix(in srgb, var(--app-canvas) 66%, transparent);
  backdrop-filter: blur(2px);
}
.fp-confirm {
  width: min(380px, calc(100% - 48px));
  padding: 18px;
  border: 1px solid var(--app-border);
  border-radius: var(--app-radius);
  background: var(--app-elevated);
  box-shadow: var(--app-shadow-card);
}
.fp-confirm-title {
  margin: 0 0 8px;
  color: var(--app-text);
  font-size: 13px;
  font-weight: 650;
}
.fp-confirm-body {
  margin: 0 0 16px;
  color: var(--app-muted);
  font-size: 12px;
  line-height: 1.6;
}
.fp-confirm-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
