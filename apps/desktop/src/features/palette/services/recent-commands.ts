/**
 * The palette's command history: the ids of the commands the user actually ran,
 * most recent first, persisted through the shared sync persistence port (a
 * localStorage adapter in the webview, memory when storage is unavailable).
 *
 * This is deliberately only about commands. "Recent files" is the library's
 * own MRU (`stores/document-list.ts`), which is recorded when a document is
 * opened and must not be confused with the open-tab set: a tab can outlive the
 * user's interest in it, and a recently opened note can be closed.
 *
 * The value is a plain JSON array rather than a versioned domain blob: it is a
 * short, reconstructible UI list, and a corrupt or older value is simply no
 * history at all. Every read is defensive for the same reason.
 */

import { persistence } from '../../../services/persistence'
import type { PersistencePort } from '../../../platform/persistence/contracts'

export const RECENT_COMMANDS_KEY = 'nekowite.palette.recentCommands'
export const RECENT_COMMANDS_MAX = 10

function uniqueStrings(value: unknown): string[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<string>()
  const out: string[] = []
  for (const item of value) {
    if (typeof item !== 'string' || item.length === 0 || seen.has(item)) continue
    seen.add(item)
    out.push(item)
  }
  return out
}

/** Read the stored history, newest first. Missing, corrupt or non-array values
 *  are no history rather than an error. */
export function readRecentCommandIds(port: PersistencePort = persistence): string[] {
  const raw = port.get(RECENT_COMMANDS_KEY)
  if (!raw) return []
  try {
    return uniqueStrings(JSON.parse(raw)).slice(0, RECENT_COMMANDS_MAX)
  } catch {
    return []
  }
}

/** The pure MRU update: put `id` first, drop the older copy, and cap the list. */
export function rememberRecentCommand(
  ids: readonly string[],
  id: string,
  max = RECENT_COMMANDS_MAX,
): string[] {
  if (!id) return [...ids].slice(0, max)
  return [id, ...ids.filter((candidate) => candidate !== id)].slice(0, max)
}

/** Read, promote and write in one call. The write is dropped when storage is
 *  unavailable — losing a recent-history entry must never break execution. */
export function recordRecentCommand(
  id: string,
  port: PersistencePort = persistence,
): string[] {
  const next = rememberRecentCommand(readRecentCommandIds(port), id)
  port.set(RECENT_COMMANDS_KEY, JSON.stringify(next))
  return next
}
