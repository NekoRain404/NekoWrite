/**
 * The AI subject of the settings store: which provider is being talked to, the
 * endpoint and credential for it, and the shape of the request `config()`
 * builds from them.
 *
 * This slice owns all of it end to end — the `LS_*` keys and their defaults, the
 * readers, the reactive state, the watchers that persist it, and the request
 * itself. Nothing here reads another slice's settings, and no other slice reads
 * these. The chat's content policy (the note-context budget, the prompt shelf)
 * is deliberately *not* here: `config()` reads neither, and they are what
 * `stores/settings-chat.ts` exists for.
 *
 * `createAiSettings()` is invoked by the store in `stores/settings.ts`, which is
 * the public API; import this module only to reach a constant or a type.
 */

import { computed, ref, watch } from 'vue'
import { getSharedGateways } from '../platform/runtime/gateway-runtime'
import { aiDisabled, announceBlock } from '../features/ai/services/ai-gate'
import { persistence } from '../services/persistence'
import {
  readBaseUrls,
  readModelsUrls,
  scopedUrl,
  writeBaseUrls,
  writeModelsUrls,
} from './provider-urls'
import { readBool, readEnum, readLs, readNumber } from './settings-persist'

export interface AIConfig {
  provider: string
  model: string
  base_url?: string
  /**
   * The exact URL the model list is fetched from, used verbatim when set.
   *
   * Absent, the endpoint is derived from `base_url` by the provider's own
   * convention (Rust's `models_endpoint`: `/v1/models` for anthropic,
   * `/v1beta/models` for gemini, `/models` otherwise). A provider serving its
   * list anywhere else — a gateway whose derived path answers 200 with a web
   * page — was otherwise unreachable from this UI.
   */
  models_url?: string
  api_key?: string
  temperature?: number
  max_tokens?: number
  system_prompt?: string
  /**
   * How much the model may think before answering. The ladder is the one the
   * OpenAI-compatible reasoning endpoints accept; the server rejects anything
   * else with a 400 (verified against the live endpoint: "ultra" and an
   * uppercase "HIGH" both fail), so an unknown value is dropped here rather
   * than forwarded.
   */
  reasoning_effort?: string
  // Allow a private/loopback base_url (e.g. a local model server). On by
  // default because the app is local-model-first (the default base_url is
  // localhost); disable it for strict SSRF protection when pointing at a
  // public endpoint.
  allow_private?: boolean
}

const LS_PROVIDER = 'nekowite.ai.provider'
const LS_MODEL = 'nekowite.ai.model'
// Per-provider models, so switching provider does not send the previous
// provider's model id to the new endpoint (a 404 at best). The scalar above is
// still written and still read, for installs that predate this map.
const LS_MODELS = 'nekowite.ai.models'
const LS_TEMPERATURE = 'nekowite.ai.temperature'
const LS_MAX_TOKENS = 'nekowite.ai.maxTokens'
const LS_SYSTEM_PROMPT = 'nekowite.ai.systemPrompt'
const LS_SYSTEM_PROMPT_ON = 'nekowite.ai.systemPromptOn'
const LS_ALLOW_PRIVATE = 'nekowite.ai.allowPrivate'
const LS_REASONING_EFFORT = 'nekowite.ai.reasoningEffort'
// The Rust backend returns this fixed placeholder instead of the raw API key (the
// key never leaves the vault store to the window). Must match the Rust constant.
const AI_KEY_MASKED = '••••••••'

/**
 * The thinking-depth ladder, shared by the store and the settings panel.
 *
 * Measured against the live endpoint with a reasoning-heavy prompt: 'none'
 * produced no reasoning at all, 'minimal' a short trace, and the higher rungs
 * progressively more. '' means "do not send the field", which leaves the
 * provider's own default in place.
 */
export const REASONING_EFFORTS = ['', 'none', 'minimal', 'low', 'medium', 'high', 'xhigh'] as const
export type ReasoningEffort = (typeof REASONING_EFFORTS)[number]

/**
 * The same ladder with the i18n key for each rung.
 *
 * Shared by the settings panel and the chat panel's quick control, so the two
 * cannot drift apart - the labels live here as keys only, because the store must
 * not depend on the translation layer.
 */
