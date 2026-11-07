<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { EditorView } from '@codemirror/view'
import { Transaction } from '@codemirror/state'
import { isolateHistory } from '@codemirror/commands'
import { useTabsStore } from '../stores/tabs'
import { useViewStore } from '../stores/view'
import { useAppearanceStore } from '../stores/appearance'
import {
  createCodeMirrorHost,
  ExternalChange,
  type CodeMirrorHostHandle,
} from '../services/code-mirror-host'
import { mirrorChange } from '../features/editor/model/mirror-change'
import { useTailSpaceApplication } from '../features/editor/composables/use-editor-tail-space'
import {
  sourceExtensions,
  setMeasureSuppressed as gateSetMeasureSuppressed,
  isMeasureSuppressed as gateIsMeasureSuppressed,
} from '../services/cm-source-view'
import {
  setSourceViewHandle,
  releaseSourceViewHandle,
  type SourceViewHandle,
} from '../services/source-view'
import { markSourceAuthored } from '../services/editor-ownership'
import { resolveDirection } from '../services/rtl'
import { parseOutline, type OutlineItem } from '../services/outline'
import { anchorHeadingIndex } from '../services/scroll-sync-anchors'

const tabs = useTabsStore()
const view = useViewStore()
const appearance = useAppearanceStore()

// Reported to the pane's parent (the editor pane), which owns the split-view
// scroll coordinator. Only the user's own scrolls are reported: a programmatic
// write is this pane's own echo and is consumed below.
const emit = defineEmits<{ 'user-scroll': [] }>()

const props = defineProps<{
  /** The panel's trailing space in px, from the box both panes are laid out in
   *  (`useEditorTailSpace`) — one number for both, where a measurement of this
   *  pane's own scroller came out a scrollbar short of the rendered pane's. */
  tailSpacePx: number
}>()

/**
 * The heading at the viewport's top, announced for the outline and the
 * titlebar's breadcrumb. The name matches `RenderedPane.vue`, which spells out
 * the same event: the two panes and the two consumers share no module, because
 * one side is the lazy editor chunk and the other is the shell's first paint.
 */
const OUTLINE_POSITION_EVENT = 'nekowite:outline-position'
/** A consumer that has just mounted and needs the current position once. */
const OUTLINE_POSITION_REQUEST_EVENT = 'nekowite:outline-position-request'
/** One report per burst, not one per wheel event: the outline only has to
 *  follow at a readable pace, and parsing/measuring on every event would be
 *  wasted on frames nobody sees. Not a poll — nothing runs while the reader
 *  is still. */
const OUTLINE_POSITION_THROTTLE_MS = 80

interface OutlinePositionDetail {
  tabId: string
  pane: 'source' | 'rendered'
  item: OutlineItem | null
}

let outlineTimer: ReturnType<typeof setTimeout> | null = null
/** The outline parsed from the document text it was parsed from; a scroll burst
 *  re-uses it instead of re-parsing the whole note per report. */
let outlineSource = ''
let outlineItems: OutlineItem[] = []

function outlineFor(content: string): OutlineItem[] {
  if (content !== outlineSource) {
    outlineSource = content
    outlineItems = parseOutline(content)
  }
  return outlineItems
}

/** The heading whose section holds the viewport's first visible line: the last
 *  heading at or above it, which is `anchorHeadingIndex`'s definition. */
function activeOutlineItem(): OutlineItem | null {
  const items = outlineFor(tabs.activeTab?.content ?? '')
  if (items.length === 0) return null
  const index = anchorHeadingIndex(items, getVisibleLine())
  return index === null ? null : items[index] ?? null
}

function publishOutlinePosition(): void {
  outlineTimer = null
  const tab = tabs.activeTab
  if (!tab || view.mode === 'rendered') return
  const item = activeOutlineItem()
  const detail: OutlinePositionDetail = {
    tabId: tab.id,
    pane: 'source',
    item: item
      ? { index: item.index, line: item.line, text: item.text, level: item.level }
      : null,
  }
  window.dispatchEvent(new CustomEvent(OUTLINE_POSITION_EVENT, { detail }))
}

