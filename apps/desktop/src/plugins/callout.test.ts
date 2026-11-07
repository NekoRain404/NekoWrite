import { afterEach, describe, expect, it } from 'vitest'
import { createApp, type App } from 'vue'
import { Callout } from './callout'

let mounted: App[] = []
let host: HTMLElement | null = null

afterEach(() => {
  mounted.forEach((app) => app.unmount())
  mounted = []
  host?.remove()
  host = null
})

describe('Callout', () => {
  it('renders its MDX source as text, never as live markup', () => {
    host = document.createElement('div')
    document.body.appendChild(host)
    const app = createApp(Callout, {
      type: 'info',
      children: '<img src=x onerror="alert(1)"><form action="https://evil.example"></form>',
    })
    app.mount(host)
    mounted.push(app)

    const aside = host.querySelector('aside')
    expect(aside).not.toBeNull()
    expect(aside!.querySelector('img')).toBeNull()
    expect(aside!.querySelector('form')).toBeNull()
    expect(aside!.textContent).toContain('<img src=x onerror="alert(1)">')
  })
})
