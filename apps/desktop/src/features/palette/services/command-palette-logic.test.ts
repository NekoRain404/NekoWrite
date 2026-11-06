import { describe, expect, it } from 'vitest'
import {
  displayDir,
  fileEntryOf,
  filterEntries,
  flattenGroups,
  groupEntries,
  isSubsequence,
  parsePaletteQuery,
  partitionRecent,
  scoreEntry,
  splitPath,
  type PaletteEntry,
} from './command-palette-logic'
import {
  RECENT_COMMANDS_KEY,
  RECENT_COMMANDS_MAX,
  readRecentCommandIds,
  recordRecentCommand,
  rememberRecentCommand,
} from './recent-commands'
import type { PersistencePort } from '../../../platform/persistence/contracts'
import { t } from '../../../i18n'

function cmd(id: string, label: string, keywords?: string): PaletteEntry {
  return { id, kind: 'command', label, keywords, run: () => {} }
}

function file(path: string): PaletteEntry {
  return fileEntryOf(path, null, () => {})
}

function heading(text: string, line = 0, index = 0): PaletteEntry {
  return {
    id: `heading:${index}:${line}`,
    kind: 'heading',
    label: text,
    hint: 'H2',
    run: () => {},
  }
}

/** An in-memory `PersistencePort` with observable contents. */
function fakePort(initial: Record<string, string> = {}): {
  port: PersistencePort
  data: Map<string, string>
} {
  const data = new Map(Object.entries(initial))
  return {
    data,
    port: {
      get: (key, fallback) => data.get(key) ?? fallback ?? null,
      set: (key, value) => {
        data.set(key, value)
        return true
      },
      remove: (key) => {
        data.delete(key)
      },
      migrate: (from, to) => {
        const value = data.get(from)
        if (value === undefined) return
        data.set(to, value)
        data.delete(from)
      },
    },
  }
}

describe('scoreEntry', () => {
  const entry = cmd('bold', '加粗', 'bold b')
  it('ranks exact label and keyword matches highest', () => {
    expect(scoreEntry(entry, '加粗')).toBe(0)
    expect(scoreEntry(entry, 'bold')).toBe(0)
  })
  it('ranks label prefix before keyword prefix before includes', () => {
    const e = cmd('x', '标题', 'heading h2')
    expect(scoreEntry(e, '标题 1')).toBe(-1)
    expect(scoreEntry(e, '标')).toBe(1)
    expect(scoreEntry(e, 'head')).toBe(2)
    expect(scoreEntry(e, 'eading')).toBe(4)
  })
  it('matches case-insensitively', () => {
    expect(scoreEntry(cmd('bold', 'Bold'), 'BOLD')).toBe(0)
    expect(scoreEntry(cmd('bold', '加粗', 'BOLD'), 'bold')).toBe(0)
  })
  it('returns -1 when nothing matches', () => {
    expect(scoreEntry(entry, '斜体')).toBe(-1)
  })
})

describe('subsequence matching', () => {
  it('matches characters in order even when they are not adjacent', () => {
    expect(isSubsequence('hd2', 'heading 2')).toBe(true)
    expect(isSubsequence('bt', 'bold-text')).toBe(true)
    // A plain "bold" has no `t`, which is why the catalog carries the
    // "bold-text" alias for this acceptance query.
    expect(isSubsequence('bt', 'bold')).toBe(false)
    expect(isSubsequence('zt', 'bold-text')).toBe(false)
  })

  it('adds subsequence hits below every substring rung', () => {
    const e = cmd('h2', 'Heading 2', 'heading h2')
    expect(scoreEntry(e, 'hd2')).toBe(5)
    expect(scoreEntry(cmd('h2-zh', '标题 2', 'heading h2'), 'hd2')).toBe(6)
  })

  it('matches the documented `bt` example through the catalog alias', () => {
    const bold = cmd('bold', 'Bold', 'bold b bold-text')
    expect(scoreEntry(bold, 'bt')).toBe(6)
  })

  it('keeps exact, prefix and substring hits ahead of subsequence hits', () => {
    const ranked = [
      cmd('subsequence', 'Beta Tango'),
      cmd('prefix', 'BT notes'),
      cmd('contains', 'A-BT-Z'),
      cmd('exact', 'BT'),
    ]
    expect(filterEntries(ranked, 'bt').map((e) => e.id)).toEqual([
      'exact',
      'prefix',
      'contains',
      'subsequence',
    ])
  })

  it('filters by a subsequence query', () => {
    const entries = [cmd('h2', 'Heading 2', 'heading h2'), cmd('bold', 'Bold', 'bold b')]
    expect(filterEntries(entries, 'hd2').map((e) => e.id)).toEqual(['h2'])
  })
})

