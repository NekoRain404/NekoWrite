import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
const readMock = vi.hoisted(() => vi.fn())
vi.mock('../../../platform/gateways/fs', () => ({
  fsService: {
    read: readMock,
    write: vi.fn(),
    list: vi.fn(),
    watch: vi.fn(),
    deleteFile: vi.fn(),
    stat: vi.fn(),
    listHistory: vi.fn(),
    readHistory: vi.fn(),
    restoreHistory: vi.fn(),
    createDir: vi.fn(),
    renameEntry: vi.fn(),
    saveFileDialog: vi.fn(),
  },
}))
vi.mock('../../../plugins/callout', () => ({ setCalloutView: vi.fn() }))
vi.mock('../../../services/errors', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../../services/errors')>()),
  notifyError: vi.fn(),
  notifyRecovery: vi.fn(),
}))

import { createPinia, setActivePinia } from 'pinia'
import type { NekoEditor } from '@nekowite/editor-core'
import { clearRefusedDocument } from '../../../services/editor-ownership'
import { useTabsStore } from '../../../stores/tabs'
import { useViewStore } from '../../../stores/view'
import { createDocumentSession, documentKey, type DocumentSession } from '../model/document-session'
import type { ReadingAnchor } from '../model/reading-anchor'
import { createEditorExternalSync, type EditorExternalSyncDeps } from './editor-external-sync'

/**
 * The reading anchor at the apply boundary.
 *
 * An external apply rebuilds the ProseMirror state for the WHOLE document. The
 * anchor may only be taken when that document is the one the pane is already
 * showing: a note switch belongs to the reading position's own restore, and a
 * hidden pane has no geometry at all.
 */

const ANCHOR: ReadingAnchor = { blockIndex: 4, offsetInBlock: 72, scrollTop: 812 }

function makeEditor(open: (content: string) => Promise<void> = async () => undefined): NekoEditor {
  return {
    open: vi.fn(open),
    save: vi.fn().mockResolvedValue('# Canonical\n'),
    getView: vi.fn(() => ({})),
    onContentChange: vi.fn(() => () => {}),
    insertMarkdownAtCursor: vi.fn(),
    setSuggestion: vi.fn(),
    acceptSuggestion: vi.fn(),
    rejectSuggestion: vi.fn(),
    hasSuggestion: vi.fn(),
    onSuggestionChange: vi.fn(() => () => {}),
    destroy: vi.fn(),
  } as unknown as NekoEditor
}

interface AnchorDoubles {
  capture: ReturnType<typeof vi.fn>
  restore: ReturnType<typeof vi.fn>
}

function makeSync(session: DocumentSession, anchor: AnchorDoubles | null = null) {
  const deps: EditorExternalSyncDeps = {
    session,
    getEditor: () => session.editor,
    scheduleOverlayRefresh: vi.fn(),
    ...(anchor
      ? {
          captureReadingAnchor: anchor.capture as () => ReadingAnchor | null,
          restoreReadingAnchor: anchor.restore as (value: ReadingAnchor) => void,
        }
      : {}),
  }
  return createEditorExternalSync(deps)
}

function doubles(captured: ReadingAnchor | null = ANCHOR): AnchorDoubles {
  return { capture: vi.fn(() => captured), restore: vi.fn() }
}

async function flush(): Promise<void> {
  await Promise.resolve()
  await Promise.resolve()
  await Promise.resolve()
}

