/**
 * What the palette offers, and what the query keeps of it (§13.4: query).
 *
 * Four sources, curated in four different orders — the editor's commands
 * (builtin, plugin and toolbar), the document's headings, the vault's files and
 * the two MRUs — are composed here and handed out already filtered, ranked and
 * grouped, so the panel renders rows it never had to sort.
 *
 * "Recent files" is the library's own MRU (`stores/document-list.ts`), not the
 * open-tab set: a tab is what is open, while a recent file is what the reader
 * last visited. The palette used to show open tabs here, which made closing a
 * note erase it from a list that was supposed to remember it.
 *
 * The store reads, the command-registry read and the file index live behind
 * this boundary rather than in the component (§10.2). The command catalog
 * itself stays in `ui/`: the word toolbar reads the same labels, so it is
 * shared code with two real callers and not this feature's to move (§13.11).
 */

import { computed, onBeforeUnmount, onMounted, ref, type ComputedRef, type Ref } from 'vue'
import { BUILTIN_COMMAND_IDS, getToolbar, listCommands } from '@nekowite/editor-core'
import { t } from '../../../i18n'
import { fsService } from '../../../platform/gateways/fs'
import { parseOutline } from '../../../services/outline'
import { runEditorCommand } from '../../../services/run-editor-command'
import { vaultFileIndex } from '../../../services/vault-files'
import { useDocumentListStore } from '../../../stores/document-list'
import { useTabsStore } from '../../../stores/tabs'
import { useViewStore } from '../../../stores/view'
import { catalogOf, COMMAND_KEYS } from '../../../ui/command-catalog'
import {
  fileEntryOf,
  filterEntries,
  groupEntries,
  partitionRecent,
  parsePaletteQuery,
  type PaletteEntry,
  type PaletteGroup,
  type PaletteGroupKey,
} from '../services/command-palette-logic'
import { readRecentCommandIds, recordRecentCommand } from '../services/recent-commands'
import type { PaletteGroupRows, PaletteMode, PaletteRow } from '../types'

/** How many file hits a non-empty query keeps. */
const FILE_RESULT_LIMIT = 20
/** Command rows are capped too: a plugin-heavy install may register hundreds. */
const COMMAND_RESULT_LIMIT = 40
/** Headings are a navigation aid, not a document outline dump in the palette. */
const HEADING_RESULT_LIMIT = 20
/** Kept short so the empty state stays glanceable; the library keeps 20. */
const RECENT_FILE_LIMIT = 10

export interface UsePaletteEntriesOptions {
  /** The query the user has typed. */
  query: Ref<string>
  /** How the palette was raised; `>` in the query overrides it. */
  mode: Ref<PaletteMode>
  /** Whether the palette is on screen. Read on every fs event — never during
   *  setup — so the two composables can be created in either order. */
  isOpen: () => boolean
}

export interface UsePaletteEntries {
  /** Drives the empty-state note above the list. */
  hasDocument: ComputedRef<boolean>
  /** Whether the query's `>` prefix has narrowed the palette to commands. */
  commandOnly: ComputedRef<boolean>
  /** The mode the rows are actually filtered by (shortcut mode + prefix). */
  effectiveMode: ComputedRef<PaletteMode>
  rows: ComputedRef<PaletteGroupRows[]>
  flatRows: ComputedRef<PaletteRow[]>
  /** Everything an open has to re-read. */
  refreshForOpen: () => void
  /** Promote an executed command into the persisted MRU. */
  recordUse: (entry: PaletteEntry) => void
}