describe('parsePaletteQuery', () => {
  it('leaves an ordinary query alone', () => {
    expect(parsePaletteQuery('bold')).toEqual({ needle: 'bold', commandOnly: false })
    expect(parsePaletteQuery('  Heading 2  ')).toEqual({ needle: 'Heading 2', commandOnly: false })
  })
  it('strips a leading `>` and reports commands-only', () => {
    expect(parsePaletteQuery('> hd2')).toEqual({ needle: 'hd2', commandOnly: true })
    expect(parsePaletteQuery('  >bold')).toEqual({ needle: 'bold', commandOnly: true })
    expect(parsePaletteQuery('>')).toEqual({ needle: '', commandOnly: true })
  })
  it('does not treat a `>` in the middle as a mode switch', () => {
    expect(parsePaletteQuery('notes > archive')).toEqual({
      needle: 'notes > archive',
      commandOnly: false,
    })
  })
})

describe('filterEntries', () => {
  const entries = [
    cmd('a', '加粗'),
    cmd('b', '斜体'),
    cmd('c', '引用', 'quote'),
  ]
  it('returns entries untouched for an empty query', () => {
    expect(filterEntries(entries, '  ')).toEqual(entries)
  })
  it('filters by label substring', () => {
    expect(filterEntries(entries, '粗').map((e) => e.id)).toEqual(['a'])
  })
  it('filters by keywords', () => {
    expect(filterEntries(entries, 'quote').map((e) => e.id)).toEqual(['c'])
  })
  it('excludes non-matching entries', () => {
    expect(filterEntries(entries, '代码')).toEqual([])
  })
  it('orders exact before prefix before includes', () => {
    const ranked = [
      cmd('1', '列表'),
      cmd('2', '无序列表'),
      cmd('3', '列表项'),
      cmd('4', '有序列表', 'ordered'),
    ]
    expect(filterEntries(ranked, '列表').map((e) => e.id)).toEqual(['1', '3', '2', '4'])
  })
  it('breaks score ties with the label, then the id', () => {
    const tied = [cmd('b', '列表'), cmd('a', '列表')]
    expect(filterEntries(tied, '列表').map((e) => e.id)).toEqual(['a', 'b'])
  })
  it('truncates to the limit for non-empty queries', () => {
    const many = Array.from({ length: 30 }, (_, i) => cmd(`id-${i}`, `文件 ${i}`))
    expect(filterEntries(many, '文件')).toHaveLength(30)
    expect(filterEntries(many, '文件', 20)).toHaveLength(20)
    expect(filterEntries(many, '文件', 5)).toHaveLength(5)
  })
})

describe('groupEntries / flattenGroups', () => {
  it('puts the command group before the file group before headings', () => {
    const groups = groupEntries([heading('Beta', 1, 1), file('/v/b.md'), cmd('bold', '加粗')])
    expect(groups.map((g) => g.key)).toEqual(['command', 'file', 'heading'])
    expect(groups.map((g) => g.label)).toEqual([
      t('palette.groupCommand'),
      t('palette.groupFile'),
      t('palette.groupHeading'),
    ])
    expect(groups[0].entries.map((e) => e.id)).toEqual(['bold'])
    expect(groups[2].entries.map((e) => e.id)).toEqual(['heading:1:1'])
  })
  it('drops empty groups', () => {
    expect(groupEntries([cmd('bold', '加粗')])).toHaveLength(1)
    expect(groupEntries([file('/v/a.md')])).toHaveLength(1)
    expect(groupEntries([heading('Only')])).toHaveLength(1)
  })
  it('keeps input order inside each group', () => {
    const groups = groupEntries([cmd('b', '乙'), cmd('a', '甲'), file('/v/z.md'), file('/v/a.md')])
    expect(groups[1].entries.map((e) => e.id)).toEqual(['file:/v/z.md', 'file:/v/a.md'])
    expect(flattenGroups(groups).map((e) => e.kind)).toEqual(['command', 'command', 'file', 'file'])
  })
})

