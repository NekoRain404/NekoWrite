import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App as VueApp } from 'vue'
import { createPinia, setActivePinia, type Pinia } from 'pinia'

vi.mock('../platform/gateways/fs', () => ({
  fsService: {
    read: vi.fn().mockResolvedValue(''),
    write: vi.fn(),
    list: vi.fn().mockResolvedValue([]),
    watch: vi.fn(),
    stat: vi.fn(),
    onFsChange: vi.fn().mockResolvedValue(() => undefined),
    listHistory: vi.fn().mockResolvedValue([]),
    listTrash: vi.fn().mockResolvedValue([]),
  },
}))

vi.mock('../services/vault-files', () => ({
  vaultFileIndex: { invalidate: vi.fn(), files: vi.fn(() => []) },
}))

const runEditorCommandMock = vi.hoisted(() => vi.fn(() => true))
vi.mock('../services/run-editor-command', () => ({ runEditorCommand: runEditorCommandMock }))

import CommandPalette from './CommandPalette.vue'
import { useDocumentListStore } from '../stores/document-list'
import { useTabsStore } from '../stores/tabs'
import { useViewStore } from '../stores/view'
import { t } from '../i18n'

let pinia: Pinia
let mounted: VueApp[] = []

// Controllable rAF: the fade-in paint is deferred by two frames, and the
// close path must be able to cancel it.
let rafQueue: Array<() => void> = []

function stubRaf(): void {
  rafQueue = []
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
    rafQueue.push(() => cb(0))
    return rafQueue.length
  })
  vi.stubGlobal('cancelAnimationFrame', (id: number) => {
    rafQueue[id - 1] = () => undefined
  })
}

function flushRaf(): void {
  const queue = rafQueue
  rafQueue = []
  for (const cb of queue) cb()
}

let reducedMotion = true
function stubMotion(): void {
  vi.stubGlobal('matchMedia', () => ({
    matches: reducedMotion,
    addEventListener() {},
    removeEventListener() {},
  }))
}

/**
 * Mount the palette where the app mounts it.
 *
 * `shell` is `AppShell.vue`'s element: the one that carries the user's appearance, and the
 * element `AppShell.vue` renders this component inside (`<CommandPalette />` is a direct child of
 * `.shell`). It is not teleported — the reason is in the component, and it comes down to an
 * `inset: 0` overlay's containing block being the box it is meant to fill. A case that leaves the
 * shell off is mounting into a page the product does not have.
 */
function mount(options: { shell?: boolean } = {}): void {
  const shell = document.createElement('div')
  if (options.shell === true) {
    shell.className = 'shell'
    shell.dataset.theme = 'dark'
  }
  document.body.appendChild(shell)
  const host = document.createElement('div')
  shell.appendChild(host)
  const app = createApp(CommandPalette)
  app.use(pinia)
  app.mount(host)
  mounted.push(app)
}

function pressCtrlK(): void {
  window.dispatchEvent(
    new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true, cancelable: true }),
  )
}

function pressCtrlP(): void {
  window.dispatchEvent(
    new KeyboardEvent('keydown', { key: 'p', ctrlKey: true, bubbles: true, cancelable: true }),
  )
}

function pressCtrlShiftP(): void {
  window.dispatchEvent(
    new KeyboardEvent('keydown', {
      key: 'P',
      ctrlKey: true,
      shiftKey: true,
      bubbles: true,
      cancelable: true,
    }),
  )
}

function pressEscape(): void {
  window.dispatchEvent(
    new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }),
  )
}

function overlay(): Element | null {
  return document.body.querySelector('.palette-overlay')
}

function paletteItems(): HTMLElement[] {
  return [...document.body.querySelectorAll<HTMLElement>('.palette-item')]
}

function itemLabels(): string[] {
  return paletteItems().map((el) => (el.querySelector('.palette-item-label')?.textContent ?? '').trim())
}

function itemWithLabel(label: string): HTMLElement | null {
  return paletteItems().find(
    (el) => (el.querySelector('.palette-item-label')?.textContent ?? '').trim() === label,
  ) ?? null
}

/** Type into the palette search box the way a user does (v-model listens for the
 *  native `input` event). */
