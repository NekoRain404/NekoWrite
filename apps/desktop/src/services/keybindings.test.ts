import { describe, expect, it } from 'vitest'
import { chordMatches, eventToChord, isUsableGlobalChord, normalizeChord } from './keybindings'

function key(init: KeyboardEventInit): KeyboardEvent {
  return new KeyboardEvent('keydown', init)
}

describe('keybinding chords', () => {
  it('normalises modifier order and letter case', () => {
    expect(normalizeChord('shift+ctrl+p')).toBe('Ctrl+Shift+P')
    expect(normalizeChord('Ctrl + K')).toBe('Ctrl+K')
    expect(normalizeChord('ctrl')).toBe('')
  })

  it('names the chord an event carries', () => {
    expect(eventToChord(key({ key: 'k', ctrlKey: true }))).toBe('Ctrl+K')
    expect(eventToChord(key({ key: 'P', ctrlKey: true, shiftKey: true }))).toBe('Ctrl+Shift+P')
    expect(eventToChord(key({ key: ' ' }))).toBe('Space')
    expect(eventToChord(key({ key: 'Control', ctrlKey: true }))).toBeNull()
  })

  it('matches the same chord spelled differently', () => {
    expect(chordMatches(key({ key: 'k', ctrlKey: true }), 'ctrl+k')).toBe(true)
    expect(chordMatches(key({ key: 'k', ctrlKey: true, shiftKey: true }), 'Ctrl+K')).toBe(false)
  })

  it('refuses bare letters as global shortcuts', () => {
    expect(isUsableGlobalChord('K')).toBe(false)
    expect(isUsableGlobalChord('Ctrl+K')).toBe(true)
    expect(isUsableGlobalChord('F5')).toBe(true)
  })
})
