<script setup lang="ts">
import { chordMatches } from '../services/keybindings'
import { useKeybindingsStore } from '../stores/keybindings'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useTabsStore } from '../stores/tabs'
import { useViewStore } from '../stores/view'
import { useFloatStore } from '../stores/float'
import { useAppearanceStore } from '../stores/appearance'
import { useDocumentListStore } from '../stores/document-list'
import { resolveDirection } from '../services/rtl'
import { parseOutline, type OutlineItem } from '../services/outline'
import { nearestHeadingIndex } from '../services/scroll-sync-anchors'
import { t } from '../i18n'
import { resolveLinkPath } from '../features/vault'
import { dirRelativeToVault } from '../features/notes'
import RenderSearchPanel from './RenderSearchPanel.vue'
import ImagePanel from '../ui/ImagePanel.vue'
import TableMenu from '../ui/TableMenu.vue'
import { useRenderedEditorStack } from '../features/editor'
// The same deep path `SourcePane` takes to this module: the feature's barrel is
// not part of this change, and both panes have to apply the one number the
// panel measured rather than each measuring its own scroller.
import { useTailSpaceApplication } from '../features/editor/composables/use-editor-tail-space'
const keybindings = useKeybindingsStore()

const tabs = useTabsStore()
const view = useViewStore()
const floatStore = useFloatStore()
const documentList = useDocumentListStore()
const appearance = useAppearanceStore()

const scrollEl = ref<HTMLElement | null>(null)
const editorEl = ref<HTMLElement | null>(null)

const props = defineProps<{
  /** The panel's trailing space in px, measured once on the box both panes are
   *  laid out in (see `useEditorTailSpace`) — one number for both panes, rather
   *  than each measuring its own scroller. */
  tailSpacePx: number
}>()

// On the content container, which is the box `renderedPane.css` pads and the
// one number it reads. The space is padding, never a paragraph, so nothing of
// it can reach the document.
useTailSpaceApplication(() => editorEl.value, () => props.tailSpacePx)

// Reported to the pane's parent (the editor pane), which owns the split-view
// scroll coordinator. Only the user's own scrolls are reported: the echo of a
// programmatic write is consumed inside the scroll controller.
const emit = defineEmits<{ 'user-scroll': [] }>()

// Base direction for the rendered content: the user's explicit override wins,
// otherwise the document text decides (Arabic/Hebrew -> rtl). Bound as `dir` on
// the pane root so the browser lays the note out from the correct edge.
const renderDir = computed(() => resolveDirection(appearance.contentDirection, tabs.activeTab?.content ?? ''))

// The pane is a thin orchestrator: it owns the template-bound DOM refs, its own
// reactive UI state and its delegated events. The editor itself — session,
// controller stack, mount/teardown contract and the store subscriptions that
// re-configure them — is the composable's, so it can be reasoned about without
// mounting a component. The two handlers below are handed back to it because
// they go on with the rest of the mount (see the composable).
const {
  editorForPanel,
  documentVersion,
  searchOpen,
  spellPopup,
  searchOverlay,
  externalSync,
  scrollSync,
  focus,
  wordCount,
  wordGoalMet,
  wordProgressPct,
} = useRenderedEditorStack({
  getScrollEl: () => scrollEl.value,
  getEditorEl: () => editorEl.value,
  handlers: { onEditorClick, onKeydown },
})

/**
 * The heading at the viewport's top, announced for the outline and the
 * titlebar's breadcrumb. `SourcePane.vue` spells out the same event: the two
 * panes and the two consumers share no module, because one side is the lazy
 * editor chunk and the other is the shell's first paint.
 */
const OUTLINE_POSITION_EVENT = 'nekowite:outline-position'
/** A consumer that has just mounted and needs the current position once. */
const OUTLINE_POSITION_REQUEST_EVENT = 'nekowite:outline-position-request'
/** One report per burst, not one per wheel event: each report measures every
 *  rendered heading, so a wheel burst would read the layout dozens of times to
 *  move a highlight the reader cannot follow anyway. Not a poll — nothing runs
 *  while the reader is still. */
const OUTLINE_POSITION_THROTTLE_MS = 80

interface OutlinePositionDetail {
  tabId: string
  pane: 'source' | 'rendered'
  item: OutlineItem | null
}

let outlineTimer: ReturnType<typeof setTimeout> | null = null
/** Parsed once per document text: a scroll burst re-uses the outline instead of
 *  re-parsing the whole note for every report. */
