import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, ref, type App as VueApp } from 'vue'
import { createPinia, setActivePinia, type Pinia } from 'pinia'
import TitleBar from './TitleBar.vue'
import { useDocumentListStore } from '../stores/document-list'
import { useViewStore } from '../stores/view'
import { t } from '../i18n'

const OUTLINE_POSITION_EVENT = 'nekowite:outline-position'

const controls = vi.hoisted(() => ({
  isMaximized: vi.fn(),
  minimize: vi.fn(),
  toggleMaximize: vi.fn(),
  close: vi.fn(),
  destroy: vi.fn(),
  startDragging: vi.fn(),
  onResized: vi.fn(),
}))

vi.mock('../platform/window', () => ({
  getWindowControls: () => controls,
}))

function mount(): { host: HTMLElement; app: VueApp } {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(TitleBar, {
    sidebarVisible: true,
    title: 'Test note',
    subtitle: 'subtitle',
  })
  app.mount(host)
  return { host, app }
}

interface TitleBarMountProps {
  sidebarVisible: boolean
  title: string
  subtitle: string
  onToggleSidebar?: () => void
}

function mountWithPinia(props: TitleBarMountProps): { host: HTMLElement; app: VueApp } {
  const host = document.createElement('div')
  document.body.appendChild(host)
  // `createApp`'s props parameter is an index-signature bag; the interface above
  // is the small, named subset this suite actually passes.
  const app = createApp(TitleBar, props as unknown as Record<string, unknown>)
  app.use(pinia)
  app.mount(host)
  return { host, app }
}

function publishHeading(
  item: { index: number; line: number; text: string; level: number } | null,
): void {
  window.dispatchEvent(
    new CustomEvent(OUTLINE_POSITION_EVENT, {
      detail: { tabId: 't1', pane: 'rendered', item },
    }),
  )
}

let pinia: Pinia