describe('recent command history', () => {
  it('returns no history for a missing, corrupt or non-array value', () => {
    expect(readRecentCommandIds(fakePort().port)).toEqual([])
    expect(readRecentCommandIds(fakePort({ [RECENT_COMMANDS_KEY]: '{' }).port)).toEqual([])
    expect(readRecentCommandIds(fakePort({ [RECENT_COMMANDS_KEY]: '{"ids":["bold"]}' }).port)).toEqual([])
  })

  it('drops non-string and duplicate ids and caps the stored list', () => {
    const raw = JSON.stringify(['bold', 2, null, 'italic', 'bold', 'strike'])
    expect(readRecentCommandIds(fakePort({ [RECENT_COMMANDS_KEY]: raw }).port)).toEqual([
      'bold',
      'italic',
      'strike',
    ])
    const tooMany = Array.from({ length: RECENT_COMMANDS_MAX + 5 }, (_, i) => `cmd-${i}`)
    expect(
      readRecentCommandIds(fakePort({ [RECENT_COMMANDS_KEY]: JSON.stringify(tooMany) }).port),
    ).toHaveLength(RECENT_COMMANDS_MAX)
  })

  it('promotes an existing id to the front instead of duplicating it', () => {
    expect(rememberRecentCommand(['bold', 'italic'], 'italic')).toEqual(['italic', 'bold'])
    expect(rememberRecentCommand(['bold', 'italic'], 'bold')).toEqual(['bold', 'italic'])
  })

  it('caps the MRU on update', () => {
    const ids = Array.from({ length: RECENT_COMMANDS_MAX }, (_, i) => `cmd-${i}`)
    const next = rememberRecentCommand(ids, 'newest')
    expect(next).toHaveLength(RECENT_COMMANDS_MAX)
    expect(next[0]).toBe('newest')
    expect(next).not.toContain(`cmd-${RECENT_COMMANDS_MAX - 1}`)
  })

  it('persists through the storage port and reloads newest first', () => {
    const { port, data } = fakePort()
    expect(recordRecentCommand('bold', port)).toEqual(['bold'])
    expect(recordRecentCommand('italic', port)).toEqual(['italic', 'bold'])
    expect(recordRecentCommand('bold', port)).toEqual(['bold', 'italic'])
    expect(JSON.parse(data.get(RECENT_COMMANDS_KEY) ?? '[]')).toEqual(['bold', 'italic'])
    expect(readRecentCommandIds(port)).toEqual(['bold', 'italic'])
  })
})

describe('partitionRecent', () => {
  it('orders known recents by history, ignores unknown ids and keeps the rest in order', () => {
    const entries = [cmd('a', 'Alpha'), cmd('b', 'Beta'), cmd('c', 'Gamma')]
    const { recent, rest } = partitionRecent(entries, ['c', 'missing', 'a', 'c'])
    expect(recent.map((e) => e.id)).toEqual(['c', 'a'])
    expect(rest.map((e) => e.id)).toEqual(['b'])
  })

  it('returns every entry as rest when there is no history', () => {
    const entries = [cmd('a', 'Alpha'), cmd('b', 'Beta')]
    expect(partitionRecent(entries, []).recent).toEqual([])
    expect(partitionRecent(entries, []).rest).toEqual(entries)
  })
})

describe('path helpers', () => {
  it('splits a path into name and dir', () => {
    expect(splitPath('notes/数学/线性代数.md')).toEqual({ name: '线性代数.md', dir: 'notes/数学' })
    expect(splitPath('welcome.md')).toEqual({ name: 'welcome.md', dir: '' })
  })
  it('strips the vault prefix for display', () => {
    expect(displayDir('/home/u/vault/notes/a.md', '/home/u/vault')).toBe('notes')
    expect(displayDir('/home/u/vault/a.md', '/home/u/vault')).toBe('')
    expect(displayDir('notes/sub/b.md', null)).toBe('notes/sub')
  })
  it('strips a NATIVE Windows vault prefix too', () => {
    // The palette receives absolute native paths, so on Windows the prefix
    // test never matched a '/'-built root and the hint showed the whole path.
    const vault = 'C:\\Users\\me\\vault'
    expect(displayDir(`${vault}\\notes\\a.md`, vault)).toBe('notes')
    expect(displayDir(`${vault}\\a.md`, vault)).toBe('')
    // A path outside the vault keeps its directory rather than losing it.
    expect(displayDir('D:\\other\\b.md', vault)).toBe('D:/other')
  })

  it('builds file entries with path keywords and vault-relative hints', () => {
    const entry = fileEntryOf('/v/notes/idea.md', '/v', () => {})
    expect(entry.kind).toBe('file')
    expect(entry.label).toBe('idea.md')
    expect(entry.hint).toBe('notes')
    expect(entry.keywords).toBe('notes idea.md')
  })
})
