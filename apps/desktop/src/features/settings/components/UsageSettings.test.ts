import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App as VueApp } from 'vue'
import UsageSettings from './UsageSettings.vue'
import {
  clearAiUsage,
  recordAiUsage,
  resetAiUsageCacheForTests,
} from '../../../services/ai-usage'

let mounted: VueApp[] = []

function mount(): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(UsageSettings)
  app.mount(host)
  mounted.push(app)
  return host
}

describe('UsageSettings', () => {
  beforeEach(() => {
    localStorage.clear()
    resetAiUsageCacheForTests()
    clearAiUsage()
    document.body.innerHTML = ''
    mounted = []
  })

  afterEach(() => {
    mounted.forEach((app) => app.unmount())
    mounted = []
    document.body.innerHTML = ''
  })

  it('states the empty ledger instead of drawing a zero chart', async () => {
    const host = mount()
    await nextTick()
    expect(host.querySelector('[data-test="usage-empty"]')).not.toBeNull()
    expect(host.querySelector('[data-test="usage-models"]')).toBeNull()
  })

  it('shows totals, the curve and model shares after a request', async () => {
    recordAiUsage({
      provider: 'openai',
      model: 'gpt-test',
      promptTokens: 10,
      completionTokens: 5,
      totalTokens: 15,
    })
    const host = mount()
    await nextTick()
    expect(host.querySelector('[data-test="usage-summary"]')?.textContent).toContain('15')
    expect(host.querySelector('svg')).not.toBeNull()
    expect(host.querySelector('[data-test="usage-models"]')?.textContent).toContain('gpt-test')
    expect(host.textContent).toContain('100%')
  })

  it('asks once, then clears on the second click', async () => {
    recordAiUsage({
      provider: 'openai',
      model: 'gpt-test',
      promptTokens: 1,
      completionTokens: 1,
      totalTokens: 2,
    })
    const host = mount()
    await nextTick()
    const button = host.querySelector<HTMLButtonElement>('[data-test="usage-clear"]')!
    button.click()
    await nextTick()
    expect(host.querySelector('[data-test="usage-summary"]')).not.toBeNull()
    button.click()
    await nextTick()
    expect(host.querySelector('[data-test="usage-empty"]')).not.toBeNull()
  })
})
