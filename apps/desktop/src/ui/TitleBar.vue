<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { getWindowControls } from '../platform/window'
import { Copy, Minus, PanelLeftClose, PanelLeftOpen, Square, X } from 'lucide-vue-next'
import { t } from '../i18n'
import { directorySegments } from '../app/tab-meta'
import { useDocumentListStore } from '../stores/document-list'
import { useViewStore } from '../stores/view'

const props = defineProps<{
  sidebarVisible: boolean
  title: string
  subtitle: string
}>()

const emit = defineEmits<{
  (e: 'toggle-sidebar'): void
}>()

/**
 * The current heading, published by whichever editor pane is scrolling.
 *
 * The titlebar is outside the editor, and the shell already gives it the
 * document's directory; the heading is the one piece of the breadcrumb only the
 * panes can measure. They announce it on the same window event the outline
 * listens to, so the bar does not need a prop threaded through App → AppShell
 * for a value that changes on every wheel tick.
 */
const OUTLINE_POSITION_EVENT = 'nekowite:outline-position'

interface OutlinePositionDetail {
  tabId: string
  pane: 'source' | 'rendered'
  item: { index: number; line: number; text: string; level: number } | null
}

interface HeadingSegment {
  index: number
  line: number
  text: string
  level: number
}

const heading = ref<HeadingSegment | null>(null)
/** Whether a pane has reported the current document yet. Before the first
 *  report the filename is the honest fallback; after a report that says "no
 *  headings", showing it again would contradict the pane. */
const positionKnown = ref(false)

const dirs = computed(() => directorySegments(props.subtitle))
/** `activeTabTitle` labels a tab with no path with this same placeholder; a
 *  document that has never been named keeps that label instead of a heading. */
const untitled = computed(
  () => props.subtitle === '' && props.title === t('tabs.untitled'),
)
const headingText = computed(() => {
  if (untitled.value || !heading.value) return ''
  return heading.value.text || t('notelist.outlineHeading')
})
const headingTitle = computed(() =>
  heading.value ? t('notelist.jumpLine', { n: heading.value.line + 1 }) : '',
)
/** The filename stands in until the document's first heading is known — and
 *  for a document with no path, which has no heading to name it. A document
 *  that reported "no headings" shows only its directories. */
const showFallbackTitle = computed(
  () => untitled.value || (!heading.value && (dirs.value.length === 0 || !positionKnown.value)),
)

function onOutlinePosition(event: Event): void {
  const detail = (event as CustomEvent<OutlinePositionDetail>).detail
  if (!detail) return
  const next = detail.item
  heading.value =
    next &&
    Number.isFinite(next.index) &&
    Number.isFinite(next.line) &&
    Number.isFinite(next.level)
      ? { index: next.index, line: next.line, text: next.text, level: next.level }
      : null
  positionKnown.value = true
}

/** A different document starts with no heading and no report; its own panes
 *  will supply both once they have measured it. */
watch([() => props.title, () => props.subtitle], () => {
  heading.value = null
  positionKnown.value = false
})

/** The breadcrumb's directory segments reuse the sidebar's “folders” view —
 *  the same action its navigation entry runs. Opening the sidebar too when it
 *  is collapsed is what makes the click land somewhere the user can see. */
function openFolderView(): void {
  useDocumentListStore().setListView('folders')
  if (!props.sidebarVisible) emit('toggle-sidebar')
}

/** The outline's own jump: the same store request its rows emit, so a heading
 *  picked here lands through the one consumer that knows how each pane moves. */
function jumpToHeading(): void {
  const item = heading.value
  if (!item || untitled.value) return
  useViewStore().requestOutlineTarget({ line: item.line, index: item.index })
}

onMounted(() => window.addEventListener(OUTLINE_POSITION_EVENT, onOutlinePosition))
onBeforeUnmount(() => window.removeEventListener(OUTLINE_POSITION_EVENT, onOutlinePosition))

