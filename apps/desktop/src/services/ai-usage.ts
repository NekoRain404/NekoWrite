/**
 * The local token ledger.
 *
 * Every AI completion in this app is started by one function
 * (`features/ai/services/ai-chat.ts`'s `startChatCompletion`), and the provider's
 * counts arrive on the same `ai-done` event that completes the answer. That is
 * the one place a request can be counted without guessing, so this module is
 * deliberately narrow: `recordAiUsage` is fed by that function, and the settings
 * page reads aggregates back out.
 *
 * The ledger stores **per-day, per-provider, per-model totals only** — never a
 * prompt, an answer, an attachment or a key. A provider that reports no usage is
 * counted as an `unknown` request instead of as zero tokens: "we do not know" is
 * a fact worth showing, and a fabricated zero would make a month of missing
 * accounting look like a free month.
 *
 * Persistence is the shared versioned domain store. A corrupt blob falls back to
 * an empty ledger rather than throwing; the next completion starts a new one.
 */
import { createDomainPersister, persistence } from './persistence'

/** How many calendar days are kept. Enough for a year of trends; small enough
 *  that the localStorage value cannot grow without bound. */
export const AI_USAGE_MAX_DAYS = 365

/**
 * Token accounting a provider reported for one completion.
 *
 * Every field is `null` when that provider does not report it: Anthropic has no
 * total, OpenAI-compatible endpoints only send the object on the LAST chunk of
 * a stream (and only when the request asked for it), Gemini sends all three. A
 * consumer must render a missing count as unknown, never as 0; a completion the
 * provider never accounted for at all is `null` as a whole.
 */
export interface AiTokenUsage {
  promptTokens: number | null
  completionTokens: number | null
  totalTokens: number | null
}

/** One reported count, or `null`. Anything that is not a finite, non-negative
 *  number was measured by nobody, so it must not become a displayed number. */
function tokenCount(raw: unknown): number | null {
  if (typeof raw !== 'number' || !Number.isFinite(raw) || raw < 0) return null
  return Math.floor(raw)
}

/** Normalise the backend's `ai-done` usage object; `null` when nothing was
 *  reported. The one parser both AI paths share, so a new provider field cannot
 *  reach one ledger and not the other. */
export function parseAiTokenUsage(raw: unknown): AiTokenUsage | null {
  if (raw === null || typeof raw !== 'object') return null
  const value = raw as Record<string, unknown>
  const usage: AiTokenUsage = {
    promptTokens: tokenCount(value['prompt_tokens']),
    completionTokens: tokenCount(value['completion_tokens']),
    totalTokens: tokenCount(value['total_tokens']),
  }
  if (usage.promptTokens === null && usage.completionTokens === null && usage.totalTokens === null) {
    return null
  }
  return usage
}

export interface AiUsageTotals {
  requests: number
  prompt: number
  completion: number
  total: number
  /** Requests whose provider reported no usable usage at all. */
  unknown: number
}

export interface AiUsageDay extends AiUsageTotals {
  /** provider -> model -> totals. Empty provider/model are stored as `unknown`. */
  models: Record<string, Record<string, AiUsageTotals>>
}

type Ledger = Record<string, AiUsageDay>

export interface AiUsageRecord {
  provider: string
  model: string
  promptTokens: number | null
  completionTokens: number | null
  totalTokens: number | null
  /** Epoch milliseconds; defaults to now. Included so a test can place a
   *  request on a specific day instead of waiting for midnight. */
  at?: number
}

export interface AiUsageModelShare extends AiUsageTotals {
  provider: string
  model: string
  /** Share of the window's total tokens, 0–1. Zero when the window has none. */
  share: number
}

export interface AiUsageTrendPoint {
  /** Local YYYY-MM-DD. */
  date: string
  requests: number
  total: number
}

export interface AiUsageSnapshot {
  allTime: AiUsageTotals
  /** The last `windowDays` local days, oldest first, zero-filled. */
  trend: AiUsageTrendPoint[]
  /** Provider/model rows over the same window, largest token total first. */
  models: AiUsageModelShare[]
  /** How many of `allTime.requests` had no reported usage. */
  unknownRequests: number
  windowDays: number
  hasData: boolean
}

const KEY = 'nekowite.ai-usage'

function emptyTotals(): AiUsageTotals {
  return { requests: 0, prompt: 0, completion: 0, total: 0, unknown: 0 }
}

function finiteOrZero(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) && value > 0 ? Math.floor(value) : 0
}

function parseTotals(value: unknown): AiUsageTotals | null {
  if (!value || typeof value !== 'object') return null
  const raw = value as Record<string, unknown>
  const requests = finiteOrZero(raw.requests)
  if (requests === 0) return null
  return {
    requests,
    prompt: finiteOrZero(raw.prompt),
    completion: finiteOrZero(raw.completion),
    total: finiteOrZero(raw.total),
    unknown: finiteOrZero(raw.unknown),
  }
}