function scheduleOutlinePosition(): void {
  if (outlineTimer !== null) return
  outlineTimer = setTimeout(publishOutlinePosition, OUTLINE_POSITION_THROTTLE_MS)
}

function cancelOutlinePosition(): void {
  if (outlineTimer === null) return
  clearTimeout(outlineTimer)
  outlineTimer = null
}

/** Answer an outline that has just mounted: one immediate report, not a poll. */
function onOutlinePositionRequest(): void {
  cancelOutlinePosition()
  publishOutlinePosition()
}

/**
 * The rendered pane already lays its content out from the correct edge; the
 * source pane ignored the setting entirely, so split mode showed the same
 * document LTR on one side and RTL on the other. Same resolver, so both panes
 * agree on what the document's direction is.
 */
const sourceDir = computed(() => resolveDirection(appearance.contentDirection, tabs.activeTab?.content ?? ''))

const container = ref<HTMLDivElement | null>(null)
let host: CodeMirrorHostHandle | null = null

// Onto this pane's root, where `sourcePane.css` reads it as the pad on
// CodeMirror's content box — the box "below the last line" lives on.
useTailSpaceApplication(() => container.value, () => props.tailSpacePx)
// The tab whose content the CodeMirror doc currently mirrors. Local edits are
// attributed to it, so a burst that fires right after a tab switch can never
// land on the wrong tab.
let mirroredTabId: string | null = null
// Our own entry in the source-pane registry, so teardown can withdraw it
// without clobbering a newer pane that mounted first during a hot swap.
let sourceHandle: SourceViewHandle | null = null
// The last programmatic write: the token that caused it and the offset it
// landed on. Its scroll event arrives later and is indistinguishable by shape
// from a user's, so the record is what lets onScroll tell them apart — matching
// the offset is what makes a write that never fired an event harmless instead
// of swallowing the user's next scroll.
let programWrite: { token: number; top: number } | null = null

function emitChange(text: string): void {
  const tab = mirroredTabId ? tabs.tabs.find((t) => t.id === mirroredTabId) : null
  if (!tab) return
  // Publish the raw text *and* record that the source pane authored it: while
  // this is the tab's content the rendered serializer's output is stale and
  // must not be written back over it.
  markSourceAuthored(text)
  tab.content = text
  tabs.markDirty(tab.id)
  tabs.scheduleAutosave(tab.id)
}

onMounted(() => {
  if (!container.value) return
  host = createCodeMirrorHost({
    doc: '',
    extensions: sourceExtensions({ lineNumbers: appearance.lineNumbers, softWrap: appearance.softWrap }),
    onChange: emitChange,
    onCreateEditor: (editorView) => {
      editorView.scrollDOM.addEventListener('scroll', onScroll, { passive: true })
    },
  })
  host.mount(container.value)
  // Read the live tab AFTER the host exists so a tab switch between setup and
  // mount (or during host construction) cannot be overwritten by a stale
  // snapshot captured before the watchers could apply.
  mirroredTabId = tabs.activeId
  host.setText(tabs.activeTab?.content ?? '')
  // Published for the mode-aware insert / toolbar routing and for the rendered
  // pane's "flush before you serialize" handshake: those run from services and
  // composables, which cannot reach a component ref.
  sourceHandle = {
    getView: () => host?.getView() ?? null,
    flush: () => {
      host?.flush()
    },
  }
  setSourceViewHandle(sourceHandle)
  window.addEventListener(OUTLINE_POSITION_REQUEST_EVENT, onOutlinePositionRequest)
  // A pane that appears after the outline (lazy source chunk, a mode switch)
  // has to tell it where the viewport is; no scroll event accompanies a mount.
  scheduleOutlinePosition()
})

// Hot-swap the source view layout when line-number / soft-wrap toggles change.
// codeMirrorHost.reconfigure wraps the whole extension set in a Compartment, so
// this re-applies the Markdown highlighting and search panel unchanged while
// only the layout extensions flip on/off.
watch(
  [() => appearance.lineNumbers, () => appearance.softWrap],
  () => {
    host?.reconfigure(sourceExtensions({ lineNumbers: appearance.lineNumbers, softWrap: appearance.softWrap }))
  },
)