const inTauri = typeof (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ !== 'undefined'
const maximized = ref(false)
let unlistenResized: (() => void) | null = null

async function refreshMaximized(): Promise<void> {
  if (!inTauri) return
  try {
    maximized.value = await getWindowControls().isMaximized()
  } catch {
    maximized.value = false
  }
}

function minimize(): void {
  if (!inTauri) return
  void getWindowControls().minimize().catch(() => undefined)
}

function toggleMaximize(): void {
  if (!inTauri) return
  void getWindowControls().toggleMaximize().catch(() => undefined)
}

function close(): void {
  if (!inTauri) return
  // User clicked the explicit X. Prefer the normal close path so dirty tabs can
  // flush, but an unexpected IPC/close failure must never leave the app unable
  // to exit; the native destroy is the final escape hatch.
  void getWindowControls().close().catch(() => {
    void getWindowControls().destroy().catch(() => undefined)
  })
}

function isTitlebarInteractive(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false
  if (target instanceof HTMLElement && target.isContentEditable) return true
  return target.closest(
    'button, a, input, select, textarea, label, summary, [role="button"], [role="link"]',
  ) !== null
}

function onTitlebarMouseDown(event: MouseEvent): void {
  if (!inTauri || event.button !== 0 || event.detail !== 1) return
  if (isTitlebarInteractive(event.target)) return
  event.preventDefault()
  void getWindowControls().startDragging().catch(() => undefined)
}

function onTitlebarDoubleClick(event: MouseEvent): void {
  if (!inTauri) return
  if (isTitlebarInteractive(event.target)) return
  toggleMaximize()
}

onMounted(async () => {
  if (!inTauri) return
  await refreshMaximized()
  try {
    unlistenResized = await getWindowControls().onResized(() => {
      void refreshMaximized()
    })
  } catch {
    unlistenResized = null
  }
})

onBeforeUnmount(() => {
  unlistenResized?.()
  unlistenResized = null
})
</script>

<template>
  <header
    class="titlebar"
    @mousedown="onTitlebarMouseDown"
    @dblclick="onTitlebarDoubleClick"
  >
    <div class="tb-left">
      <button
        class="tb-btn"
        :title="props.sidebarVisible ? t('titlebar.collapseSidebar') : t('titlebar.expandSidebar')"
        @click="emit('toggle-sidebar')"
      >
        <PanelLeftClose
          v-if="props.sidebarVisible"
          :size="16"
          :stroke-width="1.8"
        />
        <PanelLeftOpen
          v-else
          :size="16"
          :stroke-width="1.8"
        />
      </button>
      <span class="tb-app">NekoWite</span>
    </div>

    <div class="tb-center">
      <nav
        class="tb-crumbs"
        :aria-label="t('notelist.breadcrumbLabel')"
      >
        <template
          v-for="(dir, i) in dirs"
          :key="`${i}-${dir}`"
        >
          <span
            v-if="i > 0"
            class="tb-sep"
            aria-hidden="true"
          >/</span>
          <button
            type="button"
            class="tb-crumb tb-crumb-dir"
            :title="t('notelist.openFolderView')"
            @click="openFolderView"
          >
            {{ dir }}
          </button>
        </template>
        <template v-if="headingText">
          <span
            v-if="dirs.length > 0"
            class="tb-sep"
            aria-hidden="true"
          >/</span>
          <button
            type="button"
            class="tb-crumb tb-crumb-heading"
            :title="headingTitle"
            @click="jumpToHeading"
          >
            {{ headingText }}
          </button>
        </template>
        <span
          v-else-if="showFallbackTitle"
          class="tb-title"
          :title="props.title"
        >{{ props.title }}</span>
      </nav>
    </div>

    <div class="tb-right">
      <button
        v-if="inTauri"
        class="tb-window-btn"
        :title="t('titlebar.minimize')"
        @click="minimize"
      >
        <Minus
          :size="16"
          :stroke-width="1.8"
        />
      </button>
      <button
        v-if="inTauri"
        class="tb-window-btn"
        :title="maximized ? t('titlebar.restore') : t('titlebar.maximize')"
        @click="toggleMaximize"
      >
        <Copy
          v-if="maximized"
          :size="14"
          :stroke-width="1.8"
        />
        <Square
          v-else
          :size="14"
          :stroke-width="1.8"
        />
      </button>
      <button
        v-if="inTauri"
        class="tb-window-btn tb-window-close"
        :title="t('titlebar.close')"
        @click="close"
      >
        <X
          :size="16"
          :stroke-width="1.8"
        />
      </button>
    </div>
  </header>
</template>

<style scoped>
.titlebar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  height: var(--app-titlebar-height);
  flex: none;
  padding: 0 10px 0 12px;
  border-bottom: 1px solid var(--app-border);
  background: color-mix(in srgb, var(--app-elevated) 68%, var(--app-canvas));
  user-select: none;
}
.tb-left {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.tb-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  height: 30px;
  padding: 0;
  border: none;
  border-radius: var(--app-radius-sm);
  background: transparent;
  color: var(--app-muted);
  cursor: pointer;
  transition: background var(--app-motion-fast) var(--app-ease),
              color var(--app-motion-fast) var(--app-ease);
}
.tb-btn:hover {
  color: var(--app-text);
  background: color-mix(in srgb, var(--app-elevated) 62%, transparent);
}

