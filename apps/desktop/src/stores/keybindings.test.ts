import { beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useKeybindingsStore } from './keybindings'
import { persistence } from '../services/persistence'

describe('keybinding store', () => {
  beforeEach(() => {
    localStorage.clear()
    persistence.set('nekowite.keybindings', '{}')
    setActivePinia(createPinia())
  })

  it('starts from the defaults', () => {
    const store = useKeybindingsStore()
    expect(store.chordOf('palette.open')).toBe('Ctrl+K')
    expect(store.chordOf('editor.save')).toBe('Ctrl+S')
  })

  it('records and persists an override', () => {
    const store = useKeybindingsStore()
    expect(store.assign('palette.open', 'Ctrl+Shift+K')).toEqual({ ok: true })
    expect(store.chordOf('palette.open')).toBe('Ctrl+Shift+K')
    expect(JSON.parse(localStorage.getItem('nekowite.keybindings') ?? '{}')).toEqual({
      'palette.open': 'Ctrl+Shift+K',
    })
  })

  it('refuses a bare letter and a chord another command owns', () => {
    const store = useKeybindingsStore()
    expect(store.assign('palette.open', 'K')).toEqual({
      ok: false,
      reason: 'invalid',
      conflictWith: null,
    })
    expect(store.assign('palette.open', 'Ctrl+S')).toEqual({
      ok: false,
      reason: 'conflict',
      conflictWith: 'editor.save',
    })
  })

  it('never restores a default on top of another command’s override', () => {
    const store = useKeybindingsStore()
    expect(store.assign('palette.files', 'Ctrl+Shift+F').ok).toBe(true)
    expect(store.assign('palette.open', 'Ctrl+P').ok).toBe(true)

    store.reset('palette.files')

    // `palette.files` is back on its default; `palette.open` must not keep the
    // chord that default now owns.
    expect(store.chordOf('palette.files')).toBe('Ctrl+P')
    expect(store.chordOf('palette.open')).toBe('Ctrl+K')
    const chords = Object.values(store.chords)
    expect(new Set(chords).size).toBe(chords.length)
  })

  it('resets one binding or all of them', () => {
    const store = useKeybindingsStore()
    store.assign('palette.open', 'Ctrl+Shift+K')
    store.reset('palette.open')
    expect(store.chordOf('palette.open')).toBe('Ctrl+K')
    store.assign('palette.files', 'Ctrl+Shift+F')
    store.resetAll()
    expect(store.chordOf('palette.files')).toBe('Ctrl+P')
  })
})
