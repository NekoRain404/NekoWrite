import { afterEach, describe, expect, it } from 'vitest'
import { createApp, type App } from 'vue'
import UnsupportedPreview from './UnsupportedPreview.vue'
import { t } from '../../../i18n'

const mounted: App[] = []

afterEach(() => {
  for (const app of mounted.splice(0)) app.unmount()
  document.body.innerHTML = ''
})

function mount(props: { name: string; path: string }): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(UnsupportedPreview, props)
  app.mount(host)
  mounted.push(app)
  return host
}

describe('UnsupportedPreview', () => {
  it('names the file and path and says what can be previewed instead', () => {
    const host = mount({ name: 'archive.zip', path: '/vault/archive.zip' })

    expect(host.textContent).toContain('archive.zip')
    expect(host.textContent).toContain('/vault/archive.zip')
    expect(host.textContent).toContain(t('preview.unsupportedTitle'))
    expect(host.textContent).toContain(t('preview.unsupportedHint'))
  })

  it('offers no action that would pretend the file can be opened', () => {
    const host = mount({ name: 'archive.zip', path: '/vault/archive.zip' })
    expect(host.querySelector('button, a, input')).toBeNull()
  })
})