.tb-app {
  font-size: 12px;
  font-weight: 600;
  letter-spacing: -0.01em;
  color: var(--app-muted);
  white-space: nowrap;
}

.tb-center {
  display: flex;
  align-items: center;
  min-width: 0;
  flex: 1;
  justify-content: center;
}
/* The breadcrumb is one line that gives way from its left edge: a long folder
   chain shrinks and clips first, while the heading keeps enough width to stay
   readable. The container is the drag zone, so its children are the only
   interactive parts and must be actual controls. */
.tb-crumbs {
  display: flex;
  align-items: baseline;
  gap: 4px;
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
}
.tb-sep {
  flex: none;
  font-size: 10px;
  color: var(--app-muted);
}
.tb-crumb {
  min-width: 0;
  padding: 0 2px;
  border: none;
  border-radius: var(--app-radius-sm);
  background: transparent;
  font: inherit;
  font-size: 12px;
  color: var(--app-muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  cursor: pointer;
  transition: color var(--app-motion-fast) var(--app-ease),
              background var(--app-motion-fast) var(--app-ease);
}
.tb-crumb:hover {
  color: var(--app-text);
  background: color-mix(in srgb, var(--app-elevated) 62%, transparent);
}
.tb-crumb:focus-visible {
  outline: 2px solid var(--app-accent);
  outline-offset: 1px;
}
.tb-crumb-dir {
  flex: 0 1 auto;
  max-width: 14vw;
}
.tb-crumb-heading {
  flex: 0 0 auto;
  max-width: 40vw;
  font-size: 13px;
  font-weight: 600;
  letter-spacing: -0.01em;
  color: var(--app-text);
}
.tb-title {
  min-width: 0;
  font-size: 13px;
  font-weight: 600;
  letter-spacing: -0.01em;
  color: var(--app-text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 40vw;
}

.tb-right {
  display: flex;
  align-items: center;
  gap: 2px;
  min-width: 0;
}
.tb-window-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 30px;
  padding: 0;
  border: none;
  border-radius: var(--app-radius-sm);
  background: transparent;
  color: var(--app-muted);
  cursor: pointer;
  transition: background var(--app-motion-fast) var(--app-ease),
              color var(--app-motion-fast) var(--app-ease);
}
.tb-window-btn:hover {
  color: var(--app-text);
  background: color-mix(in srgb, var(--app-elevated) 62%, transparent);
}
.tb-window-btn:active {
  background: color-mix(in srgb, var(--app-elevated) 40%, transparent);
}
.tb-window-close:hover {
  background: color-mix(in srgb, var(--app-danger) 18%, transparent);
  color: var(--app-danger);
}

/* The bar's four controls — the sidebar toggle and the three window buttons — are tab stops,
   and until now the only ring any of them had was the engine's own: five pixels of the user
   agent's blue, a colour nothing else in this product draws. The rule is the app's other
   thirty-pixel icon buttons' rule (.chat-tool, .rail-tab) — two pixels of accent at a one-pixel
   offset — and the bar's own padding (10px right, 12px left) is room for it, so nothing about
   the buttons' geometry changes. The close button is in the same selector because it is the
   same kind of control: it differs in hover colour, which is a colour and not a ring. */
.tb-btn:focus-visible,
.tb-window-btn:focus-visible {
  outline: 2px solid var(--app-accent);
  outline-offset: 1px;
}
</style>
