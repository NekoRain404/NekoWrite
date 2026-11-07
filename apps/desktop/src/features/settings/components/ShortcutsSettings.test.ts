import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App as VueApp } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import ShortcutsSettings from './ShortcutsSettings.vue'
import { useKeybindingsStore } from '../../../stores/keybindings'
import { persistence } from '../../../services/persistence'
import { modalStack } from '../../../services/modal-stack'

let mounted: VueApp[] = []

function mount(): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(ShortcutsSettings)
  app.use(setActivePinia(createPinia()))
  app.mount(host)
  mounted.push(app)
  return host
}

function press(init: KeyboardEventInit): void {
  document.body.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }))
}

describe('ShortcutsSettings', () => {
  beforeEach(() => {
    modalStack.resetModalStack()
    localStorage.clear()
    persistence.set('nekowite.keybindings', '{}')
    document.body.innerHTML = ''
    mounted = []
  })

  afterEach(() => {
    mounted.forEach((app) => app.unmount())
    mounted = []
    document.body.innerHTML = ''
  })

  it('records a new chord and shows it in the row', async () => {
    const host = mount()
    await nextTick()
    host.querySelector<HTMLButtonElement>('[data-test="shortcut-record-palette.open"]')!.click()
    press({ key: 'K', ctrlKey: true, shiftKey: true })
    await nextTick()

    expect(useKeybindingsStore().chordOf('palette.open')).toBe('Ctrl+Shift+K')
    expect(host.querySelector('[data-command="palette.open"] kbd')?.textContent).toBe('Ctrl+Shift+K')
  })

  it('refuses a chord another command already owns', async () => {
    const host = mount()
    await nextTick()
    host.querySelector<HTMLButtonElement>('[data-test="shortcut-record-palette.open"]')!.click()
    press({ key: 'S', ctrlKey: true })
    await nextTick()

    expect(useKeybindingsStore().chordOf('palette.open')).toBe('Ctrl+K')
    expect(host.querySelector('[data-test="shortcut-status"]')?.textContent).toContain('保存当前文档')
  })

  it('cancels the recording on Escape without closing the dialog behind it', async () => {
    // The settings panel listens for Escape on the same window in the same
    // capture phase, so `stopPropagation` cannot keep it from closing. The
    // recording claims the modal stack instead.
    const settingsToken = modalStack.claimModal('settings-panel')
    let closed = 0
    const onSettingsEscape = (event: KeyboardEvent): void => {
      if (event.key === 'Escape' && modalStack.isTopModal(settingsToken)) closed += 1
    }
    window.addEventListener('keydown', onSettingsEscape, true)

    const host = mount()
    await nextTick()
    const record = host.querySelector<HTMLButtonElement>('[data-test="shortcut-record-palette.open"]')!
    record.click()
    press({ key: 'Escape' })
    await nextTick()

    expect(closed).toBe(0)
    expect(record.classList.contains('recording')).toBe(false)
    window.removeEventListener('keydown', onSettingsEscape, true)
  })

  it('refuses a bare letter and resets a recorded binding', async () => {
    const host = mount()
    await nextTick()
    const record = host.querySelector<HTMLButtonElement>('[data-test="shortcut-record-palette.open"]')!
    record.click()
    press({ key: 'K' })
    await nextTick()
    expect(host.querySelector('[data-test="shortcut-status"]')?.textContent).toContain('Ctrl')

    press({ key: 'K', ctrlKey: true, shiftKey: true })
    await nextTick()
    expect(useKeybindingsStore().chordOf('palette.open')).toBe('Ctrl+Shift+K')
    host.querySelector<HTMLButtonElement>('[data-test="shortcut-reset-palette.open"]')!.click()
    await nextTick()
    expect(useKeybindingsStore().chordOf('palette.open')).toBe('Ctrl+K')
  })
})
