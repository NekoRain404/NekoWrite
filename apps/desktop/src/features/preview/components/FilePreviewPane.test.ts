import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App as VueApp } from 'vue'
import { createPinia, setActivePinia, type Pinia } from 'pinia'
import FilePreviewPane from './FilePreviewPane.vue'
import { useFilePreviewStore } from '../../../stores/file-preview'
import { useTabsStore } from '../../../stores/tabs'
import { t } from '../../../i18n'

const fs = vi.hoisted(() => ({
  resolveMediaPath: vi.fn(),
  read: vi.fn(),
  stat: vi.fn(),
  write: vi.fn(),
}))

vi.mock('../../../platform/gateways/fs', () => ({ fsService: fs }))

const flush = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0))

let pinia: Pinia
let mounted: VueApp[] = []

function mountPane(): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(FilePreviewPane)
  app.use(pinia)
  app.mount(host)
  mounted.push(app)
  return host
}

describe('FilePreviewPane', () => {
  beforeEach(() => {
    pinia = createPinia()
    setActivePinia(pinia)
    useTabsStore().vault = 'vault'
    fs.resolveMediaPath.mockReset()
    fs.read.mockReset()
    fs.stat.mockReset()
    fs.write.mockReset()
    fs.stat.mockResolvedValue({ size: 5, mtime: 1 })
    fs.read.mockResolvedValue('hello')
    fs.resolveMediaPath.mockResolvedValue('asset://localhost/vault/pic.png')
    document.body.innerHTML = ''
    mounted = []
  })

  afterEach(() => {
    mounted.forEach((app) => app.unmount())
    mounted = []
    document.body.innerHTML = ''
  })

  it('renders an image through the host-resolved media URL', async () => {
    useFilePreviewStore().open('/vault/pic.png')
    const host = mountPane()
    await flush()
    await nextTick()

    const image = host.querySelector<HTMLImageElement>('img')
    expect(image?.getAttribute('src')).toBe('asset://localhost/vault/pic.png')
    expect(image?.getAttribute('alt')).toBe('pic.png')
    expect(fs.resolveMediaPath).toHaveBeenCalledWith('vault', '/vault/pic.png')
    expect(fs.read).not.toHaveBeenCalled()
  })

  it('reads a text file once and shows it without an editor until Edit', async () => {
    useFilePreviewStore().open('/vault/notes.txt')
    const host = mountPane()
    await flush()
    await nextTick()

    expect(host.querySelector('pre')?.textContent).toBe('hello')
    expect(host.querySelector('[data-testid="code-file-editor"]')).toBeNull()
    expect(fs.read).toHaveBeenCalledWith('vault', '/vault/notes.txt')
  })

  it('previews HTML in a sandboxed srcdoc frame', async () => {
    fs.read.mockResolvedValue('<h1>hi</h1>')
    useFilePreviewStore().open('/vault/page.html')
    const host = mountPane()
    await flush()
    await nextTick()

    const frame = host.querySelector<HTMLIFrameElement>('iframe')
    expect(frame?.getAttribute('srcdoc')).toBe('<h1>hi</h1>')
    expect(frame?.getAttribute('sandbox')).toBe('')
    expect(host.textContent).toContain(t('preview.htmlSandbox'))
  })

  it('names an unsupported file instead of doing nothing', async () => {
    useFilePreviewStore().open('/vault/archive.zip')
    const host = mountPane()
    await flush()
    await nextTick()

    expect(host.textContent).toContain(t('preview.unsupportedTitle'))
    expect(host.textContent).toContain('archive.zip')
    expect(fs.read).not.toHaveBeenCalled()
  })

  it('refuses a text file above the preview limit before reading it', async () => {
    fs.stat.mockResolvedValue({ size: 5 * 1024 * 1024, mtime: 1 })
    useFilePreviewStore().open('/vault/huge.log')
    const host = mountPane()
    await flush()
    await nextTick()

    expect(host.textContent).toContain(t('preview.textTooLarge', { limit: '2 MB' }))
    expect(fs.read).not.toHaveBeenCalled()
  })

  it('reports a failed media resolve and closes on the close button', async () => {
    fs.resolveMediaPath.mockRejectedValue(new Error('refused'))
    const preview = useFilePreviewStore()
    preview.open('/vault/pic.png')
    const host = mountPane()
    await flush()
    await nextTick()

    expect(host.textContent).toContain(t('preview.loadFailed', { reason: 'refused' }))
    host.querySelector<HTMLButtonElement>('.fp-close')!.click()
    await nextTick()
    expect(preview.request).toBeNull()
  })
})
