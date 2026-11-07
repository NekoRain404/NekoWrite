/**
 * User overrides for the app-level keyboard commands.
 *
 * The defaults live in `services/keybindings.ts`; this store holds only the
 * differences the user recorded, so a future default can improve without
 * overwriting a preference the user never expressed (and a user who wants the
 * default back can delete one override rather than retype it).
 *
 * It stays a store rather than a service because the settings page and every
 * listener must see a rebind immediately; the persistence is synchronous and
 * versionless (one small object), so a failed write is swallowed in the same
 * way the other settings slices swallow one: the in-memory binding still
 * applies for this session.
 */
import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { persistence } from '../services/persistence'
import {
  KEYBINDING_COMMANDS,
  isUsableGlobalChord,
  normalizeChord,
  type CommandId,
} from '../services/keybindings'

const KEY = 'nekowite.keybindings'

type Overrides = Partial<Record<CommandId, string>>
type AssignResult =
  | { ok: true }
  | { ok: false; reason: 'invalid' | 'conflict'; conflictWith: CommandId | null }

function read(): Overrides {
  try {
    const raw = persistence.get(KEY)
    if (!raw) return {}
    const parsed: unknown = JSON.parse(raw)
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {}
    const out: Overrides = {}
    for (const [id, chord] of Object.entries(parsed as Record<string, unknown>)) {
      if (typeof chord !== 'string') continue
      if (!KEYBINDING_COMMANDS.some((command) => command.id === id)) continue
      const normal = normalizeChord(chord)
      if (normal) out[id as CommandId] = normal
    }
    return out
  } catch {
    return {}
  }
}

export const useKeybindingsStore = defineStore('keybindings', () => {
  const overrides = ref<Overrides>(read())

  const chords = computed<Record<CommandId, string>>(() => {
    const out = {} as Record<CommandId, string>
    for (const command of KEYBINDING_COMMANDS) {
      out[command.id] = overrides.value[command.id] ?? command.defaultChord
    }
    return out
  })

  function chordOf(id: CommandId): string {
    return chords.value[id]
  }

  function conflictWith(id: CommandId, chord: string): CommandId | null {
    const normal = normalizeChord(chord)
    for (const command of KEYBINDING_COMMANDS) {
      if (command.id !== id && chords.value[command.id] === normal) return command.id
    }
    return null
  }

  /**
   * Record one binding. The result is the page's to show: an unusable chord
   * (a bare letter, for instance) and a collision are different refusals, and
   * the page must not call the write a success in either case.
   */
  function assign(id: CommandId, chord: string): AssignResult {
    const normal = normalizeChord(chord)
    if (!isUsableGlobalChord(normal)) {
      return { ok: false, reason: 'invalid', conflictWith: null }
    }
    const conflict = conflictWith(id, normal)
    if (conflict) return { ok: false, reason: 'conflict', conflictWith: conflict }
    overrides.value = { ...overrides.value, [id]: normal }
    persist()
    return { ok: true }
  }

  function reset(id: CommandId): void {
    const next = { ...overrides.value }
    delete next[id]
    // The restored DEFAULT can collide with another command's override: with
    // `palette.files` moved and `palette.open` taking `Ctrl+P`, resetting
    // `palette.files` would give two commands the same chord, and the palette
    // resolves the first — the reset command becomes unreachable. Drop the
    // override that is in the way (the command being reset keeps its default),
    // and repeat in case that default collides with a third.
    let changed = true
    while (changed) {
      changed = false
      const seen = new Map<string, CommandId>()
      for (const command of KEYBINDING_COMMANDS) {
        const chord = next[command.id] ?? command.defaultChord
        const owner = seen.get(chord)
        if (owner !== undefined) {
          const drop = command.id !== id && next[command.id] !== undefined ? command.id : owner
          delete next[drop]
          changed = true
          break
        }
        seen.set(chord, command.id)
      }
    }
    overrides.value = next
    persist()
  }

  function resetAll(): void {
    overrides.value = {}
    persist()
  }

  function persist(): void {
    try {
      persistence.set(KEY, JSON.stringify(overrides.value))
    } catch {
      // A storage failure must not detach the binding the user just recorded;
      // the in-memory value is still the one the listeners read.
    }
  }

  return { overrides, chords, chordOf, assign, reset, resetAll }
})
