<script setup lang="ts">
/**
 * A PDF, read the way every other document is read: by scrolling.
 *
 * The viewer used to draw one page into one canvas and turn pages with a
 * button. That is a reader for a slide deck, not for a report: the wheel did
 * nothing past the first page, and the toolbar could only say "page 1 / 40"
 * while the other 39 were unreachable without clicking. Every page now has a
 * place in one scroll surface, and a page is drawn when it comes near the
 * viewport and released when it leaves.
 *
 * The lifecycle — worker, document, page proxies, render tasks, scroll range —
 * lives in `use-pdf-pages`; this file is the surface: the toolbar, the page
 * column and the canvases it hands to the engine.
 */
import { ChevronLeft, ChevronRight, Maximize2, ZoomIn, ZoomOut } from 'lucide-vue-next'
import { computed, ref } from 'vue'
import { t } from '../../../i18n'
import { usePdfPages, MAX_ZOOM, MIN_ZOOM, ZOOM_STEP } from '../composables/use-pdf-pages'

const props = defineProps<{
  /** An already-resolved `asset://` or `data:` URL. */
  src: string
  /** The file name, used as the scroll surface's accessible label. */
  name: string
}>()

const viewport = ref<HTMLElement | null>(null)
// The engine watches a ref so a new document can replace the old one without
// remounting this component.
const src = computed(() => props.src)

const {
  status,
  errorDetail,
  errorText,
  pageCount,
  currentPage,
  zoom,
  columnWidth,
  heights,
  tops,
  totalHeight,
  painted,
  inRange,
  setCanvas,
  goTo,
  zoomBy,
  fit,
  pageLabel,
} = usePdfPages(viewport, src)
</script>

