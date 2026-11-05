import { afterEach, describe, expect, it } from 'vitest'
import { createApp, type App } from 'vue'
import HtmlPreview from './HtmlPreview.vue'
import { t } from '../../../i18n'

const mounted: App[] = []

afterEach(() => {
  for (const app of mounted.splice(0)) app.unmount()
  document.body.innerHTML = ''
})

function mount(html: string): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(HtmlPreview, { html })
  app.mount(host)
  mounted.push(app)
  return host
}

describe('HtmlPreview', () => {
  it('renders the markup in a fully sandboxed iframe, never in the app DOM', () => {
    const html = '<h1>Hello</h1><script>window.top.close()</script>'
    const host = mount(html)
    const frame = host.querySelector('iframe')!

    expect(frame.getAttribute('srcdoc')).toBe(html)
    // The empty value is the strongest sandbox: no scripts, same-origin,
    // forms, popups, navigation or downloads.
    expect(frame.getAttribute('sandbox')).toBe('')
    expect(frame.getAttribute('referrerpolicy')).toBe('no-referrer')
    expect(frame.getAttribute('title')).toBe(t('preview.title'))
    expect(host.querySelector('h1')).toBeNull()
  })

  it('explains the sandbox above the frame', () => {
    const host = mount('<p>hi</p>')
    expect(host.textContent).toContain(t('preview.htmlSandbox'))
  })
})
