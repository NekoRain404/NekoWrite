import { describe, expect, it } from 'vitest'
import { mapPool } from './bounded-pool'

const flush = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0))

describe('mapPool', () => {
  it('preserves input order', async () => {
    const result = await mapPool([3, 1, 2], 2, async (n) => {
      await new Promise((resolve) => setTimeout(resolve, n * 2))
      return n * 10
    })
    expect(result).toEqual([30, 10, 20])
  })

  it('never runs more than `limit` calls at once, and uses the limit', async () => {
    let active = 0
    let peak = 0
    await mapPool(Array.from({ length: 12 }, (_, i) => i), 4, async () => {
      active += 1
      peak = Math.max(peak, active)
      await flush()
      active -= 1
      return null
    })
    expect(peak).toBe(4)
  })

  it('is a no-op for an empty list and rejects a zero limit', async () => {
    await expect(mapPool([], 4, async () => 1)).resolves.toEqual([])
    await expect(mapPool([1], 0, async () => 1)).rejects.toThrow(/positive integer/)
  })
})