function typeQuery(value: string): void {
  const input = document.body.querySelector<HTMLInputElement>('.palette-input')
  if (!input) throw new Error('palette input not rendered')
  input.value = value
  input.dispatchEvent(new Event('input'))
}

function painted(): boolean {
  return overlay()?.classList.contains('is-open') ?? false
}

function inputPlaceholder(): string {
  return document.body.querySelector<HTMLInputElement>('.palette-input')?.placeholder ?? ''
}

const settle = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms))

/**
 * Long enough for the overlay to leave the tree on the *animated* close path.
 *
 * The palette holds the node for `--app-motion` while it fades, and there is no
 * stylesheet in this environment, so the component's own `MOTION_FALLBACK_MS`
 * is what governs — 300ms. The other close tests run under reduced motion,
 * where the node goes on the same tick, which is why only the two that opt out
 * of it need this. This is the harness keeping up with a duration, not an
 * assertion being loosened: what is asserted is still "the overlay is gone".
 */
const AFTER_FADE = 400

beforeEach(async () => {
  pinia = createPinia()
  setActivePinia(pinia)
  document.body.innerHTML = ''
  mounted = []
  reducedMotion = true
  runEditorCommandMock.mockClear()
  stubRaf()
  stubMotion()
  mount()
  await nextTick()
})

