<script setup lang="ts">
/**
 * Rebind the app-level commands without rebuilding the editor.
 *
 * Recording is a focused gesture: press Record on one row, press the chord, and
 * either it is saved or the row says why it was refused. The listener lives on
 * the page rather than the row so a shortcut that uses a modifier still reaches
 * a stable handler; Escape cancels without writing.
 */
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { Keyboard } from 'lucide-vue-next'
import { t } from '../../../i18n'
import { modalStack } from '../../../services/modal-stack'
import { KEYBINDING_COMMANDS, eventToChord, type CommandId } from '../../../services/keybindings'
import { useKeybindingsStore } from '../../../stores/keybindings'

const bindings = useKeybindingsStore()
const recording = ref<CommandId | null>(null)
/** While a chord is being recorded this section owns the keyboard. Without
 *  the claim, the settings panel's own Escape listener (same window, same
 *  capture phase) also fires — `stopPropagation` cannot unqueue it — and Esc
 *  cancels the recording and closes the dialog in one press. */
let recordingToken: symbol | null = null

function releaseRecording(): void {
  modalStack.releaseModal(recordingToken)
  recordingToken = null
}
const error = ref<string | null>(null)
const saved = ref<string | null>(null)

const commands = KEYBINDING_COMMANDS

/** Literal `t()` calls, not a built key: the i18n guard walks the source for
 *  literal message keys, and a table built from an id would hide a rename. */
const LABELS: Record<CommandId, string> = {
  'palette.open': t('settings.shortcuts.command.paletteOpen'),
  'palette.files': t('settings.shortcuts.command.paletteFiles'),
  'palette.commands': t('settings.shortcuts.command.paletteCommands'),
  'editor.save': t('settings.shortcuts.command.editorSave'),
  'editor.find': t('settings.shortcuts.command.editorFind'),
}

function label(id: CommandId): string {
  return LABELS[id]
}

const defaultOf = (id: CommandId): string =>
  commands.find((command) => command.id === id)?.defaultChord ?? ''

function start(id: CommandId): void {
  releaseRecording()
  recordingToken = modalStack.claimModal('shortcut-recording')
  recording.value = id
  error.value = null
  saved.value = null
}

function cancel(): void {
  releaseRecording()
  recording.value = null
  error.value = null
}

function onKeydown(event: KeyboardEvent): void {
  if (recording.value === null) return
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopPropagation()
    cancel()
    return
  }
  const chord = eventToChord(event)
  if (!chord) return
  event.preventDefault()
  event.stopPropagation()
  const id = recording.value
  const result = bindings.assign(id, chord)
  if (result.ok) {
    saved.value = t('settings.shortcuts.saved')
    recording.value = null
    releaseRecording()
    return
  }
  error.value = result.reason === 'conflict' && result.conflictWith
    ? t('settings.shortcuts.conflict', { command: label(result.conflictWith) })
    : t('settings.shortcuts.invalid')
}

onMounted(() => window.addEventListener('keydown', onKeydown, true))
onBeforeUnmount(() => {
  releaseRecording()
  window.removeEventListener('keydown', onKeydown, true)
})

const status = computed(() => error.value ?? saved.value)
</script>

<template>
  <section
    class="settings-section shortcuts-settings"
    :aria-label="t('settings.shortcuts.aria')"
  >
    <div class="shortcuts-head">
      <div>
        <span class="settings-label">{{ t('settings.shortcuts.title') }}</span>
        <p class="settings-note">
          {{ t('settings.shortcuts.hint') }}
        </p>
      </div>
      <Keyboard
        :size="18"
        :stroke-width="1.6"
        class="shortcuts-head-icon"
      />
    </div>

    <table class="shortcuts-table">
      <thead>
        <tr>
          <th>{{ t('settings.shortcuts.commandColumn') }}</th>
          <th>{{ t('settings.shortcuts.current') }}</th>
          <th>{{ t('settings.shortcuts.default') }}</th>
          <th />
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="command in commands"
          :key="command.id"
          :data-command="command.id"
        >
          <td>{{ label(command.id) }}</td>
          <td>
            <kbd>{{ bindings.chordOf(command.id) }}</kbd>
          </td>
          <td class="muted">
            <kbd>{{ defaultOf(command.id) }}</kbd>
          </td>
          <td class="actions">
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              :class="{ recording: recording === command.id }"
              :data-test="`shortcut-record-${command.id}`"
              @click="start(command.id)"
            >
              {{ recording === command.id ? t('settings.shortcuts.recording') : t('settings.shortcuts.record') }}
            </button>
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              :disabled="bindings.chordOf(command.id) === defaultOf(command.id)"
              :data-test="`shortcut-reset-${command.id}`"
              @click="bindings.reset(command.id)"
            >
              {{ t('settings.shortcuts.reset') }}
            </button>
          </td>
        </tr>
      </tbody>
    </table>

    <div class="shortcuts-footer">
      <span
        v-if="status"
        class="settings-note"
        role="status"
        data-test="shortcut-status"
      >{{ status }}</span>
      <button
        type="button"
        class="btn btn-secondary btn-sm"
        data-test="shortcuts-reset-all"
        @click="bindings.resetAll()"
      >
        {{ t('settings.shortcuts.resetAll') }}
      </button>
    </div>
  </section>
</template>

<style scoped>
.shortcuts-settings { display: flex; flex-direction: column; gap: 14px; }
.shortcuts-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
.shortcuts-head-icon { flex: none; color: var(--app-accent); }
.shortcuts-table { width: 100%; border-collapse: collapse; font-size: 11px; }
.shortcuts-table th { padding: 4px 6px; color: var(--app-muted); font-weight: 500; text-align: left; border-bottom: 1px solid var(--app-border); }
.shortcuts-table td { padding: 6px; color: var(--app-text); border-bottom: 1px solid color-mix(in srgb, var(--app-border) 65%, transparent); }
.shortcuts-table .muted { color: var(--app-muted); }
.shortcuts-table .actions { display: flex; gap: 6px; justify-content: flex-end; }
.shortcuts-table .recording { border-color: var(--app-accent); color: var(--app-accent); }
kbd {
  display: inline-block;
  padding: 1px 5px;
  border: 1px solid var(--app-border);
  border-radius: var(--app-radius-sm);
  background: color-mix(in srgb, var(--app-panel) 55%, transparent);
  color: var(--app-text);
  font-family: var(--app-mono-font);
  font-size: 10px;
  white-space: nowrap;
}
.shortcuts-footer { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
</style>
