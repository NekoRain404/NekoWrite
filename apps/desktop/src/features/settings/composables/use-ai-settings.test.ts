/**
 * The AI provider block's model.
 *
 * What matters here is the refetch rule: each provider has its own endpoint and
 * credentials, so the model list must not survive a provider switch. The panel
 * test only walks the rendered controls; the watch that does the clearing and
 * refetching is reachable from here.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App as VueApp } from 'vue'
import { createPinia, setActivePinia, type Pinia } from 'pinia'
import { useAiSettings, type AiSettingsModel } from './use-ai-settings'
import { useSettingsStore } from '../../../stores/settings'
import { useAiPermissionStore } from '../../../stores/ai-permission'
import { onNotify } from '../../../services/errors'

const mocks = vi.hoisted(() => ({ listModels: vi.fn() }))

vi.mock('../../../platform/runtime/gateway-runtime', () => ({
  getSharedGateways: () => ({
    ai: { listModels: mocks.listModels },
    keys: { storeAiKey: vi.fn(), loadAiKey: vi.fn().mockResolvedValue(null) },
    fs: {},
  }),
}))

let pinia: Pinia
let mounted: VueApp[] = []

function mountModel(): AiSettingsModel {
  let created: AiSettingsModel | null = null
  const app = createApp({
    setup() {
      created = useAiSettings()
      return () => null
    },
  })
  app.use(pinia)
  app.mount(document.createElement('div'))
  mounted.push(app)
  return created!
}

async function flush(): Promise<void> {
  await nextTick()
  await new Promise((r) => setTimeout(r, 0))
  await nextTick()
}

beforeEach(() => {
  localStorage.clear()
  pinia = createPinia()
  setActivePinia(pinia)
  mocks.listModels.mockReset().mockResolvedValue([])
  mounted = []
})

afterEach(() => {
  mounted.forEach((app) => app.unmount())
  mounted = []
})

describe('useAiSettings', () => {
  it('offers the Base URL for every provider', () => {
    const m = mountModel()
    const settings = useSettingsStore()

    // The fields were gated to `local`/`custom`/`deepseek`, which left the setup
    // this app is most often pointed at — an Anthropic-compatible proxy — with
    // no field to type its address into at all: it reached the backend only
    // once typed somewhere the UI never offered.
    for (const provider of ['openai', 'anthropic', 'gemini', 'grok', 'deepseek', 'local', 'custom']) {
      settings.provider = provider
      expect(m.showBaseUrl.value, `${provider} must offer its Base URL`).toBe(true)
    }
  })

  it('shows each provider its own Base URL, never another provider’s', () => {
    const m = mountModel()
    const settings = useSettingsStore()

    // `local` is the only provider whose address the app defaults, and the
    // default is a localhost address only a local model server can mean.
    settings.provider = 'local'
    expect(m.baseUrl.value).toBe('http://localhost:1234/v1')

    // Typed under `anthropic`, the proxy address belongs to `anthropic` alone.
    // Showing it under `openai` — or showing `openai` the localhost default the
    // shared field used to carry — would name an endpoint that provider's
    // requests never reach.
    settings.provider = 'anthropic'
    m.baseUrl.value = 'https://tokenflux.dev/anthropic/v1'
    settings.provider = 'openai'
    expect(m.baseUrl.value).toBe('')
    expect(m.baseUrl.value).not.toBe('http://localhost:1234/v1')
    settings.provider = 'anthropic'
    expect(m.baseUrl.value).toBe('https://tokenflux.dev/anthropic/v1')
    settings.provider = 'local'
    expect(m.baseUrl.value).toBe('http://localhost:1234/v1')
  })

  it('drops the stale model list and refetches when the provider changes', async () => {
    mountModel()
    const settings = useSettingsStore()
    settings.modelsCache = ['old-provider-model']
    mocks.listModels.mockResolvedValue(['fresh-model'])

    settings.provider = 'openai'
    await flush()

    // The switch is what matters: a cached list from the previous endpoint
    // would offer models this provider does not serve.
    expect(settings.modelsCache).toEqual(['fresh-model'])
    expect(mocks.listModels).toHaveBeenCalledTimes(1)
  })

  it('fetches for the provider the user switched TO, and never leaves the old provider’s list on screen', async () => {
    // Switching provider and then picking a model is the ordinary path through
    // this screen. The refresh the switch starts used to be dropped whenever one
    // was already running, so the FIRST request's models landed in a cache that
    // now belonged to the second provider: the field offered anthropic's model
    // ids while every request went to gemini, and the user picked one of them.
    const m = mountModel()
    const settings = useSettingsStore()
    let releaseFirst: () => void = () => undefined
    const first = new Promise<string[]>((resolve) => {
      releaseFirst = () => resolve(['claude-3-5-sonnet'])
    })
    mocks.listModels.mockImplementationOnce(() => first)
    mocks.listModels.mockResolvedValue(['gemini-2.0-flash'])

    settings.provider = 'anthropic'
    await flush()
    settings.provider = 'gemini'
    await flush()
    // The first endpoint answers only now, after the app has moved on.
    releaseFirst()
    await flush()

    expect(mocks.listModels).toHaveBeenCalledTimes(2)
    expect(m.modelOptions.value).toContain('gemini-2.0-flash')
    expect(m.modelOptions.value).not.toContain('claude-3-5-sonnet')
    expect(settings.modelsCache).not.toContain('claude-3-5-sonnet')
    // ...and the field is not left waiting behind a request that already ended.
    expect(m.modelLoading.value).toBe(false)
  })

  it('exposes the stored-key fact from the store, never re-derived off the field', () => {
    const m = mountModel()
    const settings = useSettingsStore()

    // The field is empty BY DESIGN for a configured provider (the mask must
    // never ride back as a credential after a load), so "is a key stored"
    // cannot be read off it. The fact is the store's keyConfigured, which
    // loadKey/saveKey publish — and the composable's job is to hand it through.
    settings.apiKey = ''
    settings.keyConfigured = true
    expect(m.keyConfigured.value).toBe(true)

    settings.keyConfigured = false
    expect(m.keyConfigured.value).toBe(false)
  })

  it('keeps the configured model selectable even when the provider does not list it', () => {
    const m = mountModel()
    const settings = useSettingsStore()
    settings.modelsCache = ['a', 'b']
    settings.model = 'hand-typed'

    expect(m.modelOptions.value).toEqual(['hand-typed', 'a', 'b'])

    settings.model = 'a'
    expect(m.modelOptions.value).toEqual(['a', 'b'])
  })

  it('reports a failed model list instead of leaving the button spinning', async () => {
    const m = mountModel()
    const messages: string[] = []
    const off = onNotify((msg) => messages.push(msg))
    mocks.listModels.mockRejectedValue(new Error('connection refused'))

    await m.refreshModels()
    off()

    expect(messages).toHaveLength(1)
    expect(m.modelLoading.value).toBe(false)
  })

  it('hands the provider failure to the toast verbatim', async () => {
    // `ai_list_models` rejects with the Rust `Err(String)` itself — a plain
    // string, not an `Error` — and that string IS the diagnosis: the URL that
    // was asked, and what came back. Dropping or re-wrapping it puts the user
    // back where this report started, reading a serde offset ("expected value
    // at line 1 column 1") that names neither the URL nor the body.
    const m = mountModel()
    const messages: string[] = []
    const off = onNotify((msg) => messages.push(msg))
    const detail =
      '模型列表响应解析失败：https://tokenflux.dev/anthropic/v1/models 返回了网页而不是 JSON' +
      '（HTTP 200，text/html）。响应开头：<!doctype html><html lang="en">'
    mocks.listModels.mockRejectedValue(detail)

    await m.refreshModels()
    off()

    expect(messages).toHaveLength(1)
    expect(messages[0]).toContain(detail)
    expect(messages[0]).toContain('tokenflux.dev/anthropic/v1/models')
    expect(messages[0]).toContain('<!doctype html>')
    expect(messages[0]).not.toContain('[object Object]')
  })

  it('takes the reason out of a structured rejection instead of stringifying it', async () => {
    // A structured `Err` (a shape with a `message`) is what a `String(e)` would
    // flatten to `[object Object]`, erasing the only sentence that says what to
    // change.
    const m = mountModel()
    const messages: string[] = []
    const off = onNotify((msg) => messages.push(msg))
    mocks.listModels.mockRejectedValue({
      message: '缺少 API Key：https://tokenflux.dev/v1/models 返回 401',
    })

    await m.refreshModels()
    off()

    expect(messages).toHaveLength(1)
    expect(messages[0]).toContain('https://tokenflux.dev/v1/models')
    expect(messages[0]).not.toContain('[object Object]')
  })

  it('ignores a second refresh while one is in flight', async () => {
    const m = mountModel()
    let release: () => void = () => undefined
    mocks.listModels.mockImplementation(() => new Promise<void>((resolve) => { release = resolve }))

    const first = m.refreshModels()
    const second = m.refreshModels()
    release()
    await first
    await second

    expect(mocks.listModels).toHaveBeenCalledTimes(1)
  })

  it('sends nothing when the refresh button is pressed with AI switched off', async () => {
    // 刷新模型列表 is a user gesture that used to reach `ai_list_models`
    // regardless of the master switch: the request would leave with the stored
    // key attached (Rust backfills it) while the module that owns the switch
    // promises that nothing leaves at all.
    const m = mountModel()
    useAiPermissionStore().setEnabled(false)

    await m.refreshModels()

    expect(mocks.listModels).not.toHaveBeenCalled()
    // The button finishes rather than spinning over a request it never sent.
    expect(m.modelLoading.value).toBe(false)
  })

  it('sends nothing when the provider changes with AI switched off', async () => {
    // The watcher is the second way in, and it is not a button: choosing a
    // provider with AI off must clear the stale list without asking the new
    // endpoint for one.
    const m = mountModel()
    const settings = useSettingsStore()
    settings.modelsCache = ['old-provider-model']
    useAiPermissionStore().setEnabled(false)

    settings.provider = 'openai'
    await flush()

    expect(mocks.listModels).not.toHaveBeenCalled()
    expect(settings.modelsCache).toEqual([])
    expect(m.modelLoading.value).toBe(false)
  })

  it('still refreshes and still follows a provider switch with AI switched on', async () => {
    // The paired half of the two cases above: with the switch on — the
    // default, and what a build predating it reads back — the button and the
    // watcher behave exactly as they did.
    const m = mountModel()
    const settings = useSettingsStore()
    mocks.listModels.mockResolvedValue(['gpt-4o'])

    await m.refreshModels()
    settings.provider = 'openai'
    await flush()

    expect(mocks.listModels).toHaveBeenCalledTimes(2)
    expect(settings.modelsCache).toEqual(['gpt-4o'])
  })

  it('writes provider settings through to the store', () => {
    const m = mountModel()
    const settings = useSettingsStore()

    m.provider.value = 'anthropic'
    m.model.value = 'claude'
    m.apiKey.value = 'sk-test'
    m.contextChars.value = 9000

    expect(settings.provider).toBe('anthropic')
    expect(settings.model).toBe('claude')
    expect(settings.apiKey).toBe('sk-test')
    expect(settings.contextChars).toBe(9000)
  })

  it('shows the models-URL override of the provider on screen, and writes it back', () => {
    const m = mountModel()
    const settings = useSettingsStore()

    settings.provider = 'custom'
    m.modelsUrl.value = 'http://localhost:1234/v1/models'
    expect(settings.modelsUrl).toBe('http://localhost:1234/v1/models')

    // The field follows the provider: switching away shows that provider's own
    // (empty) override rather than the one just typed.
    settings.provider = 'deepseek'
    expect(m.modelsUrl.value).toBe('')
    settings.provider = 'custom'
    expect(m.modelsUrl.value).toBe('http://localhost:1234/v1/models')
  })
})
