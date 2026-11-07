/**
 * The export preview dialog, driven through its controls.
 *
 * pdfmake, the markdown renderer and pdf.js are mocked: each is a large
 * lazy-loaded dependency with its own test suite, and what this file pins is
 * the dialog's own contract — when it renders, what it hands to the PDF
 * service, where the bytes go on Save and Print, and that a failed render is
 * shown rather than swallowed.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, type App as VueApp } from 'vue'
import { createPinia, setActivePinia, type Pinia } from 'pinia'
import ExportPdfPreviewDialog from './ExportPdfPreviewDialog.vue'
import { useExportPreviewStore } from '../../../stores/export-preview'
import { useSettingsStore } from '../../../stores/settings'
import { useTabsStore } from '../../../stores/tabs'
import { t } from '../../../i18n'

const mocks = vi.hoisted(() => {
  class PdfExportError extends Error {
    readonly code: string

    constructor(code: string, message: string) {
      super(message)
      this.name = 'PdfExportError'
      this.code = code
    }
  }
  return {
    PdfExportError,
    createPdfBytes: vi.fn(),
    savePdfToVault: vi.fn(),
    printPdfBytes: vi.fn(),
    renderDocumentAsync: vi.fn(),
    prepareSource: vi.fn((source: string) => source),
    toRenderOptions: vi.fn(() => ({})),
    flushEdits: vi.fn(),
    saveFileDialog: vi.fn(),
    read: vi.fn(),
    announce: vi.fn(),
    notifyError: vi.fn(),
    openPdf: vi.fn(),
  }
})

vi.mock('../../../services/pdf-export', () => ({
  PdfExportError: mocks.PdfExportError,
  createPdfBytes: mocks.createPdfBytes,
  savePdfToVault: mocks.savePdfToVault,
  printPdfBytes: mocks.printPdfBytes,
}))
vi.mock('../../../services/export-render', () => ({
  renderDocumentAsync: mocks.renderDocumentAsync,
  prepareSource: mocks.prepareSource,
  toRenderOptions: mocks.toRenderOptions,
}))
vi.mock('../../../platform/gateways/fs', () => ({
  fsService: { saveFileDialog: mocks.saveFileDialog, read: mocks.read },
}))
vi.mock('../../../services/editor-ownership', () => ({ flushEdits: mocks.flushEdits }))
vi.mock('../../../services/announcer', () => ({ announce: mocks.announce }))
vi.mock('../../../services/errors', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../../services/errors')>()),
  notifyError: mocks.notifyError,
}))
// The viewer's own fetch of the PDF is not what this file tests; a rejected
// load leaves the viewer in its error state without touching the dialog.
vi.mock('../../preview/services/pdf-loader', () => ({ openPdf: mocks.openPdf }))

const createObjectURL = vi.fn<(blob: Blob) => string>(() => 'blob:preview-pdf')
const revokeObjectURL = vi.fn<(url: string) => void>()

let pinia: Pinia
let mounted: VueApp[] = []
let closed = 0

function openTab(): void {
  const tabs = useTabsStore()
  tabs.vault = '/vault'
  tabs.tabs.splice(0, tabs.tabs.length)
  tabs.tabs.push({
    id: 't1',
    path: 'notes/alpha.md',
    content: '# Alpha',
    savedContent: '# Alpha',
    dirty: false,
    pendingAssetPaths: [],
  })
  tabs.activeId = 't1'
}

function mount(open = true): void {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    render: () =>
      h(ExportPdfPreviewDialog, {
        open,
        onClose: () => {
          closed += 1
        },
      }),
  })
  app.use(pinia)
  app.mount(host)
  mounted.push(app)
}

async function flush(): Promise<void> {
  for (let i = 0; i < 8; i += 1) {
    await nextTick()
    await new Promise((resolve) => setTimeout(resolve, 0))
  }
}

function query<T extends Element>(selector: string): T | null {
  return document.querySelector<T>(selector)
}

function button(name: string): HTMLButtonElement {
  const el = query<HTMLButtonElement>(`[data-test="${name}"]`)
  if (!el) throw new Error(`missing button ${name}`)
  return el
}

beforeEach(() => {
  localStorage.clear()
  pinia = createPinia()
  setActivePinia(pinia)
  openTab()
  const settings = useSettingsStore()
  settings.exportPdfPageSize = 'A4'
  settings.exportPdfOrientation = 'portrait'
  settings.exportMarginMm = 20
  settings.exportIncludeFrontmatter = true

  mocks.createPdfBytes.mockReset().mockResolvedValue(new Uint8Array([1, 2, 3]))
  mocks.savePdfToVault.mockReset().mockResolvedValue('/vault/notes/alpha.pdf')
  mocks.printPdfBytes.mockReset().mockResolvedValue({ job_id: 'Office-1', message: '' })
  mocks.renderDocumentAsync.mockReset().mockResolvedValue('<p>Hello</p>')
  mocks.prepareSource.mockReset().mockImplementation((source: string) => source)
  mocks.toRenderOptions.mockReset().mockReturnValue({})
  mocks.flushEdits.mockReset().mockResolvedValue(undefined)
  mocks.saveFileDialog.mockReset().mockResolvedValue(null)
  mocks.read.mockReset().mockResolvedValue('')
  mocks.announce.mockReset()
  mocks.notifyError.mockReset()
  mocks.openPdf.mockReset().mockRejectedValue(new Error('viewer not exercised here'))

  createObjectURL.mockClear()
  revokeObjectURL.mockClear()
  Object.defineProperty(URL, 'createObjectURL', {
    configurable: true,
    writable: true,
    value: createObjectURL,
  })
  Object.defineProperty(URL, 'revokeObjectURL', {
    configurable: true,
    writable: true,
    value: revokeObjectURL,
  })
  closed = 0
  mounted = []
})

afterEach(async () => {
  mounted.forEach((app) => app.unmount())
  mounted = []
  await flush()
  document.body.innerHTML = ''
})

describe('ExportPdfPreviewDialog', () => {
  it('renders the note to PDF bytes on open and shows the result in the viewer', async () => {
    mount()
    await flush()

    expect(mocks.flushEdits).toHaveBeenCalledTimes(1)
    expect(mocks.renderDocumentAsync).toHaveBeenCalledTimes(1)
    expect(mocks.createPdfBytes).toHaveBeenCalledWith('<p>Hello</p>', {
      pageSize: 'A4',
      orientation: 'portrait',
      marginMm: 20,
      title: 'alpha',
    })
    expect(query('[data-test="export-pdf-dialog"]')).toBeTruthy()
    expect(query('[data-test="pdf-viewport"]')).toBeTruthy()
    expect(createObjectURL).toHaveBeenCalledTimes(1)
    expect(button('pdf-save').disabled).toBe(false)
    expect(button('pdf-print').disabled).toBe(false)
  })

  it('lays out the note a card menu opened, not the active tab', async () => {
    mocks.read.mockResolvedValue('# Delta body\n')
    useExportPreviewStore().openFor('/vault/deep/delta.md')
    mount()
    await flush()

    // The target is not open as a tab, so its file is read...
    expect(mocks.read).toHaveBeenCalledWith('/vault', '/vault/deep/delta.md')
    // ...and the active note's text never reaches the renderer.
    expect(mocks.prepareSource).toHaveBeenCalledWith('# Delta body\n', true)
    expect(mocks.prepareSource).not.toHaveBeenCalledWith('# Alpha', true)
    expect(mocks.createPdfBytes).toHaveBeenCalledWith(
      '<p>Hello</p>',
      expect.objectContaining({
        title: 'delta',
      }),
    )
  })

  it('offers the target note’s own name when saving', async () => {
    mocks.read.mockResolvedValue('# Delta body\n')
    mocks.saveFileDialog.mockResolvedValue('/vault/deep/delta.pdf')
    useExportPreviewStore().openFor('/vault/deep/delta.md')
    mount()
    await flush()

    button('pdf-save').click()
    await flush()

    expect(mocks.saveFileDialog).toHaveBeenCalledWith('delta.pdf', '/vault')
    expect(mocks.savePdfToVault).toHaveBeenCalledWith(
      '/vault',
      '/vault/deep/delta.pdf',
      new Uint8Array([1, 2, 3]),
    )
  })

  it('regenerates once after the debounce when the paper changes', async () => {
    mount()
    await flush()
    expect(mocks.createPdfBytes).toHaveBeenCalledTimes(1)

    const trigger = document.getElementById('export-pdf-page-size') as HTMLButtonElement | null
    expect(trigger).toBeTruthy()
    trigger?.click()
    await nextTick()
    const option = document.querySelector<HTMLButtonElement>('[data-value="A3"]')
    expect(option).toBeTruthy()
    option?.click()

    // The control write is immediate; the render is not.
    expect(mocks.createPdfBytes).toHaveBeenCalledTimes(1)
    await new Promise((resolve) => setTimeout(resolve, 100))
    expect(mocks.createPdfBytes).toHaveBeenCalledTimes(1)
    await new Promise((resolve) => setTimeout(resolve, 220))
    await flush()

    expect(mocks.createPdfBytes).toHaveBeenCalledTimes(2)
    expect(mocks.createPdfBytes.mock.calls[1]?.[1]).toMatchObject({ pageSize: 'A3' })
  })

  it('ignores an earlier render that finishes after a newer one', async () => {
    let finishFirst!: (bytes: Uint8Array) => void
    mocks.createPdfBytes.mockImplementationOnce(
      () =>
        new Promise<Uint8Array>((resolve) => {
          finishFirst = resolve
        }),
    )
    mount()
    await flush()
    expect(mocks.createPdfBytes).toHaveBeenCalledTimes(1)

    const trigger = document.getElementById('export-pdf-page-size') as HTMLButtonElement | null
    trigger?.click()
    await nextTick()
    document.querySelector<HTMLButtonElement>('[data-value="A3"]')?.click()
    await new Promise((resolve) => setTimeout(resolve, 280))
    await flush()
    expect(mocks.createPdfBytes).toHaveBeenCalledTimes(2)
    expect(createObjectURL).toHaveBeenCalledTimes(1)

    // The first layout resolves late; it must not replace the newer bytes.
    finishFirst(new Uint8Array([9, 9, 9]))
    await flush()
    expect(createObjectURL).toHaveBeenCalledTimes(1)
    const blob = createObjectURL.mock.calls[0]?.[0] as Blob
    expect(Array.from(new Uint8Array(await blob.arrayBuffer()))).toEqual([1, 2, 3])
  })

  it('saves through the native dialog and the vault-confined command', async () => {
    mocks.saveFileDialog.mockResolvedValue('/vault/notes/alpha.pdf')
    mount()
    await flush()

    button('pdf-save').click()
    await flush()

    expect(mocks.saveFileDialog).toHaveBeenCalledWith('alpha.pdf', '/vault')
    expect(mocks.savePdfToVault).toHaveBeenCalledWith(
      '/vault',
      '/vault/notes/alpha.pdf',
      new Uint8Array([1, 2, 3]),
    )
    expect(mocks.announce).toHaveBeenCalledWith(
      t('settings.export.pdfSaved', {
        path: '/vault/notes/alpha.pdf',
      }),
    )
  })

  it('refuses to write a destination outside the vault before any work', async () => {
    mocks.saveFileDialog.mockResolvedValue('/tmp/alpha.pdf')
    mount()
    await flush()

    button('pdf-save').click()
    await flush()

    expect(mocks.savePdfToVault).not.toHaveBeenCalled()
    expect(mocks.notifyError).toHaveBeenCalledWith(t('error.exportOutsideVault'))
  })

  it('sends the same bytes to the printer', async () => {
    mount()
    await flush()

    button('pdf-print').click()
    await flush()

    expect(mocks.printPdfBytes).toHaveBeenCalledWith(new Uint8Array([1, 2, 3]))
    expect(mocks.announce).toHaveBeenCalledWith(
      t('settings.export.pdfPrintJob', { job: 'Office-1' }),
    )
  })

  it('shows the Korean glyph refusal as a readable message', async () => {
    mocks.createPdfBytes.mockRejectedValue(
      new mocks.PdfExportError('hangul-unsupported', 'no hangul font'),
    )
    mount()
    await flush()

    expect(query('[data-test="export-pdf-error"]')?.textContent).toContain(
      t('settings.export.pdfKoreanUnsupported'),
    )
    expect(button('pdf-save').disabled).toBe(true)
  })

  it('closes on the close button', async () => {
    mount()
    await flush()
    button('pdf-close').click()
    await nextTick()
    expect(closed).toBe(1)
  })
})