watch(
  () => tabs.activeId,
  (id) => {
    if (!host) return
    // A report scheduled for the note being left must not land on the one
    // arriving; the new document's own position follows from its scroll.
    cancelOutlinePosition()
    // Flush the pending burst into the tab being LEFT before the mirror
    // moves on (this watcher runs before the content watcher below).
    host.flush()
    mirroredTabId = id
    host.setText(tabs.tabs.find((t) => t.id === id)?.content ?? '')
    // `setText` only recognises a document swap when the TEXT changes, so two
    // notes that happen to hold identical text are a swap it cannot see and it
    // leaves the previous note's undo entries reachable. Ctrl+Z in the new note
    // would then invert an edit made in the old one and autosave the result
    // into the new file. The tab change itself is the signal `setText` lacks,
    // so the stack is dropped here unconditionally (idempotent when `setText`
    // already did it).
    host.resetHistory()
    // The new note's first heading becomes the outline's current row without
    // waiting for a wheel: the source pane is the visible one, so its viewport
    // is the position the outline should show.
    void nextTick(scheduleOutlinePosition)
  },
)

/**
 * Mirror the tab's text into the CodeMirror document.
 *
 * A change of the SAME note's text (a disk reload, a history restore, a plugin
 * rewrite, or — in split mode — the rendered pane's own edits arriving back
 * through the tab) is applied as the smallest edit that produces the text, not
 * as the host's whole-document `setText`.
 *
 * Why that distinction is the difference between "the mirror" and "the reader
 * is thrown to the top": a whole-document replacement moves CodeMirror's scroll
 * anchor to position 0 (a position inside a replaced range maps to the start of
 * the replacement), so the view decides everything above the viewport is gone
 * and scrolls up — measured in the browser on a 9000px note: 4145px -> 115px.
 * In split mode the sync then reads that scroll as one the user made and eases
 * the OTHER pane to the top as well, which is the reported defect ("typing in
 * the rendered pane collapses both panes"). A minimal change maps every position
 * through itself — the scroll anchor included — so the reader does not move.
 *
 * The transaction carries the host's own semantics — the `ExternalChange`
 * annotation (so the host's listener does not echo this back as a local edit),
 * `addToHistory: false` and an isolation point (a text that arrived from
 * elsewhere is not an undo step) — and the host's `setText` still runs
 * afterwards, on a document that already holds the text, which is the host's
 * documented no-op path: it is what cancels a pending local burst and keeps
 * `lastEmitted` the host's business rather than this pane's.
 *
 * A document SWAP goes through the tab watcher below, which calls the host
 * directly: a different note's text must NOT keep this pane's position.
 */
watch(
  () => tabs.activeTab?.content,
  (content) => {
    if (content === undefined || !host) return
    const cm = host.getView()
    const change = cm ? mirrorChange(cm.state.doc.toString(), content) : null
    if (cm && change) {
      cm.dispatch({
        changes: change,
        annotations: [
          ExternalChange.of(true),
          Transaction.addToHistory.of(false),
          isolateHistory.of('full'),
        ],
      })
    }
    host.setText(content)
  },
)

// A body-size change is a CSS-variable change (the stylesheet reads the same
// tokens the rendered pane does), so nothing here reconfigures: CodeMirror's
// line heights are cached measurements, and the pane only has to tell it they are
// stale. A reconfigure would rebuild the view and take the caret, the selection,
// the undo history and the scroll position with it.
watch(
  [() => appearance.bodyFontSize, () => appearance.lineHeight],
  () => {
    host?.getView()?.requestMeasure()
  },
)

// The pane lives under v-show: re-measure once it becomes visible again so
// the CodeMirror layout (created while display:none) is correct.
watch(
  () => view.mode,
  async (mode) => {
    if (mode === 'rendered' || !host) return
    await nextTick()
    host.getView()?.requestMeasure()
  },
)

