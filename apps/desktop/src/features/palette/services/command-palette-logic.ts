import { t } from '../../../i18n'
import { baseName, dirName, stripVaultPrefix } from '../../../services/paths'

export type PaletteKind = 'command' | 'file' | 'heading'

/** The groups the palette can draw. The recent groups are empty-query only and
 *  are deliberately separate from `kind`: a recent command is still a command
 *  entry, but it is grouped under "Recently used" rather than "Commands". */
export type PaletteGroupKey = PaletteKind | 'recentCommand' | 'recentFile'

export interface PaletteEntry {
  id: string
  kind: PaletteKind
  label: string
  hint?: string
  /** A display-only shortcut hint from the command catalog. It is shown beside
   *  the row; it is not a binding this module implements. */
  shortcut?: string
  keywords?: string
  run: () => void
}

export interface PaletteGroup {
  key: PaletteGroupKey
  label: string
  entries: PaletteEntry[]
}

export const GROUP_LABELS: Record<PaletteKind, string> = {
  command: t('palette.groupCommand'),
  file: t('palette.groupFile'),
  heading: t('palette.groupHeading'),
}

const GROUP_ORDER: PaletteKind[] = ['command', 'file', 'heading']

/** The character that turns any palette query into a command-only search. */
export const COMMAND_PREFIX = '>'

export interface PaletteQuery {
  needle: string
  commandOnly: boolean
}

/** Split the typed query into what is matched and whether the `>` prefix asked
 *  for commands alone. The prefix stays visible in the input, as it does in
 *  VS Code; only the matching side drops it. */
export function parsePaletteQuery(raw: string): PaletteQuery {
  const trimmed = raw.trim()
  if (!trimmed.startsWith(COMMAND_PREFIX)) return { needle: trimmed, commandOnly: false }
  return { needle: trimmed.slice(COMMAND_PREFIX.length).trim(), commandOnly: true }
}

/** Subsequence match: every character of `needle` appears in `haystack` in
 *  order. Used after the exact/prefix/substring rungs, so adding it can only
 *  add hits below the ones the palette already ranked. */
export function isSubsequence(needle: string, haystack: string): boolean {
  if (needle.length === 0) return true
  let at = 0
  for (const char of haystack) {
    if (char === needle[at]) {
      at += 1
      if (at === needle.length) return true
    }
  }
  return false
}

/** 0 exact label/keyword word · 1 label prefix · 2 secondary prefix · 3
 * label includes · 4 secondary includes · 5 label subsequence · 6 secondary
 * subsequence · -1 no match. Case-insensitive. */
export function scoreEntry(entry: PaletteEntry, needle: string): number {
  const query = needle.trim().toLowerCase()
  if (!query) return 0
  const label = entry.label.toLowerCase()
  const extra = (entry.keywords ?? '').toLowerCase()
  if (label === query) return 0
  if (extra.split(/\s+/).includes(query)) return 0
  if (label.startsWith(query)) return 1
  if (extra.startsWith(query)) return 2
  if (label.includes(query)) return 3
  if (extra.includes(query)) return 4
  if (isSubsequence(query, label)) return 5
  if (isSubsequence(query, extra)) return 6
  return -1
}

/** Empty query returns the entries untouched (caller-curated order, e.g.
 * recents); a non-empty query filters, ranks and truncates. */
export function filterEntries(entries: PaletteEntry[], query: string, limit = Number.POSITIVE_INFINITY): PaletteEntry[] {
  const needle = query.trim().toLowerCase()
  if (!needle) return entries.slice()
  const scored: { entry: PaletteEntry; score: number }[] = []
  for (const entry of entries) {
    const score = scoreEntry(entry, needle)
    if (score >= 0) scored.push({ entry, score })
  }
  scored.sort(
    (a, b) =>
      a.score - b.score ||
      a.entry.label.localeCompare(b.entry.label, 'zh-Hans-CN') ||
      a.entry.id.localeCompare(b.entry.id),
  )
  return scored.slice(0, limit).map((s) => s.entry)
}

/** Split known entries into the ones a stored history names, in history order
 *  (most recent first), and the rest in their original order. Unknown ids in
 *  the history are ignored, so a removed command can never leave a ghost row. */
export interface RecentPartition {
  recent: PaletteEntry[]
  rest: PaletteEntry[]
}

export function partitionRecent(entries: PaletteEntry[], ids: readonly string[]): RecentPartition {
  const byId = new Map(entries.map((entry) => [entry.id, entry]))
  const seen = new Set<string>()
  const recent: PaletteEntry[] = []
  for (const id of ids) {
    if (seen.has(id)) continue
    seen.add(id)
    const entry = byId.get(id)
    if (entry) recent.push(entry)
  }
  return {
    recent,
    rest: entries.filter((entry) => !seen.has(entry.id)),
  }
}

/** Command group first, file group second, headings last; empty groups are
 *  dropped. */
export function groupEntries(entries: PaletteEntry[]): PaletteGroup[] {
  const buckets = new Map<PaletteKind, PaletteEntry[]>()
  for (const entry of entries) {
    const list = buckets.get(entry.kind)
    if (list) list.push(entry)
    else buckets.set(entry.kind, [entry])
  }
  const groups: PaletteGroup[] = []
  for (const key of GROUP_ORDER) {
    const items = buckets.get(key)
    if (items?.length) groups.push({ key, label: GROUP_LABELS[key], entries: items })
  }
  return groups
}

export function flattenGroups(groups: PaletteGroup[]): PaletteEntry[] {
  const out: PaletteEntry[] = []
  for (const group of groups) out.push(...group.entries)
  return out
}

export interface PathParts {
  name: string
  dir: string
}

export function splitPath(path: string): PathParts {
  // Separator-agnostic: palette file entries carry the absolute native path.
  const name = baseName(path)
  return name === path ? { name, dir: '' } : { name, dir: dirName(path) }
}

/** Directory portion for display, with the vault prefix stripped so hints
 * stay short; paths outside the vault fall back to the raw dir. */
export function displayDir(path: string, vault: string | null): string {
  const { dir } = splitPath(path)
  if (!dir) return ''
  if (!vault) return dir
  // Both sides go through the shared helpers: on Windows these are native
  // backslash paths, so a literal '/' comparison never matched the vault root
  // and the hint showed the whole absolute path instead of the relative one.
  const root = stripVaultPrefix(vault, vault)
  const rel = stripVaultPrefix(dir, vault)
  if (rel === root || rel === dir) return rel === dir ? dir : ''
  return rel
}

export function fileEntryOf(path: string, vault: string | null, run: () => void): PaletteEntry {
  const { name } = splitPath(path)
  const shown = displayDir(path, vault)
  return {
    id: `file:${path}`,
    kind: 'file',
    label: name,
    hint: shown,
    keywords: shown ? `${shown} ${name}` : name,
    run,
  }
}
