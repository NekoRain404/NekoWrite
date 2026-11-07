/**
 * Keyboard chords: parse, match, and spell them the same way everywhere.
 *
 * The app had its shortcuts scattered across a handful of listeners — the
 * command palette's Ctrl+K/Ctrl+P, the editor's Ctrl+S, the rendered pane's
 * Ctrl+F — each comparing `event.key` by hand. That is fine until a user wants
 * to change one, and then every copy has to be found and kept in step. This
 * module is the one spelling: a chord is a small, normalised string, and
 * matching is a pure function.
 *
 * It deliberately does not try to own CodeMirror's or ProseMirror's internal
 * keymaps. Their bindings are part of the editing engine and are dispatched
 * against a focused view; what this registry owns is the app-level commands a
 * settings page can rebind without rebuilding an editor.
 */

export type CommandId =
  | 'palette.open'
  | 'palette.files'
  | 'palette.commands'
  | 'editor.save'
  | 'editor.find'

export interface KeybindingCommand {
  id: CommandId
  /** The default chord, in the same spelling {@link eventToChord} produces. */
  defaultChord: string
}

/** The app-level command set, in the order a settings page may offer it. */
export const KEYBINDING_COMMANDS: readonly KeybindingCommand[] = [
  // `palette.open` is the combined finder; the two mode-specific chords are
  // separate rows so a user who lives in file search can keep one chord there
  // and another for commands.
  { id: 'palette.open', defaultChord: 'Ctrl+K' },
  { id: 'palette.files', defaultChord: 'Ctrl+P' },
  { id: 'palette.commands', defaultChord: 'Ctrl+Shift+P' },
  { id: 'editor.save', defaultChord: 'Ctrl+S' },
  { id: 'editor.find', defaultChord: 'Ctrl+F' },
]

const MODIFIER_ORDER = ['Ctrl', 'Shift', 'Alt'] as const

interface ParsedChord {
  ctrl: boolean
  shift: boolean
  alt: boolean
  key: string
}

/** Normalise a chord's spelling: modifiers in a fixed order, and the key's
 *  case preserved for letters (Ctrl+Shift+P and Ctrl+Shift+p are one chord). */
export function normalizeChord(chord: string): string {
  const parts = chord.split('+').map((part) => part.trim()).filter(Boolean)
  if (parts.length === 0) return ''
  const modifiers = new Set<string>()
  let key = ''
  for (const part of parts) {
    const lower = part.toLowerCase()
    if (lower === 'ctrl' || lower === 'control') modifiers.add('Ctrl')
    else if (lower === 'shift') modifiers.add('Shift')
    else if (lower === 'alt' || lower === 'option') modifiers.add('Alt')
    else key = part.length === 1 ? part.toUpperCase() : part
  }
  if (!key) return ''
  return [...MODIFIER_ORDER.filter((modifier) => modifiers.has(modifier)), key].join('+')
}

function parseChord(chord: string): ParsedChord | null {
  const normal = normalizeChord(chord)
  if (!normal) return null
  const parts = normal.split('+')
  const key = parts[parts.length - 1]
  return {
    ctrl: parts.includes('Ctrl'),
    shift: parts.includes('Shift'),
    alt: parts.includes('Alt'),
    key,
  }
}

/** The chord an event names, or null for a bare modifier key-down. Ctrl and
 *  Cmd are the same modifier: Linux is the product target, and a Mac keyboard
 *  should not make every binding inert when one exists. */
export function eventToChord(event: KeyboardEvent): string | null {
  const key = event.key
  if (key === 'Control' || key === 'Shift' || key === 'Alt' || key === 'Meta') return null
  // `Space` is what KeyboardEvent calls the space bar; a chord spelling it as
  // `' '` would be unreadable in the settings table.
  const named = key === ' ' ? 'Space' : key.length === 1 ? key.toUpperCase() : key
  const parts: string[] = []
  if (event.ctrlKey || event.metaKey) parts.push('Ctrl')
  if (event.shiftKey) parts.push('Shift')
  if (event.altKey) parts.push('Alt')
  parts.push(named)
  return normalizeChord(parts.join('+'))
}

/** Whether an event is the chord. Both sides are normalised, so a stored
 *  `ctrl+shift+p` and an event's `Ctrl+Shift+P` are one chord. */
export function chordMatches(event: KeyboardEvent, chord: string): boolean {
  const expected = parseChord(chord)
  const actual = eventToChord(event)
  if (!expected || !actual) return false
  const actualParsed = parseChord(actual)
  return actualParsed !== null
    && actualParsed.ctrl === expected.ctrl
    && actualParsed.shift === expected.shift
    && actualParsed.alt === expected.alt
    && actualParsed.key.toLowerCase() === expected.key.toLowerCase()
}

/**
 * Chords the editing surfaces bind themselves. Handing one to a global command
 * does not merely collide: the palette's listener runs in the capture phase and
 * stops the event, so Ctrl+B would open the palette and bold would never reach
 * the editor. Reserved here rather than in the conflict table because they are
 * not app commands and have no row to point at.
 */
const RESERVED_EDITOR_CHORDS = new Set([
  'Ctrl+B',
  'Ctrl+I',
  'Ctrl+E',
  'Ctrl+U',
  'Ctrl+A',
  'Ctrl+C',
  'Ctrl+V',
  'Ctrl+X',
  'Ctrl+Z',
  'Ctrl+Shift+Z',
  'Ctrl+Y',
])

/** Whether a chord is usable as a global shortcut. A bare letter would fire
 *  while the user types; a function key or a modified chord is a deliberate
 *  gesture. The editing surface's own chords stay with the editor. */
export function isUsableGlobalChord(chord: string): boolean {
  const parsed = parseChord(chord)
  if (!parsed) return false
  if (RESERVED_EDITOR_CHORDS.has(normalizeChord(chord))) return false
  if (parsed.ctrl || parsed.alt) return true
  return /^F([1-9]|1[0-2])$/.test(parsed.key)
}
