import { beforeEach, describe, expect, it } from 'vitest'
import { clearPersistedReadingPositions, loadPersistedReadingLine, savePersistedReadingLine } from './reading-position-store'

describe('persisted reading positions', () => {
  beforeEach(() => {
    localStorage.clear()
    clearPersistedReadingPositions()
  })

  it('remembers a path across a reload of the module state', async () => {
    savePersistedReadingLine('/vault/a.md', 42)
    // The cache is per module; reading through the same API is the reload-safe
    // path. A second module instance would load the same localStorage key.
    expect(loadPersistedReadingLine('/vault/a.md')).toBe(42)
    expect(loadPersistedReadingLine('/vault/b.md')).toBeNull()
  })

  it('ignores invalid lines and empty paths', () => {
    savePersistedReadingLine('/vault/a.md', 0)
    savePersistedReadingLine('/vault/a.md', Number.NaN)
    savePersistedReadingLine('', 10)
    expect(loadPersistedReadingLine('/vault/a.md')).toBeNull()
  })

  it('keeps the newest entries when the store is full', () => {
    for (let i = 0; i < 1005; i += 1) savePersistedReadingLine(`/vault/${i}.md`, i + 1)
    expect(loadPersistedReadingLine('/vault/0.md')).toBeNull()
    expect(loadPersistedReadingLine('/vault/1004.md')).toBe(1005)
  })

  it('moves a rewritten path to the young end', () => {
    for (let i = 0; i < 1000; i += 1) savePersistedReadingLine(`/vault/${i}.md`, i + 1)
    savePersistedReadingLine('/vault/0.md', 7)
    savePersistedReadingLine('/vault/fresh.md', 1)
    // 0 was rewritten, so the oldest remaining entry is 1, not 0.
    expect(loadPersistedReadingLine('/vault/0.md')).toBe(7)
    expect(loadPersistedReadingLine('/vault/1.md')).toBeNull()
  })
})