describe('TitleBar', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    pinia = createPinia()
    setActivePinia(pinia)
    ;(window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {}
    controls.isMaximized.mockResolvedValue(false)
    controls.minimize.mockResolvedValue(undefined)
    controls.toggleMaximize.mockResolvedValue(undefined)
    controls.close.mockResolvedValue(undefined)
    controls.destroy.mockResolvedValue(undefined)
    controls.startDragging.mockResolvedValue(undefined)
    controls.onResized.mockResolvedValue(() => {})
  })

  afterEach(() => {
    delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
    document.body.innerHTML = ''
  })

  it('does not mark the whole UI as a native drag region', () => {
    const { host, app } = mount()
    try {
      expect(host.querySelector('[data-tauri-drag-region]')).toBeNull()
    } finally {
      app.unmount()
    }
  })

  it('starts a window drag only from the titlebar drag zone', async () => {
    const { host, app } = mount()
    try {
      const zone = host.querySelector('.tb-center')
      if (!zone) throw new Error('drag zone missing')
      zone.dispatchEvent(new MouseEvent('mousedown', { button: 0, detail: 1, bubbles: true }))
      expect(controls.startDragging).toHaveBeenCalledTimes(1)
    } finally {
      app.unmount()
    }
  })

  it('does not start a window drag from buttons or window controls', () => {
    const { host, app } = mount()
    try {
      const button = host.querySelector('.tb-btn')
      const close = host.querySelector('.tb-window-close')
      if (!button || !close) throw new Error('controls missing')
      button.dispatchEvent(new MouseEvent('mousedown', { button: 0, detail: 1, bubbles: true }))
      close.dispatchEvent(new MouseEvent('mousedown', { button: 0, detail: 1, bubbles: true }))
      expect(controls.startDragging).not.toHaveBeenCalled()
    } finally {
      app.unmount()
    }
  })

  it('does not start a window drag when clicking an icon inside a control', () => {
    const { host, app } = mount()
    try {
      const icon = host.querySelector('.tb-window-close svg')
      if (!icon) throw new Error('icon missing')
      icon.dispatchEvent(new MouseEvent('mousedown', { button: 0, detail: 1, bubbles: true }))
      expect(controls.startDragging).not.toHaveBeenCalled()
    } finally {
      app.unmount()
    }
  })

  it('asks the native window to close, with destroy as a fallback', async () => {
    const { host, app } = mount()
    try {
      const close = host.querySelector('.tb-window-close')
      if (!close) throw new Error('close control missing')
      controls.close.mockResolvedValueOnce(undefined)
      close.dispatchEvent(new MouseEvent('click', { bubbles: true }))
      await Promise.resolve()
      expect(controls.close).toHaveBeenCalledTimes(1)
      expect(controls.destroy).not.toHaveBeenCalled()
    } finally {
      app.unmount()
    }
  })

  it('uses destroy when the native close fails', async () => {
    const { host, app } = mount()
    try {
      const close = host.querySelector('.tb-window-close')
      if (!close) throw new Error('close control missing')
      controls.close.mockRejectedValueOnce(new Error('close blocked'))
      close.dispatchEvent(new MouseEvent('click', { bubbles: true }))
      await Promise.resolve()
      await Promise.resolve()
      expect(controls.destroy).toHaveBeenCalledTimes(1)
    } finally {
      app.unmount()
    }
  })

  it('does not start a window drag outside a Tauri runtime', () => {
    delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
    const { host, app } = mount()
    try {
      const zone = host.querySelector('.tb-center')
      if (!zone) throw new Error('drag zone missing')
      zone.dispatchEvent(new MouseEvent('mousedown', { button: 0, detail: 1, bubbles: true }))
      expect(controls.startDragging).not.toHaveBeenCalled()
    } finally {
      app.unmount()
    }
  })

  // ---- The breadcrumb -----------------------------------------------------

  it('renders directories and the current heading as clickable segments', async () => {
    const { host, app } = mountWithPinia({
      sidebarVisible: true,
      title: 'alpha.md',
      subtitle: 'notes/deep',
    })
    try {
      const dirs = [...host.querySelectorAll('.tb-crumb-dir')].map((el) => el.textContent?.trim())
      expect(dirs).toEqual(['notes', 'deep'])
      // Before a pane reports, the filename is the only title there is.
      expect(host.querySelector('.tb-title')?.textContent?.trim()).toBe('alpha.md')

      publishHeading({ index: 1, line: 7, text: 'Current section', level: 2 })
      await nextTick()

      const heading = host.querySelector<HTMLButtonElement>('.tb-crumb-heading')
      expect(heading?.textContent?.trim()).toBe('Current section')
      expect(host.querySelector('.tb-title')).toBeNull()

      heading!.click()
      expect(useViewStore().pendingOutlineTarget).toEqual({ line: 7, index: 1 })
    } finally {
      app.unmount()
    }
  })

  it('opens the folders view when a directory segment is clicked', () => {
    const toggleSidebar = vi.fn()
    const { host, app } = mountWithPinia({
      sidebarVisible: false,
      title: 'alpha.md',
      subtitle: 'notes/deep',
      onToggleSidebar: toggleSidebar,
    })
    try {
      const dir = host.querySelector<HTMLButtonElement>('.tb-crumb-dir')
      expect(dir?.textContent?.trim()).toBe('notes')
      dir!.click()

      expect(useDocumentListStore().listView).toBe('folders')
      // The click has to land where the user can see it.
      expect(toggleSidebar).toHaveBeenCalledTimes(1)
    } finally {
      app.unmount()
    }
  })

  it('shows only directories once the document reports no headings', async () => {
    const { host, app } = mountWithPinia({
      sidebarVisible: true,
      title: 'alpha.md',
      subtitle: 'notes/deep',
    })
    try {
      publishHeading(null)
      await nextTick()

      expect([...host.querySelectorAll('.tb-crumb-dir')].map((el) => el.textContent?.trim())).toEqual([
        'notes',
        'deep',
      ])
      expect(host.querySelector('.tb-crumb-heading')).toBeNull()
      expect(host.querySelector('.tb-title')).toBeNull()
    } finally {
      app.unmount()
    }
  })

  it('keeps the untitled label for a document with no path', async () => {
    const { host, app } = mountWithPinia({
      sidebarVisible: true,
      title: t('tabs.untitled'),
      subtitle: '',
    })
    try {
      publishHeading({ index: 0, line: 0, text: 'A heading', level: 1 })
      await nextTick()

      expect(host.querySelector('.tb-title')?.textContent?.trim()).toBe(t('tabs.untitled'))
      expect(host.querySelector('.tb-crumb-heading')).toBeNull()
    } finally {
      app.unmount()
    }
  })

  it('drops the previous document’s heading when the title changes', async () => {
    const title = ref('alpha.md')
    const subtitle = ref('notes')
    const host = document.createElement('div')
    document.body.appendChild(host)
    const app = createApp({
      setup() {
        return () =>
          h(TitleBar, {
            sidebarVisible: true,
            title: title.value,
            subtitle: subtitle.value,
          })
      },
    })
    app.use(pinia)
    app.mount(host)
    try {
      publishHeading({ index: 1, line: 7, text: 'Old section', level: 2 })
      await nextTick()
      expect(host.querySelector('.tb-crumb-heading')?.textContent?.trim()).toBe('Old section')

      subtitle.value = 'other'
      await nextTick()

      expect(host.querySelector('.tb-crumb-heading')).toBeNull()
      expect([...host.querySelectorAll('.tb-crumb-dir')].map((el) => el.textContent?.trim())).toEqual([
        'other',
      ])
    } finally {
      app.unmount()
    }
  })
})