export function usePaletteEntries(options: UsePaletteEntriesOptions): UsePaletteEntries {
  const tabs = useTabsStore()
  const documentList = useDocumentListStore()
  const view = useViewStore()

  // Every command the palette offers is an editor command: it runs against the
  // live rendered/source model (see runEditorCommand). With no document open there
  // is no model, so nothing below can be offered honestly.
  const hasDocument = computed(() => tabs.activeTab !== null)

  const files = ref<string[]>([])
  const recentCommandIds = ref(readRecentCommandIds())

  // Registry reads are not reactive; bump on every open so freshly loaded
  // plugins contribute their toolbar commands.
  const registryRevision = ref(0)

  const commandEntries = computed<PaletteEntry[]>(() => {
    void registryRevision.value
    // The formatting/insert commands are ProseMirror commands (or plugin commands
    // resolving the rendered view): with no document open `runEditorCommand`
    // reports "nothing handled it" and the row would be a silent no-op — no toast,
    // no disabled state, nothing. Rather than offering ~20 dead rows, offer none
    // until a document exists (the Files group still opens one) and say why in the
    // note above the list.
    if (!hasDocument.value) return []
    const byId = new Map<string, PaletteEntry>()
    const add = (rawId: string, run: () => void, fallbackLabel?: string): void => {
      if (byId.has(rawId)) return
      const meta = catalogOf(rawId)
      byId.set(rawId, {
        id: rawId,
        kind: 'command',
        label: COMMAND_KEYS[rawId] ? t(COMMAND_KEYS[rawId]) : (meta.label === rawId && fallbackLabel ? fallbackLabel : meta.label),
        shortcut: meta.shortcut,
        keywords: meta.keywords ?? rawId,
        run,
      })
    }
    // Every command goes through the mode-aware runner: these are ProseMirror
    // commands (or plugin commands resolving the rendered view), so in source
    // mode they would otherwise edit the hidden model and appear to do nothing.
    for (const id of BUILTIN_COMMAND_IDS) add(id, () => runEditorCommand(id))
    for (const cmd of listCommands()) add(cmd.id, () => runEditorCommand(cmd.id))
    for (const item of getToolbar()) add(item.id, () => runEditorCommand(item.id), item.label)
    return [...byId.values()]
  })

  /** The current document's headings, ranked and jumped through the same view
   *  store target the outline panel uses (`view.requestOutlineTarget`). The
   *  editor's split-scroll composable consumes that target and places both
   *  panes, so the palette does not need a second scrolling path. */
  const headingEntries = computed<PaletteEntry[]>(() => {
    const tab = tabs.activeTab
    if (!tab) return []
    return parseOutline(tab.content).map((item) => {
      const text = item.text || t('notelist.outlineHeading')
      return {
        id: `heading:${item.index}:${item.line}`,
        kind: 'heading' as const,
        label: text,
        hint: `H${item.level}`,
        keywords: `${text} heading h${item.level}`,
        run: () => view.requestOutlineTarget({ line: item.line, index: item.index }),
      }
    })
  })

  /** The library's MRU, turned into openable rows. Not the open-tab list. */
  const recentFileEntries = computed<PaletteEntry[]>(() =>
    documentList.recents
      .slice(0, RECENT_FILE_LIMIT)
      .map((path) => fileEntryOf(path, tabs.vault, () => void tabs.openTab(path))),
  )

  const fileSearchEntries = computed<PaletteEntry[]>(() =>
    files.value.map((path) => fileEntryOf(path, tabs.vault, () => void tabs.openTab(path))),
  )

  const parsedQuery = computed(() => parsePaletteQuery(options.query.value))
  const commandOnly = computed(() => parsedQuery.value.commandOnly)
  const effectiveMode = computed<PaletteMode>(() =>
    commandOnly.value ? 'commands' : options.mode.value,
  )
  const needle = computed(() => parsedQuery.value.needle)

  const commandResults = computed(() =>
    filterEntries(commandEntries.value, needle.value, COMMAND_RESULT_LIMIT),
  )
  const fileResults = computed(() =>
    needle.value
      ? filterEntries(fileSearchEntries.value, needle.value, FILE_RESULT_LIMIT)
      : [],
  )
  const headingResults = computed(() =>
    effectiveMode.value === 'all' && needle.value
      ? filterEntries(headingEntries.value, needle.value, HEADING_RESULT_LIMIT)
      : [],
  )

  const recentCommands = computed(() =>
    partitionRecent(commandEntries.value, recentCommandIds.value),
  )

  /** A group constructor for the rows this composable composes directly. */
  function group(
    key: PaletteGroupKey,
    label: string,
    entries: PaletteEntry[],
  ): PaletteGroup {
    return { key, label, entries }
  }

  const groups = computed<PaletteGroup[]>(() => {
    const query = needle.value
    const mode = effectiveMode.value

    if (mode === 'commands') {
      if (query) return groupEntries(commandResults.value)
      // Ctrl+Shift+P (or a bare `>`) is also a command browser: the MRU is
      // lifted into its own group and the remaining commands stay reachable.
      const { recent, rest } = recentCommands.value
      return [
        ...(recent.length
          ? [group('recentCommand', t('palette.groupRecentCommands'), recent)]
          : []),
        ...(rest.length
          ? [group('command', t('palette.groupCommand'), rest)]
          : []),
      ]
    }

    if (mode === 'files') {
      if (query) return groupEntries(fileResults.value)
      // Ctrl+P opens on the recent files, then the vault's files. Both are
      // capped; the search path is what filters the full index.
      const recent = recentFileEntries.value
      const seen = new Set(recent.map((entry) => entry.id))
      const rest = fileSearchEntries.value
        .filter((entry) => !seen.has(entry.id))
        .slice(0, FILE_RESULT_LIMIT)
      return [
        ...(recent.length
          ? [group('recentFile', t('palette.groupRecentFiles'), recent)]
          : []),
        ...(rest.length
          ? [group('file', t('palette.groupFile'), rest)]
          : []),
      ]
    }

    if (query) {
      return groupEntries([
        ...commandResults.value,
        ...fileResults.value,
        ...headingResults.value,
      ])
    }

    // The combined palette's empty state: what the user used last, for both
    // kinds, then the rest of the commands so the list is still a launcher.
    const { recent, rest } = recentCommands.value
    return [
      ...(recent.length
        ? [group('recentCommand', t('palette.groupRecentCommands'), recent)]
        : []),
      ...(recentFileEntries.value.length
        ? [group('recentFile', t('palette.groupRecentFiles'), recentFileEntries.value)]
        : []),
      ...(rest.length
        ? [group('command', t('palette.groupCommand'), rest)]
        : []),
    ]
  })

  const rows = computed<PaletteGroupRows[]>(() => {
    let index = 0
    return groups.value.map((entryGroup) => ({
      key: entryGroup.key,
      label: entryGroup.label,
      entries: entryGroup.entries.map((entry) => ({ entry, index: index++ })),
    }))
  })

  const flatRows = computed<PaletteRow[]>(() =>
    rows.value.flatMap((entryGroup) => entryGroup.entries),
  )

  async function loadFiles(): Promise<void> {
    const vault = tabs.vault
    if (!vault) {
      files.value = []
      return
    }
    files.value = await vaultFileIndex.get(vault)
  }

  /** The registry is not reactive and the vault may have gained or lost files
   *  while the palette was closed, so a fresh open re-reads both. The MRU is
   *  re-read too: another window may have run a command since this one showed
   *  its list. */
  function refreshForOpen(): void {
    registryRevision.value += 1
    recentCommandIds.value = readRecentCommandIds()
    void loadFiles()
  }

  function recordUse(entry: PaletteEntry): void {
    if (entry.kind !== 'command') return
    recentCommandIds.value = recordRecentCommand(entry.id)
  }

  // A file appearing or disappearing elsewhere in the app invalidates the
  // cached walk; an open palette shows the new list at once.
  //
  // Registration can fail — a gateway with no such subscription, or a Tauri
  // `listen` that rejects — and the rejection used to be dropped on the floor:
  // the promise was stored raw and `.then` was called on it at unmount with no
  // rejection arm, so the palette kept offering files the app no longer had and
  // nothing was reported. The shape below is `use-note-graph.ts`'s, for the same
  // call and the same reason, including its `disposed` guard: a subscription
  // that arrives after this component is gone is released rather than stored.
  let fsUnlisten: (() => void) | null = null
  let disposed = false

  onMounted(() => {
    Promise.resolve(
      fsService.onFsChange(() => {
        vaultFileIndex.invalidate()
        if (options.isOpen()) void loadFiles()
      }),
    )
      .then((unlisten) => {
        if (disposed) unlisten?.()
        else fsUnlisten = unlisten
      })
      .catch(() => {
        // No subscription: the walk is fetched on every open instead (see
        // `refreshForOpen`), so the list can be stale for one open and not for
        // longer — which is the honest answer, and a silent one is better than
        // an unhandled rejection in a palette that still works.
      })
  })

  onBeforeUnmount(() => {
    disposed = true
    fsUnlisten?.()
    fsUnlisten = null
  })

  return {
    hasDocument,
    commandOnly,
    effectiveMode,
    rows,
    flatRows,
    refreshForOpen,
    recordUse,
  }
}
