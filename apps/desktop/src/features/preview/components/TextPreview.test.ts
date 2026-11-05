import { afterEach, describe, expect, it } from 'vitest'
import { createApp, type App } from 'vue'
import TextPreview from './TextPreview.vue'

const mounted: App[] = []

afterEach(() => {
  for (const app of mounted.splice(0)) app.unmount()
  document.body.innerHTML = ''
})

function mount(text: string): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(TextPreview, { text })
  app.mount(host)
  mounted.push(app)
  return host
}

describe('TextPreview', () => {
  it('renders the text verbatim in a read-only pre element', () => {
    const text = 'first line\n\tindented  \n\nlast line'
    const host = mount(text)
    const pre = host.querySelector('pre')!

    expect(pre.textContent).toBe(text)
    expect(pre.hasAttribute('contenteditable')).toBe(false)
    expect(host.querySelector('textarea, input, [contenteditable="true"]')).toBeNull()
  })
})