describe('external sync reading anchor', () => {
  let session: DocumentSession
  let tabs: ReturnType<typeof useTabsStore>
  let view: ReturnType<typeof useViewStore>

  beforeEach(async () => {
    setActivePinia(createPinia())
    tabs = useTabsStore()
    view = useViewStore()
    session = createDocumentSession()
    await tabs.openTab(null, '# Initial\n')
    vi.resetAllMocks()
  })

  afterEach(() => {
    clearRefusedDocument()
  })

  /** The model holds the active tab's document, with a clean serialization. */
  function holdActiveDocument(content: string): void {
    session.appliedKey = documentKey(tabs.vault, tabs.activeTab!.id)
    session.appliedContent = content
    session.lastLocalMarkdown = content
  }

  it('captures and restores around a same-document apply', async () => {
    session.editor = makeEditor()
    holdActiveDocument('# Initial\n')
    const anchor = doubles()
    const sync = makeSync(session, anchor)
    tabs.activeTab!.content = '# Initial\n\nmore\n'

    sync.onContentChanged('# Initial\n\nmore\n')
    await flush()

    expect(session.editor.open).toHaveBeenCalledTimes(1)
    expect(anchor.capture).toHaveBeenCalledTimes(1)
    expect(anchor.restore).toHaveBeenCalledTimes(1)
    expect(anchor.restore).toHaveBeenCalledWith(ANCHOR)
  })

  it('does not capture for an identical-text no-op', async () => {
    session.editor = makeEditor()
    holdActiveDocument('# Initial\n')
    const anchor = doubles()
    const sync = makeSync(session, anchor)

    sync.onContentChanged('# Initial\n')
    await flush()

    expect(session.editor.open).not.toHaveBeenCalled()
    expect(anchor.capture).not.toHaveBeenCalled()
    expect(anchor.restore).not.toHaveBeenCalled()
  })

  it('does not capture when the apply is a note switch', async () => {
    session.editor = makeEditor()
    holdActiveDocument('# Initial\n')
    const first = tabs.activeTab!.id
    const anchor = doubles()
    const sync = makeSync(session, anchor)
    // The user activates another note: the model still holds the first one.
    await tabs.openTab(null, '# Second\n')
    expect(tabs.activeTab!.id).not.toBe(first)

    sync.onContentChanged('# Second\n')
    await flush()

    expect(session.editor.open).toHaveBeenCalledWith('# Second\n', null)
    expect(anchor.capture).not.toHaveBeenCalled()
    expect(anchor.restore).not.toHaveBeenCalled()
  })

  it('does not capture while the rendered pane is hidden in source mode', async () => {
    session.editor = makeEditor()
    holdActiveDocument('# Initial\n')
    const anchor = doubles()
    const sync = makeSync(session, anchor)
    view.setMode('source')
    tabs.activeTab!.content = '# Initial\n\nmore\n'

    sync.onContentChanged('# Initial\n\nmore\n')
    await flush()

    // The apply is skipped entirely in source mode — the source pane owns the
    // text (the content watcher returns before `applyExternal`). No anchor, and
    // no model rebuild to anchor across.
    expect(session.editor.open).not.toHaveBeenCalled()
    expect(anchor.capture).not.toHaveBeenCalled()
    expect(anchor.restore).not.toHaveBeenCalled()
  })

  it('skips the restore when a newer write superseded the apply', async () => {
    const anchor = doubles()
    session.editor = makeEditor(async () => {
      // A newer external write lands while `open()` is in flight.
      session.gen += 1
    })
    holdActiveDocument('# Initial\n')
    const sync = makeSync(session, anchor)
    tabs.activeTab!.content = '# Initial\n\nmore\n'

    sync.onContentChanged('# Initial\n\nmore\n')
    await flush()

    expect(anchor.capture).toHaveBeenCalledTimes(1)
    expect(anchor.restore).not.toHaveBeenCalled()
  })

  it('does not restore after a failed parse', async () => {
    session.editor = makeEditor(async () => {
      throw new Error('bad document')
    })
    holdActiveDocument('# Initial\n')
    const anchor = doubles()
    const sync = makeSync(session, anchor)
    tabs.activeTab!.content = '::not-markdown::\n'

    sync.onContentChanged('::not-markdown::\n')
    await flush()

    expect(anchor.capture).toHaveBeenCalledTimes(1)
    expect(anchor.restore).not.toHaveBeenCalled()
  })
})