function onScroll(): void {
  const el = host?.getView()?.scrollDOM
  if (!el) return
  // Where this pane is, recorded whoever moved it: a mode switch reads the
  // memory to put the pane back, and a programmatic write moved it just as much
  // as a wheel did. Written before the echo check below, which decides only
  // whether this scroll is the USER's (a sync request) — not whether it counts
  // as position.
  view.syncScroll('source', el.scrollTop, scrollRange())
  // A programmatic scroll fires its scroll event asynchronously, and that event
  // is this pane's own echo — not a scroll the user made, so it must not become
  // a new sync request. The record holds the offset the engine kept, so its echo
  // matches exactly; anything else is the user, however close it lands.
  const written = programWrite
  programWrite = null
  if (written && el.scrollTop === written.top) return
  // The outline follows the READER, not the echo of the other pane's scroll in
  // split mode. Mount, a note switch, a mode switch and outline requests report
  // the positions a programmatic move produces.
  scheduleOutlinePosition()
  emit('user-scroll')
}

function getScrollTop(): number {
  return host?.getView()?.scrollDOM.scrollTop ?? 0
}

/** The pane's scrollable extent: 0 when the whole document fits. */
function getScrollRange(): number {
  return scrollRange()
}

/** Write an offset from outside, tagged with the sync token that caused it. The
 *  pane keeps the tag so its own scroll event can be recognised as an echo. */
function setScrollTop(top: number, token: number): void {
  const el = host?.getView()?.scrollDOM
  if (!el) return
  const clamped = Number.isFinite(top) ? Math.max(0, Math.min(top, scrollRange())) : 0
  el.scrollTop = clamped
  // Record what the engine ACCEPTED, not what was asked for: it snaps a scroll
  // offset to its own quantum (and clamps it to the range), so the requested
  // value can sit up to half a pixel from the one the write's scroll event will
  // report — a whole pixel on an engine that truncates. Reading the offset back
  // closes that gap, which is what lets onScroll compare exactly below.
  programWrite = { token, top: el.scrollTop }
}

/** The offset that puts the top of `line` (1-based, possibly fractional: 12.5 is
 *  halfway down the twelfth line's block) at the top of the viewport.
 *
 *  An integer line lands exactly where it always did — the fraction only ever
 *  subdivides the line's own block, and CodeMirror measures a wrapped line's
 *  block as one unit (see `lineBlockAt`), so the subdivision stays inside the
 *  line as drawn. */
function scrollTopForLine(line: number): number {
  const cm = host?.getView()
  if (!cm) return 0
  const doc = cm.state.doc
  const clamped = Math.max(1, Math.min(line, doc.lines))
  const start = Math.floor(clamped)
  const block = cm.lineBlockAt(doc.line(start).from)
  return Math.max(0, block.top + (clamped - start) * block.height)
}

/**
 * Put `line` at the top of the viewport, measured rather than estimated.
 *
 * `scrollTopForLine` turns a line into an offset through CodeMirror's height
 * map, and a document that has just been mirrored into the view (a mount, a note
 * switch, a reload) has not been measured yet: the map is then estimates, and a
 * wrapped paragraph's estimate is out by an order of magnitude — measured, a
 * restore landed at 3404px where the reader left 4793px. Reading the offset
 * inside a measure request makes it the layout's own answer: CodeMirror runs
 * that read after it has measured the document it is holding.
 *
 * The write is the pane's ordinary program write, so its echo is recognised
 * rather than reported as a scroll the user made (which would drag the other
 * pane with it in split mode).
 */
function setScrollTopForLine(line: number, token: number): void {
  const cm = host?.getView()
  if (!cm) return
  cm.requestMeasure({
    read: () => scrollTopForLine(line),
    write: (top: number) => setScrollTop(top, token),
  })
}

/**
 * The pane's scrollable extent — the tail included, since it is padding inside
 * the scroller and therefore part of what a wheel can reach. The split sync
 * writes inside this range, so a range with the tail subtracted back out put
 * the pane it moved one tail above the pane the user held: the two could not
 * meet at the bottom of a long document, in either direction.
 */
function scrollRange(): number {
  const el = host?.getView()?.scrollDOM
  if (!el) return 0
  return Math.max(0, el.scrollHeight - el.clientHeight)
}