afterEach(() => {
  mounted.forEach((app) => app.unmount())
  mounted = []
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

describe('CommandPalette toggle', () => {
  it('opens on Ctrl+K and closes on a second Ctrl+K', async () => {
    expect(overlay()).toBeNull()

    pressCtrlK()
    await nextTick()
    expect(overlay()).not.toBeNull()
    expect(painted()).toBe(true)

    pressCtrlK()
    await nextTick()
    await settle(250)
    expect(overlay()).toBeNull()
  })

  it('closes on Escape', async () => {
    pressCtrlK()
    await nextTick()
    expect(overlay()).not.toBeNull()

    pressEscape()
    await nextTick()
    await settle(250)
    expect(overlay()).toBeNull()
  })

  it('closes on Escape even before the fade-in has painted', async () => {
    // Non-reduced motion defers the fade-in by two frames, so `visible` is
    // still false right after opening. Gating Escape on that flag made the
    // first Escape press do nothing.
    reducedMotion = false
    pressCtrlK()
    await nextTick()
    expect(overlay()).not.toBeNull()
    expect(painted()).toBe(false)

    pressEscape()
    await nextTick()
    await settle(AFTER_FADE)
    expect(overlay()).toBeNull()
  })

  it('reopens when Ctrl+K arrives during the fade-out', async () => {
    pressCtrlK()
    await nextTick()
    expect(overlay()).not.toBeNull()

    pressEscape()
    await nextTick()

    // A palette mid fade-out counts as closed, so this press revives it instead
    // of being swallowed by the in-flight close.
    pressCtrlK()
    await nextTick()
    await settle(250)
    expect(overlay()).not.toBeNull()
    expect(painted()).toBe(true)
  })

  it('cancels the deferred fade-in paint when closed first', async () => {
    reducedMotion = false
    pressCtrlK()
    await nextTick()
    expect(overlay()).not.toBeNull()

    // Close before the fade-in has painted. The palette is still mounted for the
    // fade duration, which is what makes the stale flag observable.
    pressEscape()
    await nextTick()
    expect(painted()).toBe(false)

    // Flushing the cancelled frame must NOT paint: a late paint would flip the
    // open flag back on while the palette is closing.
    flushRaf()
    flushRaf()
    await nextTick()
    expect(painted()).toBe(false)

    await settle(AFTER_FADE)
    expect(overlay()).toBeNull()

    // And it is still usable afterwards.
    pressCtrlK()
    await nextTick()
    expect(overlay()).not.toBeNull()
    flushRaf()
    flushRaf()
    await nextTick()
    expect(painted()).toBe(true)
  })

  it('ignores Escape when it is not open', async () => {
    pressEscape()
    await nextTick()
    await settle(20)
    expect(overlay()).toBeNull()
  })
})

/** The listbox may only own options (and presentational wrappers): anything
 *  else inside it is announced as an option or dropped from the accessibility
 *  tree inconsistently. */
const ALLOWED_INSIDE_LISTBOX = new Set(['option', 'presentation', 'none', 'group'])

describe('CommandPalette listbox composition', () => {
  it('exposes only options and presentational wrappers inside role=listbox', async () => {
    await useTabsStore().openTab(null)
    pressCtrlK()
    await nextTick()

    const listbox = document.body.querySelector<HTMLElement>('[role="listbox"]')!
    expect(listbox).toBeTruthy()
    const offenders = [...listbox.querySelectorAll<HTMLElement>('[role]')]
      .filter((el) => el !== listbox)
      .map((el) => `${el.className}:${el.getAttribute('role')}`)
      .filter((entry) => !ALLOWED_INSIDE_LISTBOX.has(entry.split(':')[1] ?? ''))

    expect(offenders).toEqual([])

    // Every listbox child that isn't an option must be hidden from the
    // accessibility tree, so the option index stays truthful.
    const wrappers = [...listbox.children].filter(
      (child) => child.getAttribute('role') !== 'option',
    )
    for (const wrapper of wrappers) {
      expect(['presentation', 'none']).toContain(wrapper.getAttribute('role'))
    }
  })
})

describe('CommandPalette commands without an open document', () => {
  it('offers no editor command — and says why — while no document is open', async () => {
    pressCtrlK()
    await nextTick()

    // Every palette command runs against the live editor model, so with no
    // document open each one would be a silent no-op: `runEditorCommand` reports
    // "nothing handled it" and the row did nothing at all. Nothing that cannot
    // run is offered.
    expect(itemLabels()).toEqual([])
    // The empty list is explained instead of leaving a dead command list behind.
    expect(document.body.textContent).toContain(t('palette.noDocument'))

    // A query that exactly matches a formatting command still offers nothing.
    typeQuery(t('command.bold'))
    await nextTick()
    expect(itemLabels()).toEqual([])
  })

  it('offers the editor commands again once a document is open', async () => {
    await useTabsStore().openTab(null)
    pressCtrlK()
    await nextTick()

    const labels = itemLabels()
    expect(labels).toContain(t('command.bold'))
    expect(labels).toContain(t('command.heading:h1'))
    // The builtin formatting set (20 commands) is offered again with a document.
    expect(labels.length).toBeGreaterThanOrEqual(20)
    expect(document.body.textContent).not.toContain(t('chat.emptyDocHint'))

    // Executing a row dispatches through the shared, mode-aware runner.
    itemWithLabel(t('command.bold'))?.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    await nextTick()
    expect(runEditorCommandMock).toHaveBeenCalledWith('bold')
  })
})

describe('where the palette is rendered', () => {
  /**
   * The overlay used to be teleported to `body`, which is outside `.shell` — the element
   * `AppShell.vue:285-292` puts the user's appearance on. Measured in Chromium with dark, `forest`
   * and the serif interface font driven through the Appearance page: the palette drew
   * `color(srgb 0.998824 0.994784 0.982784)` on the light `--app-elevated`, with the light shadow
   * and `system-ui` on its own search field.
   *
   * This is the one member of that family that drops its teleport instead of retargeting it, and
   * the case is written as the *absence* of one: the overlay is a child of the element the
   * component was mounted in.
   */
  it('renders where it is written, inside the element that carries the appearance', async () => {
    // This file's `beforeEach` mounts one palette of its own, without a shell — and a second one
    // beside it would make every `overlay()` below read whichever came first in the body. So the
    // first goes away and this case mounts the one it is about.
    for (const app of mounted) app.unmount()
    mounted = []
    document.body.innerHTML = ''
    mount({ shell: true })
    pressCtrlK()
    await nextTick()

    const shell = document.body.querySelector('.shell')
    expect(shell).not.toBeNull()
    expect(overlay(), 'the palette opened').not.toBeNull()
    expect(overlay()?.closest('.shell')).toBe(shell)
    // A teleport is what would have put it on `body` — that is where this one used to be — and one
    // copy of the overlay is the whole of it.
    expect(overlay()?.parentElement).not.toBe(document.body)
    expect(document.querySelectorAll('.palette-overlay')).toHaveLength(1)
    expect(document.body.querySelector(':scope > .palette-overlay')).toBeNull()
  })
})


describe('CommandPalette modes', () => {
  it('opens quick-file on Ctrl+P and lists recent files, not open tabs', async () => {
    await useTabsStore().openTab(null)
    useDocumentListStore().touchRecent('/v/notes/alpha.md')

    pressCtrlP()
    await nextTick()

    expect(overlay(), 'Ctrl+P opens the palette').not.toBeNull()
    expect(inputPlaceholder()).toBe(t('palette.placeholderFiles'))
    expect(itemLabels()).toContain('alpha.md')
    // The command set exists (a document is open) but belongs to the other mode.
    expect(itemLabels()).not.toContain(t('command.bold'))
    expect(document.body.textContent).toContain(t('palette.groupRecentFiles'))
  })

  it('opens the command list on Ctrl+Shift+P and shows shortcut hints', async () => {
    await useTabsStore().openTab(null)
    useDocumentListStore().touchRecent('/v/notes/alpha.md')

    pressCtrlShiftP()
    await nextTick()

    expect(overlay()).not.toBeNull()
    expect(inputPlaceholder()).toBe(t('palette.placeholderCommands'))
    expect(itemLabels()).toContain(t('command.bold'))
    expect(itemLabels()).not.toContain('alpha.md')

    const bold = itemWithLabel(t('command.bold'))
    expect(bold, 'the command row is rendered').not.toBeNull()
    expect(bold?.querySelector('.palette-item-shortcut')?.textContent).toBe('Ctrl+B')
  })

  it('narrows any palette to commands when the query starts with >', async () => {
    await useTabsStore().openTab(null)
    useDocumentListStore().touchRecent('/v/notes/alpha.md')

    pressCtrlK()
    await nextTick()
    typeQuery('>')
    await nextTick()

    expect(itemLabels()).toContain(t('command.bold'))
    expect(itemLabels()).not.toContain('alpha.md')

    typeQuery('>bold')
    await nextTick()
    expect(itemLabels()).toEqual([t('command.bold')])
  })

  it('finds commands by subsequence in the real catalogue (bt, hd2)', async () => {
    await useTabsStore().openTab(null)
    pressCtrlShiftP()
    await nextTick()

    typeQuery('bt')
    await nextTick()
    expect(itemLabels()).toContain(t('command.bold'))

    typeQuery('hd2')
    await nextTick()
    expect(itemLabels()).toContain(t('command.heading:h2'))
  })

  it('ignores Ctrl+P while an IME is composing', async () => {
    window.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'p',
        ctrlKey: true,
        isComposing: true,
        bubbles: true,
        cancelable: true,
      }),
    )
    await nextTick()
    expect(overlay()).toBeNull()
  })
})