export const EFFORT_OPTIONS: readonly { value: ReasoningEffort; labelKey: string }[] = [
  { value: '', labelKey: 'aiSettings.effortDefault' },
  { value: 'none', labelKey: 'aiSettings.effortNone' },
  { value: 'minimal', labelKey: 'aiSettings.effortMinimal' },
  { value: 'low', labelKey: 'aiSettings.effortLow' },
  { value: 'medium', labelKey: 'aiSettings.effortMedium' },
  { value: 'high', labelKey: 'aiSettings.effortHigh' },
  { value: 'xhigh', labelKey: 'aiSettings.effortXhigh' },
]

/** Every provider's model, with the legacy single scalar attributed to the
 *  provider that was selected when it was stored. */
function readModelsByProvider(active: string): Record<string, string> {
  const stored: Record<string, string> = {}
  try {
    const parsed: unknown = JSON.parse(persistence.get(LS_MODELS) || '{}')
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
      for (const [provider, model] of Object.entries(parsed as Record<string, unknown>)) {
        if (typeof model === 'string' && model) stored[provider] = model
      }
    }
  } catch {
    // A hand-edited or truncated key reads as "no per-provider models yet".
  }
  return { [active]: readLs(LS_MODEL, 'qwen2.5-coder:3b'), ...stored }
}