function focus(): void {
  host?.getView()?.focus()
}

function getText(): string {
  return host?.flush() ?? ''
}

function getSourceView(): EditorView | null {
  return host?.getView() ?? null
}

/** The 1-based line number of the first content line currently visible, i.e.
 *  the one occupying the viewport's first pixel. The read is taken one pixel
 *  in because CodeMirror resolves a height landing exactly on a line's top to
 *  the line above it — which would report the line just scrolled past. */
function getVisibleUnit(): number | null {
  const cm = host?.getView()
  if (!cm) return null
  const block = cm.lineBlockAtHeight(Math.max(0, cm.scrollDOM.scrollTop + 1))
  if (!block) return null
  return cm.state.doc.lineAt(block.from).number
}

/**
 * The 1-based line at the top of the viewport, with how far into it the
 * viewport starts as a fraction — the document position this pane is showing,
 * in the only unit that means the same thing in the other pane.
 *
 * A mode switch has to name a position that survives the move: a pixel offset
 * is measured against this pane's layout and means nothing in a pane that lays
 * the same document out differently, while a source line is in the document's
 * own space. The fraction is what keeps a switch from jumping up to a whole
 * line — a wrapped paragraph occupies many pixel rows of one line, and rounding
 * there moves the user's place by however tall that line is.
 */
function getVisibleLine(): number {
  const cm = host?.getView()
  if (!cm) return 1
  // One pixel in, for the same reason as `getVisibleUnit`: CodeMirror resolves a
  // height landing exactly on a line's top to the line above it.
  const top = Math.max(0, cm.scrollDOM.scrollTop + 1)
  const block = cm.lineBlockAtHeight(top)
  if (!block) return 1
  const start = cm.state.doc.lineAt(block.from).number
  if (!(block.height > 0)) return start
  return start + Math.max(0, Math.min((top - block.top) / block.height, 1))
}

/** Put the caret at the start of `line` (1-based, floored) without moving the
 *  viewport: the pane a mode switch restores has its scroll written separately,
 *  and letting this one scroll too would fight it. */
function setCaretLine(line: number): void {
  const cm = host?.getView()
  if (!cm) return
  const doc = cm.state.doc
  const clamped = Math.max(1, Math.min(Math.floor(line), doc.lines))
  cm.dispatch({
    selection: { anchor: doc.line(clamped).from },
    scrollIntoView: false,
    // Placing the caret is not an edit: it must not become an undo step the
    // user has to press Ctrl+Z through.
    annotations: Transaction.addToHistory.of(false),
  })
}

/**
 * Toggle the split-drag measure suppression. While dragging, CodeMirror's
 * decoration plugin holds its stale set (see cmSourceView's measure gate) so
 * per-frame resize does not re-traverse visibleRanges + the syntax tree. When
 * the drag ends, one trailing measure restores a correct viewport.
 */
function setMeasureSuppressed(suppressed: boolean): void {
  if (suppressed === gateIsMeasureSuppressed()) return
  gateSetMeasureSuppressed(suppressed)
  if (!suppressed) host?.getView()?.requestMeasure()
}

defineExpose({
  setScrollTop,
  setScrollTopForLine,
  getScrollTop,
  getScrollRange,
  scrollTopForLine,
  focus,
  getText,
  getSourceView,
  getVisibleUnit,
  getVisibleLine,
  setCaretLine,
  setMeasureSuppressed,
})

onBeforeUnmount(() => {
  cancelOutlinePosition()
  window.removeEventListener(OUTLINE_POSITION_REQUEST_EVENT, onOutlinePositionRequest)
  host?.getView()?.scrollDOM.removeEventListener('scroll', onScroll)
  if (sourceHandle) releaseSourceViewHandle(sourceHandle)
  sourceHandle = null
  host?.destroy()
  host = null
})
</script>

<template>
  <div
    ref="container"
    class="source-pane"
    data-testid="source-pane"
    :dir="sourceDir"
  />
</template>

<style scoped src="../features/editor/styles/sourcePane.css"></style>
