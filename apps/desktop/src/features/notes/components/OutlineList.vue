<script setup lang="ts">
/**
 * The outline of the open note: one row per heading, indented by its level.
 *
 * The headings are parsed elsewhere (`useNoteList`), so this component never
 * looks at markdown: it renders what it is given and reports which heading the
 * user picked. Its rows are siblings of the panel's body, not wrapped in an
 * element, so the body's own layout and its `:first-child` rules still apply.
 *
 * Which heading is current is measured by the editor panes, which are the only
 * things that can see the document's layout. Each pane publishes the heading
 * its viewport is showing on a window event as it scrolls (see
 * `SourcePane.vue` / `RenderedPane.vue`); this component only listens, so the
 * outline does not have to reach into the editor or poll it every frame.
 */
import { nextTick, onBeforeUnmount, onMounted, ref, watch, type ComponentPublicInstance } from 'vue'
import { t } from '../../../i18n'
import type { OutlineItem } from '../../../services/outline'

/**
 * The position event both panes publish. The name is repeated in the two panes
 * rather than exported from a shared module: the panes are in the editor's
 * chunk, while this component is on the shell's first-load path, and a module
 * shared between them would pull one into the other.
 */
const OUTLINE_POSITION_EVENT = 'nekowite:outline-position'
/** The outline can be opened long after the last scroll event. On mount it asks
 *  the panes for their current position; they answer on the event above. */
const OUTLINE_POSITION_REQUEST_EVENT = 'nekowite:outline-position-request'

interface OutlinePositionDetail {
  /** The document the position was measured in, for consumers that can check. */
  tabId: string
  pane: 'source' | 'rendered'
  /** The heading at the viewport's top, or null when the document has none. */
  item: OutlineItem | null
}

const props = defineProps<{
  items: OutlineItem[]
  /** Whether a note is open at all — without one there is nothing to outline. */
  noteOpen: boolean
}>()

const emit = defineEmits<{
  (e: 'jump', line: number, index: number): void
}>()

/** The row of the heading the workspace is showing. */
const activeIndex = ref<number | null>(null)
/** The rendered row elements, by outline index, for the scroll-into-view. */
const rowEls = new Map<number, HTMLElement>()

function setRowEl(index: number, el: Element | ComponentPublicInstance | null): void {
  if (el instanceof HTMLElement) rowEls.set(index, el)
  else rowEls.delete(index)
}

function onOutlinePosition(event: Event): void {
  if (!props.noteOpen) return
  const detail = (event as CustomEvent<OutlinePositionDetail>).detail
  if (!detail) return
  const reported = detail.item
  if (!reported) {
    activeIndex.value = null
    return
  }
  // Only highlight a heading this outline actually has. A pane can report a
  // position from the document it is leaving for one flush; matching the index
  // against the rows on screen keeps the stale one from lighting a wrong row.
  const match = props.items.find(
    (item) => item.index === reported.index && item.line === reported.line,
  )
  activeIndex.value = match ? match.index : null
}

/** A comparable identity for an outline: a re-parse of the same headings is
 *  the same outline, while a different document (or an edited heading) is not. */
function outlineSignature(items: OutlineItem[]): string {
  return items.map((item) => `${item.index}:${item.level}:${item.line}:${item.text}`).join('\n')
}

watch(
  () => props.items,
  (items, previous) => {
    // A tab switch parses the arriving document into a new array. Reset so the
    // previous note's highlight cannot survive on a row with the same index.
    // A content edit that leaves the headings alone keeps the current row.
    if (outlineSignature(items) !== outlineSignature(previous ?? [])) activeIndex.value = null
  },
)

watch(
  () => props.noteOpen,
  (open) => {
    if (!open) activeIndex.value = null
  },
)

// Keep the current row visible as the reader scrolls the document. `nearest`
// leaves a row that is already in view alone (and does nothing when the panel
// is not the scroll container), so this cannot fight the wheel.
watch(activeIndex, async (index) => {
  if (index === null) return
  await nextTick()
  const row = rowEls.get(index)
  if (row && typeof row.scrollIntoView === 'function') {
    row.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }
})

function requestOutlinePosition(): void {
  if (!props.noteOpen) return
  window.dispatchEvent(new Event(OUTLINE_POSITION_REQUEST_EVENT))
}

onMounted(() => {
  window.addEventListener(OUTLINE_POSITION_EVENT, onOutlinePosition)
  // The panel may be opened after the reader has scrolled far into the note,
  // and no scroll event is coming; ask once the mount has settled.
  void nextTick(requestOutlinePosition)
})
onBeforeUnmount(() => {
  window.removeEventListener(OUTLINE_POSITION_EVENT, onOutlinePosition)
})
</script>

<template>
  <template v-if="props.noteOpen">
    <button
      v-for="item in props.items"
      :key="item.index"
      :ref="(el) => setRowEl(item.index, el)"
      class="outline-item"
      :class="{ 'is-active': item.index === activeIndex }"
      :data-active="item.index === activeIndex ? 'true' : undefined"
      :aria-current="item.index === activeIndex ? 'location' : undefined"
      :style="{ paddingLeft: `${8 + Math.max(0, item.level - 1) * 12}px` }"
      :title="t('notelist.jumpLine', { n: item.line + 1 })"
      @click="emit('jump', item.line, item.index)"
    >
      <span class="outline-mark" />
      <span class="outline-text">{{ item.text || t('notelist.outlineHeading') }}</span>
    </button>
    <p
      v-if="props.items.length === 0"
      class="nl-empty-hint"
    >
      {{ t('notelist.outlineEmpty') }}
    </p>
  </template>
  <p
    v-else
    class="nl-empty-hint"
  >
    {{ t('notelist.openNoteOutline') }}
  </p>
</template>

<style scoped>
/* `.nl-empty-hint` is restated in NoteListContent and LinkList: a scoped block
   belongs to the component that renders the element, and the rule is too small
   to belong in the shared stylesheet. */
.nl-empty-hint {
  margin: 0;
  padding: 10px 6px;
  font-size: 11.5px;
  line-height: 1.6;
  color: var(--app-muted);
  text-align: center;
}

.outline-item {
  display: grid;
  grid-template-columns: 3px minmax(0, 1fr);
  align-items: center;
  gap: 7px;
  min-height: 30px;
  padding: 0 8px 0 8px;
  border: none;
  border-radius: var(--app-radius-sm);
  background: transparent;
  text-align: left;
  cursor: pointer;
  transition: background var(--app-motion-fast) var(--app-ease);
}
.outline-item:hover {
  background: color-mix(in srgb, var(--app-elevated) 66%, transparent);
}
/* The section the workspace is showing. The same three-mark geometry as hover,
   one step stronger: a tinted row, a solid mark and full-strength text, so the
   current heading reads as the outline's selection rather than another hover. */
.outline-item.is-active {
  background: color-mix(in srgb, var(--app-accent) 13%, transparent);
}
.outline-item.is-active .outline-mark {
  background: var(--app-accent);
}
.outline-item.is-active .outline-text {
  color: var(--app-text);
}
.outline-item:focus-visible {
  outline: 2px solid var(--app-accent);
  outline-offset: 1px;
}
.outline-mark {
  width: 3px;
  height: 12px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--app-accent) 55%, transparent);
}
.outline-text {
  min-width: 0;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  font-size: 12px;
  color: color-mix(in srgb, var(--app-text) 80%, var(--app-muted));
}
.outline-item:hover .outline-text {
  color: var(--app-text);
}
</style>
