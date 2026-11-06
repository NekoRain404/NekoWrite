/**
 * The window's read and its subscription have to be one answer.
 *
 * `start` reads the appearance to draw the first frame, then registers the channel that hears
 * later writes. A write that lands between those two is the case this file exists for: it is in
 * the store, the first read predates it, and the listener did not exist when it was published. The
 * window must re-read once the channel is live rather than draw the stale answer until the next
 * write.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, type EffectScope } from 'vue'
import { createMemoryPetGateway } from '../../../platform/gateways/memory-pet'
import {
  PET_SETTINGS_DEFAULTS,
  type PetCharacterEntry,
  type PetSettingsRecord,
  type PetWindowGateway,
} from '../../../platform/gateways/pet-contracts'
import { usePetWindow, type PetWindow } from './use-pet-window'

const WORKING: PetCharacterEntry = {
  characterId: 'working',
  packName: 'Working',
  kind: 'imported',
  files: 'intact',
  installedAtMs: 1,
}

/** Select the character at the revision the store is actually at. */
async function choose(host: ReturnType<typeof createMemoryPetGateway>, id: string): Promise<void> {
  const loaded = await host.readSettings('character')
  if (loaded.status === 'read-only') throw new Error('the character domain is read-only')
  const record = loaded.record as PetSettingsRecord
  await host.updateSettings({
    domain: 'character',
    revision: record.revision,
    values: { ...PET_SETTINGS_DEFAULTS.character, characterId: id },
  })
}

let scope: EffectScope | null = null

beforeEach(() => {
  scope = effectScope()
})

afterEach(() => {
  scope?.stop()
  scope = null
  vi.useRealTimers()
})

describe('the settings channel and the first read', () => {
  it('re-reads once the channel is live, so a write during mount is not lost', async () => {
    const host = createMemoryPetGateway({ visible: true, characters: [WORKING] })
    let wrote = false

    // The first appearance read is answered with the state *before* the write; the write lands
    // while `start` is between that read and the listener, which is the window the listener alone
    // cannot cover. A window that trusts the first answer draws `unset` for ever.
    const connection = {
      ...host,
      appearance: async () => {
        const read = await host.appearance()
        if (!wrote) {
          wrote = true
          await choose(host, WORKING.characterId)
        }
        return read
      },
    } as PetWindowGateway

    const window = scope!.run(() =>
      usePetWindow({ connection, tasks: () => [] }),
    ) as PetWindow
    await window.start()

    expect(window.appearance.value?.imageUrl).toContain(WORKING.characterId)
    await window.dispose()
  })

  it('keeps the newest read when two answer out of order', async () => {
    const host = createMemoryPetGateway({ visible: true, characters: [WORKING] })
    const firstRead = { release: (): void => {} }
    let calls = 0

    // The first read hangs; the write arrives and starts a second read, which answers first. When
    // the older read is finally released it must not put the pre-write character back on screen.
    const connection = {
      ...host,
      appearance: async () => {
        calls += 1
        if (calls === 1) {
          const read = await host.appearance()
          await new Promise<void>((resolve) => { firstRead.release = resolve })
          return read
        }
        return host.appearance()
      },
    } as PetWindowGateway

    const window = scope!.run(() =>
      usePetWindow({ connection, tasks: () => [] }),
    ) as PetWindow
    const starting = window.start()
    await Promise.resolve()
    await Promise.resolve()

    // The channel is live by now (the fake subscribes synchronously), so a real write reaches the
    // window and starts the newer read.
    await choose(host, WORKING.characterId)
    await new Promise((resolve) => setTimeout(resolve, 0))
    firstRead.release()
    await starting

    expect(window.appearance.value?.imageUrl).toContain(WORKING.characterId)
    await window.dispose()
  })
})