describe('CommandPalette command execution and history', () => {
  it('runs the highlighted command on Enter and remembers it for the empty state', async () => {
    await useTabsStore().openTab(null)
    pressCtrlShiftP()
    await nextTick()

    typeQuery('bold')
    await nextTick()
    const input = document.body.querySelector<HTMLInputElement>('.palette-input')!
    input.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }),
    )
    await nextTick()

    expect(runEditorCommandMock).toHaveBeenCalledWith('bold')
    expect(overlay()).toBeNull()

    // Reopen with the combined shortcut: the persisted MRU is the first group,
    // and the command row is reachable there without typing.
    pressCtrlK()
    await nextTick()
    expect(document.body.textContent).toContain(t('palette.groupRecentCommands'))
    expect(itemWithLabel(t('command.bold'))).not.toBeNull()
  })
})

describe('CommandPalette headings', () => {
  it('lists the current document headings and jumps through the view store', async () => {
    await useTabsStore().openTab(null, '# Alpha\n## Beta')

    pressCtrlK()
    await nextTick()
    typeQuery('Beta')
    await nextTick()

    expect(itemLabels()).toContain('Beta')
    expect(document.body.textContent).toContain(t('palette.groupHeading'))
    const row = itemWithLabel('Beta')
    expect(row).not.toBeNull()
    expect(row?.querySelector('.palette-item-hint')?.textContent).toBe('H2')

    row?.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    await nextTick()

    // The palette reuses the outline panel's target, not a second scroll path.
    expect(useViewStore().pendingOutlineTarget).toEqual({ line: 1, index: 1 })
  })
})
