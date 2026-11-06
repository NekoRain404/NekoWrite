/**
 * The reading positions that survive a restart.
 *
 * The in-memory map in `reading-position.ts` is keyed by tab id, which is the
 * right key for one session and the wrong key for the next one: tab ids are
 * numbered per page, so a stored map keyed by them would be meaningless after a
 * reload. This store keys by the document's path instead — the same identifier
 * Kate's session and VS Code's workbench use — and keeps the value in the same
 * source-line unit the panes already speak.
 *
 * It is deliberately small: one object, one localStorage key, a cap so a vault
 * visited for years cannot grow it without bound. A path whose line is no longer
 * valid (the note was edited shorter) is clamped by the pane that consumes it;
 * the store only refuses values that are not positive finite numbers.
 */
import { createDomainPersister, persistence } from '../../../services/persistence'

const KEY = 'nekowite.reading-positions'
/** Enough for years of reading without turning the value into a hot spot. */
const MAX_ENTRIES = 1000

type Stored = Record<string, number>

function valid(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value) && value >= 1
}

const persister = createDomainPersister<Stored>(persistence, {
  key: KEY,
  version: 1,
  defaults: () => ({}),
  parse: (raw) => {
    const value: unknown = JSON.parse(raw)
    if (!value || typeof value !== 'object' || Array.isArray(value)) return null
    const out: Stored = {}
    for (const [path, line] of Object.entries(value)) {
      if (typeof path === 'string' && path !== '' && valid(line)) out[path] = line
    }
    return out
  },
  serialize: (value) => JSON.stringify(value),
})

let cache: Stored | null = null

function values(): Stored {
  cache ??= persister.load()
  return cache
}

/** The line `path` was left at, or null when it was never read. */
export function loadPersistedReadingLine(path: string): number | null {
  const line = values()[path]
  return valid(line) ? line : null
}

/** Remember `path`'s position. The oldest insertion is dropped past the cap. */
export function savePersistedReadingLine(path: string, line: number): void {
  if (!path || !valid(line)) return
  const all = values()
  // Delete first so a rewritten path keeps its place at the young end rather
  // than aging out on its original first visit.
  delete all[path]
  all[path] = line
  const paths = Object.keys(all)
  for (const stale of paths.slice(0, Math.max(0, paths.length - MAX_ENTRIES))) delete all[stale]
  persister.save(all)
}

/** Forget every stored position. Used by tests and by a full app reset, not by
 *  a vault switch: a position belongs to the note's path, not to the vault. */
export function clearPersistedReadingPositions(): void {
  cache = {}
  persister.save(cache)
}