let outlineSource = ''
let outlineItems: OutlineItem[] = []

function outlineFor(content: string): OutlineItem[] {
  if (content !== outlineSource) {
    outlineSource = content
    outlineItems = parseOutline(content)
  }
  return outlineItems
}

/** The heading whose section holds `scrollTop`: heading offsets and the outline
 *  come from the DOM and from the text, so `nearestHeadingIndex` refuses the
 *  mapping when the two are out of step (a heading mid-render) rather than
 *  pointing at the wrong row. */
function activeOutlineItem(): OutlineItem | null {
  const items = outlineFor(tabs.activeTab?.content ?? '')
  if (items.length === 0) return null
  const index = nearestHeadingIndex(scrollSync.getHeadingTops(), scrollSync.getScrollTop(), items)
  return index === null ? null : items[index] ?? null
}

function publishOutlinePosition(): void {
  outlineTimer = null
  const tab = tabs.activeTab
  if (!tab || view.mode === 'source') return
  const item = activeOutlineItem()
  const detail: OutlinePositionDetail = {
    tabId: tab.id,
    pane: 'rendered',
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

onMounted(() => {
  window.addEventListener(OUTLINE_POSITION_REQUEST_EVENT, onOutlinePositionRequest)
  // A pane that appears after the outline has no scroll event to announce it.
  scheduleOutlinePosition()
})
onBeforeUnmount(() => {
  cancelOutlinePosition()
  window.removeEventListener(OUTLINE_POSITION_REQUEST_EVENT, onOutlinePositionRequest)
})

// The model is rebuilt asynchronously, so a note switch cannot report a heading
// on the flush that opened it. `documentVersion` is the pane's own signal that
// the arriving document is in the model; one report then seeds the outline and
// breadcrumb before the reader scrolls.
watch(
  () => documentVersion.value,
  () => scheduleOutlinePosition(),
)
watch(
  () => tabs.activeId,
  () => cancelOutlinePosition(),
)

function onScroll(): void {
  // Only the user's own scroll reports a position. In split mode the other
  // pane's scroll is echoed here programmatically; publishing from both panes
  // on every echo made the outline alternate between two headings that are a
  // line apart. Mount, document changes and the explicit request event cover
  // the positions a programmatic move produces.
  if (!scrollSync.onScroll()) return
  emit('user-scroll')
  scheduleOutlinePosition()
}

function onEditorClick(e: MouseEvent): void {
  const target = e.target as Element | null
  const anchor = target?.closest?.('a') as HTMLAnchorElement | null
  const href = anchor?.getAttribute('href') ?? ''
  if (anchor && href) {
    // Every in-document link is handled here, and the default is always
    // prevented: letting the webview follow a relative href would try to
    // navigate the app window itself.
    if (/^https?:\/\//i.test(href)) {
      e.preventDefault()
      e.stopPropagation()
      window.open(href, '_blank', 'noopener,noreferrer')
      return
    }
    if (href.startsWith('#')) {
      e.preventDefault()
      e.stopPropagation()
      scrollSync.scrollToHeading(href.slice(1))
      return
    }
    if (!/^[a-z][a-z0-9+.-]*:/i.test(href)) {
      // A same-vault reference (notes/other.md, ../a.md): open it as a tab.
      e.preventDefault()
      e.stopPropagation()
      void openLinkedNote(href)
      return
    }
    // Any other scheme (mailto:, asset:, a hand-written javascript:) is not
    // this pane's business — but it must not navigate the app either.
    e.preventDefault()
    e.stopPropagation()
    return
  }
  const span = target?.closest?.('.nkw-spell') as HTMLElement | null
  if (span) {
    e.preventDefault()
    e.stopPropagation()
    searchOverlay.openSpellPopup(span, e.clientX, e.clientY)
    return
  }
  if (spellPopup.value) {
    const hit = target?.closest?.('.nw-spell-popup')
    if (!hit) spellPopup.value = null
  }
}

/** Open a same-vault markdown reference in a new tab. */
async function openLinkedNote(href: string): Promise<void> {
  const vault = tabs.vault
  const notePath = tabs.activeTab?.path
  if (!vault || !notePath) return
  let decoded = href
  try {
    decoded = decodeURIComponent(href)
  } catch {
    // A malformed escape sequence: fall back to the raw href.
  }
  const resolved = resolveLinkPath(
    documentList.notes,
    vault,
    dirRelativeToVault(notePath, vault),
    decoded,
  )
  if (resolved) await tabs.openTab(resolved)
}

/**
 * A click in the trailing space — the content container's own padding, below
 * the last block — puts the caret at the document's end.
 *
 * The padding is outside `.ProseMirror`, so a click there reaches no editor
 * handler at all and the space would be dead: a patch of the panel that looks
 * like the note and swallows the click. `.self` is what keeps this off the
 * text: a click on a block has that block as its target, not the container.
 */
function onTailClick(): void {
  scrollSync.setCaretAtEnd()
  focus()
}

function onKeydown(e: KeyboardEvent): void {
  if (e.key === 'Escape' && floatStore.selectedId) {
    floatStore.select(null)
  }
  if (e.key === 'Escape' && (searchOpen.value || spellPopup.value)) {
    searchOpen.value = false
    spellPopup.value = null
    return
  }
  // Ctrl/Cmd+F opens the rendered-pane find panel. In source mode and when
  // focus is inside the CodeMirror host (split mode), leave the shortcut to
  // the source view's own search panel.
  if (chordMatches(e, keybindings.chordOf('editor.find'))) {
    if (view.mode === 'source') return
    const target = e.target as Element | null
    if (target && target.closest('.cm-editor')) return
    e.preventDefault()
    searchOpen.value = true
  }
}

// The scroll surface and the caret the pane's parent (the split-view
// coordinator, the handoff) drives through the template ref — see
// `RenderedPaneHandoff`. The caret is part of it because a mode switch carries
// both: the pane keeps its model across a switch, so a caret the source pane
// moved is a caret the rendered pane has to be told about.
defineExpose({
  getDocumentVersion: () => documentVersion.value,
  getScrollTop: scrollSync.getScrollTop,
  setCaretAtEnd: scrollSync.setCaretAtEnd,
  getScrollRange: scrollSync.getScrollRange,
  setScrollTop: scrollSync.setScrollTop,
  getHeadingTops: scrollSync.getHeadingTops,
  setScrollToLine: scrollSync.setScrollToLine,
  getCaretLine: scrollSync.getCaretLine,
  setCaretLine: scrollSync.setCaretLine,
  focus,
})
</script>

<template>
  <div
    ref="scrollEl"
    class="rendered-pane"
    :dir="renderDir"
    @scroll="onScroll"
    @focusin="externalSync.flushPendingSync()"
  >
    <div
      v-if="appearance.wordGoal > 0"
      class="nw-word-goal"
      :class="{ 'is-done': wordGoalMet }"
    >
      <span class="nw-word-goal-label">
        {{ t('settings.editor.wordGoalProgress', { current: wordCount, goal: appearance.wordGoal }) }}
      </span>
      <span class="nw-word-goal-track">
        <span
          class="nw-word-goal-fill"
          :style="{ width: `${wordProgressPct}%` }"
        />
      </span>
    </div>
    <RenderSearchPanel
      v-if="searchOpen"
      class="nw-render-search-host"
      @close="searchOverlay.closeSearch"
    />
    <div
      ref="editorEl"
      class="editor-container"
      @click.self="onTailClick"
    >
      <Transition name="image-panel">
        <ImagePanel
          v-if="editorForPanel"
          :editor="editorForPanel"
        />
      </Transition>
      <TableMenu
        v-if="editorForPanel"
        :editor="editorForPanel"
      />
    </div>
    <div
      v-if="spellPopup"
      class="nw-spell-popup"
      :style="{ left: `${spellPopup.x}px`, top: `${spellPopup.y}px` }"
      @click.stop
    >
      <div class="nw-spell-popup-title">
        {{ spellPopup.word }}
      </div>
      <div class="nw-spell-popup-label">
        {{ t('spell.suggestions') }}
      </div>
      <template v-if="spellPopup.suggestions.length">
        <button
          v-for="s in spellPopup.suggestions"
          :key="s"
          class="nw-spell-popup-item"
          type="button"
          @click="searchOverlay.handleSpellSuggestion(s)"
        >
          {{ s }}
        </button>
      </template>
      <div
        v-else
        class="nw-spell-popup-none"
      >
        {{ t('spell.noSuggestions') }}
      </div>
    </div>
  </div>
</template>

<style scoped src="../features/editor/styles/renderedPane.css"></style>