export function createAiSettings() {
  // provider/model persist across sessions (only the API key lives in the
  // stronghold vault), so the configured model is not lost on relaunch.
  const provider = ref(readLs(LS_PROVIDER, 'local'))
  const models = ref<Record<string, string>>(readModelsByProvider(provider.value))
  /** The model of the provider selected RIGHT NOW. A model id is not portable
   *  across providers: the field used to be one shared scalar, so switching
   *  from a local model to OpenAI sent `qwen…` to OpenAI and every request
   *  failed. The map keeps each provider's own choice, and a provider the user
   *  has never configured starts empty for them to pick. */
  const model = computed<string>({
    get: () => models.value[provider.value] ?? '',
    set: (m) => {
      const next = { ...models.value }
      if (m.trim()) next[provider.value] = m
      else delete next[provider.value]
      models.value = next
    },
  })
  // The endpoint fields are stored per provider. `readBaseUrls` also folds the
  // legacy single scalar into the provider it could have meant; the two maps
  // are written back by the watchers below.
  const baseUrls = ref<Record<string, string>>(readBaseUrls(provider.value))
  const baseUrl = scopedUrl(baseUrls, provider)
  const modelsUrls = ref<Record<string, string>>(readModelsUrls())
  const apiKey = ref('')
  /**
   * Whether a credential is *stored* for the current provider — the vault's
   * answer to `loadKey()`, published as state of its own.
   *
   * It cannot be read off `apiKey`, and that is the whole point of it existing.
   * The field is deliberately emptied when a stored key arrives (see `loadKey`:
   * the mask must never be sent back as a credential), so after every restart
   * and every provider switch it is empty for a provider that is perfectly
   * configured. "Has the user typed a key" and "is one in the vault" are two
   * questions, and this is the only place the second is answered.
   */
  const keyConfigured = ref(false)
  const modelsCache = ref<string[]>([])
  // AI tuning knobs persist per-session like provider/model/baseUrl. The
  // system prompt is empty by default so existing installs see no behaviour
  // change until they opt in.
  const temperature = ref<number>(readNumber(LS_TEMPERATURE, 0.7))
  const maxTokens = ref<number>(readNumber(LS_MAX_TOKENS, 1024))
  const systemPrompt = ref(readLs(LS_SYSTEM_PROMPT, ''))
  const systemPromptOn = ref(persistence.get(LS_SYSTEM_PROMPT_ON) === 'true')
  /**
   * Whether this app may send an AI request to a loopback or private address.
   *
   * **Off unless the user turned it on**, and it used to be on. The field is not a preference about
   * convenience: it is carried in every request payload, and the Rust side reads it as the licence to
   * skip the private-range check *and* to skip resolving the host at all (`providers/ai/url_policy.rs`
   * — the second half was the defect: an opted-in name was never pinned, so reqwest resolved it a
   * second time and a TTL-0 record could answer a public address to the check and a loopback one to
   * the connection). Defaulting it on therefore shipped the app with its own guard off, for every
   * install that never touched the switch.
   *
   * The cost is real and is stated rather than hidden: an existing install pointed at Ollama or LM
   * Studio stops reaching it until this is switched on, and the refusal says so in the provider's own
   * words ("请在设置中开启「允许本地/内网地址」后再试") rather than failing as a transport error. That
   * is the trade this makes: a local model server is a deliberate setup, and the guard protects every
   * user who has not made it.
   */
  const allowPrivate = ref<boolean>(readBool(LS_ALLOW_PRIVATE, false))
  // Empty by default: an existing install keeps sending exactly the request it
  // sent before, and only an explicit choice changes the payload.
  const reasoningEffort = ref<ReasoningEffort>(
    readEnum(LS_REASONING_EFFORT, REASONING_EFFORTS, ''),
  )
  /** The models-URL override of the provider selected RIGHT NOW — a view onto
   *  `modelsUrls`, so the field is a plain two-way binding while the value
   *  stays scoped to one provider. */
  const modelsUrl = scopedUrl(modelsUrls, provider)

  watch(provider, (p) => {
    persistence.set(LS_PROVIDER, p)
    // The key is stored per provider; reload it whenever the provider changes
    // so the next completion uses the right credential.
    void loadKey().catch(() => {
      // vault init errors surface via the settings panel; a reload on switch
      // should not reject the watcher
    })
  })
  watch(model, (m) => persistence.set(LS_MODEL, m))
  watch(models, (map) => persistence.set(LS_MODELS, JSON.stringify(map)), { deep: true })
  watch(baseUrls, (urls) => writeBaseUrls(urls), { deep: true })
  watch(modelsUrls, (urls) => writeModelsUrls(urls), { deep: true })
  watch(temperature, (v) => persistence.set(LS_TEMPERATURE, String(v)))
  watch(maxTokens, (v) => persistence.set(LS_MAX_TOKENS, String(v)))
  watch(systemPrompt, (v) => persistence.set(LS_SYSTEM_PROMPT, v))
  watch(systemPromptOn, (v) => persistence.set(LS_SYSTEM_PROMPT_ON, String(v)))
  watch(allowPrivate, (v) => persistence.set(LS_ALLOW_PRIVATE, String(v)))
  watch(reasoningEffort, (v) => persistence.set(LS_REASONING_EFFORT, v))

  async function saveKey(): Promise<void> {
    // Both are read before the await: the write is about the key and the
    // provider the button was pressed for, and the user can change either while
    // it is in flight.
    const askedFor = provider.value
    const key = apiKey.value
    // The address this key is being saved FOR, read from the same scoped view the request will use
    // (`baseUrl` is `baseUrls[provider]`), and read here for the reason above: the binding the
    // backend enforces is between this credential and this endpoint, so a provider switch mid-save
    // must not move the address either. Empty means "the provider's own default", which clears any
    // address recorded earlier.
    const endpoint = baseUrl.value.trim()
    await getSharedGateways().keys.storeAiKey(askedFor, key, endpoint)
    // The save settles the vault's answer for this provider, and it is the
    // answer the field states: what was just stored. An answer about the
    // provider the user has since left is not this provider's (the switch
    // started its own load, which owns the flag from here).
    if (provider.value !== askedFor) return
    keyConfigured.value = key.trim().length > 0
  }

  async function loadKey(): Promise<void> {
    // The answer is evidence about the question that was asked, and two things
    // can have moved on by the time it lands: the provider (a switch starts its
    // own load, and the one the user left can resolve last) and the field
    // itself (the user is typing a key into it, via `v-model`). Writing on
    // arrival alone therefore cleared the field the user was filling in — and a
    // cleared field is also what `saveKey()` would then store.
    const askedFor = provider.value
    const before = apiKey.value
    const stored = await getSharedGateways().keys.loadAiKey(askedFor)
    if (provider.value !== askedFor || apiKey.value !== before) return
    // "A key is stored for this provider" is answered right here — the mask IS
    // that answer — and it is also the one fact the blanking below throws away.
    // Publish it before the field overwrites the evidence: `isAiConfigured`
    // reads it from state instead of trying to read it off an emptied field.
    // A blank or absent value is not a credential, so it is not a yes.
    keyConfigured.value = stored !== null && stored !== ''
    // The backend never returns the raw key to the window — only a fixed mask
    // when a key is configured (and null when not). Never treat the mask as a
    // real key: feed an empty value into the live state so config() does not
    // send it back, and so the settings field stays empty until the user types
    // a new key. The Rust side backfills the real key from the vault for AI calls.
    apiKey.value = stored && stored !== AI_KEY_MASKED ? stored : ''
  }

  function config(): AIConfig {
    const cfg: AIConfig = { provider: provider.value, model: model.value }
    // A typed Base URL reaches EVERY provider, not only the local ones. It used
    // to be forwarded for `local`/`custom`/`deepseek` alone, which silently
    // dropped the address for `anthropic`, `gemini` and `openai`: the settings
    // page renders the field for all of them, so the visible effect was an
    // Anthropic-compatible proxy being ignored and the request going to
    // api.anthropic.com carrying the proxy's key — a 401, and no model list.
    // The Rust side defaults per provider when `base_url` is absent
    // (`default_base_url`), so passing it through is the whole fix.
    //
    // No gate here any more: the field is stored per provider, so what it
    // holds for this provider is what this provider's request carries. The
    // exception for the field's own default existed only while that default was
    // shared, and keeping it would put the panel and the request back in
    // disagreement — the field showing an address the request dropped.
    const typed = baseUrl.value.trim()
    if (typed) cfg.base_url = typed
    // The override is the one endpoint field that is NOT shared: it is looked
    // up under the current provider, so another provider's models URL cannot
    // ride along on a request that was never meant for it. Empty omits the
    // field, leaving the backend to derive the endpoint.
    const modelsOverride = (modelsUrls.value[provider.value] ?? '').trim()
    if (modelsOverride) cfg.models_url = modelsOverride
    if (apiKey.value) cfg.api_key = apiKey.value
    cfg.temperature = temperature.value
    cfg.max_tokens = maxTokens.value
    if (systemPromptOn.value && systemPrompt.value.trim()) {
      cfg.system_prompt = systemPrompt.value.trim()
    }
    cfg.allow_private = allowPrivate.value
    if (reasoningEffort.value) cfg.reasoning_effort = reasoningEffort.value
    return cfg
  }

  /**
   * Fetch the current provider's model list — unless the user switched AI off.
   *
   * The master switch is `ai-gate.ts`'s rule: with it off, no request may leave
   * the app. This is the deepest point BOTH settings-page gestures pass through
   * — `useAiSettings().refreshModels` backs the 刷新模型列表 button, and the
   * watcher on the provider dropdown calls that same function — and it was the
   * one request path that never asked the gate. The request was not harmless:
   * the Rust command backfills a missing key from the vault for the provider it
   * names, so it left carrying a real credential while the switch promised
   * nothing would leave at all.
   *
   * `announceBlock` is the report `ai-ghost.ts` gives a blocked request — the
   * house wording for "switched off", said once per switch change rather than
   * per press. The alternative, a silent empty return, is the failure this path
   * is already known for: the refresh finishes, nothing is fetched, and nothing
   * says why.
   */
  async function listModels(): Promise<void> {
    if (aiDisabled()) {
      announceBlock('disabled')
      return
    }
    modelsCache.value = await getSharedGateways().ai.listModels(config())
  }

  function clearModelsCache(): void {
    modelsCache.value = []
  }

  return {
    provider,
    model,
    baseUrl,
    modelsUrl,
    apiKey,
    keyConfigured,
    temperature,
    maxTokens,
    systemPrompt,
    systemPromptOn,
    allowPrivate,
    reasoningEffort,
    modelsCache,
    saveKey,
    loadKey,
    config,
    listModels,
    clearModelsCache,
  }
}