<template>
  <div
    class="pdf-preview"
    data-test="pdf-preview"
    :data-status="status"
  >
    <div
      class="pdf-toolbar"
      role="toolbar"
      :aria-label="name"
    >
      <div class="pdf-group">
        <button
          type="button"
          class="pdf-btn"
          data-test="pdf-prev"
          :title="t('preview.previousPage')"
          :aria-label="t('preview.previousPage')"
          :disabled="status !== 'ready' || currentPage <= 1"
          @click="goTo(currentPage - 1)"
        >
          <ChevronLeft
            :size="15"
            :stroke-width="1.8"
          />
        </button>
        <span
          class="pdf-page-of"
          data-test="pdf-page-of"
        >{{ pageLabel }}</span>
        <button
          type="button"
          class="pdf-btn"
          data-test="pdf-next"
          :title="t('preview.nextPage')"
          :aria-label="t('preview.nextPage')"
          :disabled="status !== 'ready' || currentPage >= pageCount"
          @click="goTo(currentPage + 1)"
        >
          <ChevronRight
            :size="15"
            :stroke-width="1.8"
          />
        </button>
      </div>

      <div class="pdf-group">
        <button
          type="button"
          class="pdf-btn"
          data-test="pdf-zoom-out"
          :title="t('preview.zoomOut')"
          :aria-label="t('preview.zoomOut')"
          :disabled="status !== 'ready' || zoom <= MIN_ZOOM"
          @click="zoomBy(1 / ZOOM_STEP)"
        >
          <ZoomOut
            :size="15"
            :stroke-width="1.8"
          />
        </button>
        <span
          class="pdf-percent"
          data-test="pdf-percent"
        >{{ t('preview.percent', { percent: Math.round(zoom * 100) }) }}</span>
        <button
          type="button"
          class="pdf-btn"
          data-test="pdf-zoom-in"
          :title="t('preview.zoomIn')"
          :aria-label="t('preview.zoomIn')"
          :disabled="status !== 'ready' || zoom >= MAX_ZOOM"
          @click="zoomBy(ZOOM_STEP)"
        >
          <ZoomIn
            :size="15"
            :stroke-width="1.8"
          />
        </button>
        <button
          type="button"
          class="pdf-btn pdf-fit"
          data-test="pdf-fit"
          :class="{ active: zoom === 1 }"
          :title="t('preview.zoomReset')"
          :aria-label="t('preview.zoomReset')"
          :disabled="status !== 'ready'"
          @click="fit"
        >
          <Maximize2
            :size="14"
            :stroke-width="1.8"
          />
          <span>{{ t('preview.zoomReset') }}</span>
        </button>
      </div>
    </div>

    <div
      ref="viewport"
      class="pdf-viewport"
      data-test="pdf-viewport"
    >
      <div
        v-if="status === 'loading'"
        class="pdf-state"
        data-test="pdf-loading"
        role="status"
      >
        {{ t('preview.loading') }}
      </div>
      <div
        v-else-if="status === 'error'"
        class="pdf-state pdf-error"
        data-test="pdf-error"
        role="alert"
      >
        <span>{{ errorText }}</span>
        <span
          v-if="errorDetail"
          class="pdf-error-detail"
          data-test="pdf-error-detail"
        >{{ errorDetail }}</span>
      </div>
      <div
        v-if="pageCount > 0 && status !== 'error'"
        class="pdf-pages"
        :style="{ width: `${columnWidth}px`, height: `${totalHeight}px` }"
        role="document"
        :aria-label="name"
      >
        <div
          v-for="index in pageCount"
          :key="index"
          class="pdf-page"
          :data-page="index"
          :style="{ top: `${tops[index - 1] ?? 0}px`, height: `${heights[index - 1] ?? 0}px` }"
        >
          <canvas
            v-if="inRange(index - 1)"
            :ref="(element) => setCanvas(index - 1, element as Element | null)"
            class="pdf-canvas"
            data-test="pdf-canvas"
            role="img"
            :aria-label="`${name} — ${index} / ${pageCount}`"
          />
          <div
            v-if="!painted.has(index - 1)"
            class="pdf-skeleton"
            aria-hidden="true"
          />
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.pdf-preview {
  display: flex;
  flex: 1 1 auto;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: var(--app-canvas);
  color: var(--app-text);
}
.pdf-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex: none;
  padding: 6px 10px;
  border-bottom: 1px solid var(--app-border);
  background: color-mix(in srgb, var(--app-panel) 72%, transparent);
}
.pdf-group {
  display: flex;
  align-items: center;
  gap: 3px;
  min-width: 0;
}
.pdf-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  height: 26px;
  min-width: 26px;
  padding: 0 6px;
  border: 1px solid transparent;
  border-radius: var(--app-radius-sm);
  background: transparent;
  color: var(--app-muted);
  font-family: var(--app-font);
  font-size: 11px;
  cursor: pointer;
  transition: background var(--app-motion-fast) var(--app-ease),
    color var(--app-motion-fast) var(--app-ease),
    border-color var(--app-motion-fast) var(--app-ease);
}
.pdf-btn:hover:not(:disabled) {
  background: var(--app-elevated);
  border-color: var(--app-border);
  color: var(--app-text);
}
.pdf-btn:focus-visible {
  outline: 2px solid var(--app-accent);
  outline-offset: 1px;
}
.pdf-btn:disabled {
  opacity: 0.45;
  cursor: default;
}
.pdf-btn.active {
  background: var(--app-accent-soft);
  color: var(--app-text);
}
.pdf-fit {
  padding: 0 8px;
}
.pdf-page-of,
.pdf-percent {
  min-width: 68px;
  color: var(--app-muted);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
  text-align: center;
  white-space: nowrap;
}
.pdf-viewport {
  position: relative;
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  overscroll-behavior: contain;
  /* Horizontal only. The vertical space lives in the page offsets themselves
     (`pdf-geometry`), so a page's top is a scroll position. */
  padding: 0 16px;
}
.pdf-state {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: var(--app-canvas);
  color: var(--app-muted);
  font-size: 12px;
  text-align: center;
}
.pdf-error {
  color: var(--app-danger);
}
.pdf-error-detail {
  display: block;
  margin-top: 6px;
  color: var(--app-muted);
  font-size: .92em;
  overflow-wrap: anywhere;
}
.pdf-pages {
  position: relative;
  margin: 0 auto;
}
.pdf-page {
  position: absolute;
  left: 0;
  right: 0;
}
.pdf-canvas {
  display: block;
  width: 100%;
  height: 100%;
  border-radius: var(--app-radius-sm);
  background: var(--app-elevated);
  box-shadow: var(--app-shadow-card);
}
.pdf-skeleton {
  position: absolute;
  inset: 0;
  border-radius: var(--app-radius-sm);
  background: color-mix(in srgb, var(--app-elevated) 70%, transparent);
  pointer-events: none;
}
</style>
