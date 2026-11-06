import { beforeEach, describe, expect, it } from 'vitest'
import {
  clearAiUsage,
  onAiUsageChanged,
  recordAiUsage,
  resetAiUsageCacheForTests,
  snapshotAiUsage,
} from './ai-usage'

const at = (year: number, month: number, day: number): number => new Date(year, month - 1, day, 12).getTime()

function record(overrides: Partial<Parameters<typeof recordAiUsage>[0]> = {}): void {
  recordAiUsage({
    provider: 'openai',
    model: 'gpt-test',
    promptTokens: 10,
    completionTokens: 5,
    totalTokens: 15,
    at: at(2026, 11, 5),
    ...overrides,
  })
}

describe('AI usage ledger', () => {
  beforeEach(() => {
    localStorage.clear()
    resetAiUsageCacheForTests()
    clearAiUsage()
  })

  it('aggregates totals by day, provider and model', () => {
    record()
    record({ model: 'other', promptTokens: 2, completionTokens: 3, totalTokens: 5 })
    const snapshot = snapshotAiUsage(at(2026, 11, 5))
    expect(snapshot.allTime).toEqual({ requests: 2, prompt: 12, completion: 8, total: 20, unknown: 0 })
    expect(snapshot.trend.at(-1)).toEqual({ date: '2026-11-05', requests: 2, total: 20 })
    expect(snapshot.models.map((m) => [m.model, m.total, m.share])).toEqual([
      ['gpt-test', 15, 0.75],
      ['other', 5, 0.25],
    ])
  })

  it('counts a provider that reports no usage as unknown, never as zero tokens', () => {
    record({ promptTokens: null, completionTokens: null, totalTokens: null })
    const snapshot = snapshotAiUsage(at(2026, 11, 5))
    expect(snapshot.allTime.requests).toBe(1)
    expect(snapshot.allTime.total).toBe(0)
    expect(snapshot.unknownRequests).toBe(1)
  })

  it('derives a total from the parts when the provider omits the total', () => {
    record({ promptTokens: 40, completionTokens: 17, totalTokens: null })
    expect(snapshotAiUsage(at(2026, 11, 5)).allTime.total).toBe(57)
  })

  it('zero-fills days with no requests and keeps only the window', () => {
    record({ at: at(2026, 10, 1) })
    const snapshot = snapshotAiUsage(at(2026, 11, 5), 3)
    expect(snapshot.trend.map((p) => p.date)).toEqual(['2026-11-03', '2026-11-04', '2026-11-05'])
    expect(snapshot.trend.every((p) => p.requests === 0)).toBe(true)
    expect(snapshot.allTime.requests).toBe(1)
  })

  it('notifies subscribers and clears the ledger', () => {
    let notified = 0
    const off = onAiUsageChanged(() => { notified += 1 })
    record()
    expect(notified).toBe(1)
    clearAiUsage()
    expect(notified).toBe(2)
    expect(snapshotAiUsage(at(2026, 11, 5)).hasData).toBe(false)
    off()
  })

  it('survives a corrupt stored value', () => {
    localStorage.setItem('nekowite.ai-usage', '{not json')
    resetAiUsageCacheForTests()
    expect(snapshotAiUsage().hasData).toBe(false)
  })
})