function parseLedger(raw: string): Ledger | null {
  const value: unknown = JSON.parse(raw)
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null
  const out: Ledger = {}
  for (const [day, entry] of Object.entries(value as Record<string, unknown>)) {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(day) || !entry || typeof entry !== 'object') continue
    const rawEntry = entry as Record<string, unknown>
    const totals = parseTotals(rawEntry)
    if (!totals) continue
    const models: Record<string, Record<string, AiUsageTotals>> = {}
    if (rawEntry.models && typeof rawEntry.models === 'object') {
      for (const [provider, byModel] of Object.entries(rawEntry.models as Record<string, unknown>)) {
        if (!byModel || typeof byModel !== 'object') continue
        for (const [model, modelTotals] of Object.entries(byModel as Record<string, unknown>)) {
          const parsed = parseTotals(modelTotals)
          if (!parsed) continue
          models[provider] ??= {}
          models[provider][model] = parsed
        }
      }
    }
    out[day] = { ...totals, models }
  }
  return out
}

const persister = createDomainPersister<Ledger>(persistence, {
  key: KEY,
  version: 1,
  defaults: () => ({}),
  parse: parseLedger,
  serialize: (value) => JSON.stringify(value),
})

let cache: Ledger | null = null
const listeners = new Set<() => void>()

function ledger(): Ledger {
  cache ??= persister.load()
  return cache
}

function pad(value: number): string {
  return String(value).padStart(2, '0')
}

function dayKey(at: number): string {
  const date = new Date(at)
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

function add(target: AiUsageTotals, record: AiUsageRecord): void {
  target.requests += 1
  target.prompt += finiteOrZero(record.promptTokens)
  target.completion += finiteOrZero(record.completionTokens)
  const total = finiteOrZero(record.totalTokens)
  if (total > 0) target.total += total
  else {
    const derived = finiteOrZero(record.promptTokens) + finiteOrZero(record.completionTokens)
    if (derived > 0) target.total += derived
    else target.unknown += 1
  }
}

function prune(ledgerValue: Ledger, now: number): void {
  const cutoff = now - AI_USAGE_MAX_DAYS * 24 * 60 * 60 * 1000
  const oldest = dayKey(cutoff)
  for (const day of Object.keys(ledgerValue)) if (day < oldest) delete ledgerValue[day]
}

function cleanName(value: string): string {
  const trimmed = value.trim()
  return trimmed === '' ? 'unknown' : trimmed
}

/** Count one completed request. The caller has the provider's usage object (or
 *  `null` when it reported none) and the config the request was made with. */
export function recordAiUsage(record: AiUsageRecord): void {
  const at = record.at ?? Date.now()
  const day = dayKey(at)
  const all = ledger()
  const entry = (all[day] ??= { ...emptyTotals(), models: {} })
  add(entry, record)
  const provider = cleanName(record.provider)
  const model = cleanName(record.model)
  entry.models[provider] ??= {}
  const modelTotals = (entry.models[provider][model] ??= emptyTotals())
  add(modelTotals, record)
  prune(all, at)
  persister.save(all)
  for (const listener of [...listeners]) listener()
}

function addTotals(target: AiUsageTotals, source: AiUsageTotals): void {
  target.requests += source.requests
  target.prompt += source.prompt
  target.completion += source.completion
  target.total += source.total
  target.unknown += source.unknown
}

/** A read-only view for the settings page. The `windowDays` window covers the
 *  trend and the model shares; `allTime` covers the summary. */
export function snapshotAiUsage(now = Date.now(), windowDays = 30): AiUsageSnapshot {
  const all = ledger()
  const allTime = emptyTotals()
  for (const entry of Object.values(all)) addTotals(allTime, entry)

  const windowStart = new Date(now)
  windowStart.setHours(0, 0, 0, 0)
  windowStart.setDate(windowStart.getDate() - (windowDays - 1))
  const trend: AiUsageTrendPoint[] = []
  const byModel = new Map<string, AiUsageModelShare>()
  let windowTokens = 0
  for (let offset = 0; offset < windowDays; offset += 1) {
    const date = new Date(windowStart)
    date.setDate(date.getDate() + offset)
    const key = dayKey(date.getTime())
    const entry = all[key]
    trend.push({ date: key, requests: entry?.requests ?? 0, total: entry?.total ?? 0 })
    if (!entry) continue
    windowTokens += entry.total
    for (const [provider, models] of Object.entries(entry.models)) {
      for (const [model, totals] of Object.entries(models)) {
        const id = JSON.stringify([provider, model])
        const row = byModel.get(id) ?? {
          provider,
          model,
          requests: 0,
          prompt: 0,
          completion: 0,
          total: 0,
          unknown: 0,
          share: 0,
        }
        addTotals(row, totals)
        byModel.set(id, row)
      }
    }
  }
  const models = [...byModel.values()]
    .map((row) => ({ ...row, share: windowTokens > 0 ? row.total / windowTokens : 0 }))
    .sort((a, b) => b.total - a.total || a.provider.localeCompare(b.provider) || a.model.localeCompare(b.model))
  return {
    allTime,
    trend,
    models,
    unknownRequests: allTime.unknown,
    windowDays,
    hasData: allTime.requests > 0,
  }
}

/** Delete every stored count. The settings page asks first; the service does
 *  not prompt. */
export function clearAiUsage(): void {
  cache = {}
  persister.save(cache)
  for (const listener of [...listeners]) listener()
}

/** Subscribe to ledger writes and clears (the page is open while a request
 *  finishes). Returns the unsubscribe. */
export function onAiUsageChanged(listener: () => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

/** Test helper: drop the in-memory copy so the next read comes from storage. */
export function resetAiUsageCacheForTests(): void {
  cache = null
}
