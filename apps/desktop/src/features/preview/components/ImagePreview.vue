<script lang="ts">
/**
 * Geometry for "contain" fitting, kept as a pure function because the layout
 * facts it needs — the viewport's box and the image's intrinsic size — are not
 * produced under happy-dom, where every element measures zero. The component
 * feeds it real measurements; the test pins the arithmetic directly.
 *
 * The fitted scale never exceeds 1. "Fit to window" means shrink-to-fit: a
 * 16px favicon blown up to fill a 1200px pane reads as a bug, and 100% has to
 * keep meaning one image pixel per screen pixel so the toolbar's percentage is
 * honest.
 */
export function fitScale(
  viewportWidth: number,
  viewportHeight: number,
  imageWidth: number,
  imageHeight: number,
): number {
  if (viewportWidth <= 0 || viewportHeight <= 0 || imageWidth <= 0 || imageHeight <= 0) return 1
  return Math.min(1, viewportWidth / imageWidth, viewportHeight / imageHeight)
}

/** Zoom is a multiplier on the fitted scale. The floor lets the user pull a
 *  large image back to a thumbnail; the ceiling stops a stray click from
 *  handing the compositor an enormous layer. */
export const MIN_ZOOM = 0.25
export const MAX_ZOOM = 8

const ZOOM_STEP = 1.25

export function clampZoom(zoom: number): number {
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom))
}
</script>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Maximize, ZoomIn, ZoomOut } from 'lucide-vue-next'
import { t } from '../../../i18n'

const props = defineProps<{
  /** An `asset://` or `data:` URL. It is used verbatim: the host already serves
   *  it, and decoding it here would copy the bytes a third time. */
  src: string
  /** The file's display name, which also becomes the image's accessible name. */
  name: string
}>()

const viewportEl = ref<HTMLElement | null>(null)
const naturalWidth = ref(0)
const naturalHeight = ref(0)
const viewportWidth = ref(0)
const viewportHeight = ref(0)
const zoom = ref(1)
const failed = ref(false)

const hasImage = computed(() => naturalWidth.value > 0 && naturalHeight.value > 0)

const scale = computed(
  () =>
    fitScale(
      viewportWidth.value,
      viewportHeight.value,
      naturalWidth.value,
      naturalHeight.value,
    ) * zoom.value,
)

const percent = computed(() => Math.round(scale.value * 100))

/** The rendered box in device-independent pixels. Setting both dimensions keeps
 *  the aspect ratio exact, and an oversized box is what makes the viewport
 *  scroll instead of shrinking the image back. */
const imageStyle = computed(() => {
  if (!hasImage.value) return {}
  return {
    width: `${Math.max(1, Math.round(naturalWidth.value * scale.value))}px`,
    height: `${Math.max(1, Math.round(naturalHeight.value * scale.value))}px`,
  }
})

function measureViewport(): void {
  const el = viewportEl.value
  if (!el) return
  viewportWidth.value = el.clientWidth
  viewportHeight.value = el.clientHeight
}

let observer: ResizeObserver | null = null

onMounted(() => {
  measureViewport()
  // A ResizeObserver, not a resize listener plus a rAF loop: the pane changes
  // size with the window, the sidebar and the overlay itself, and this covers
  // all three without keeping an animation frame alive.
  if (typeof ResizeObserver === 'undefined' || !viewportEl.value) return
  observer = new ResizeObserver(measureViewport)
  observer.observe(viewportEl.value)
})

onBeforeUnmount(() => {
  observer?.disconnect()
  observer = null
})

function onLoad(event: Event): void {
  const image = event.target as HTMLImageElement
  naturalWidth.value = image.naturalWidth
  naturalHeight.value = image.naturalHeight
  failed.value = false
  // The first measurement often lands before the image has an intrinsic size,
  // so the fitted scale can only be computed once both numbers are known.
  measureViewport()
}

// A new URL is a new image: a previous decode failure must not hide it, and the
// fitted scale from the old document would be meaningless.
watch(
  () => props.src,
  () => {
    failed.value = false
    naturalWidth.value = 0
    naturalHeight.value = 0
    zoom.value = 1
  },
)

function zoomBy(factor: number): void {
  zoom.value = clampZoom(zoom.value * factor)
}

function resetZoom(): void {
  zoom.value = 1
}

const atMinZoom = computed(() => zoom.value <= MIN_ZOOM)
const atMaxZoom = computed(() => zoom.value >= MAX_ZOOM)
</script>

<template>
  <div class="image-preview">
    <div class="ip-toolbar">
      <button
        type="button"
        class="ip-button"
        data-test="preview-zoom-out"
        :title="t('preview.zoomOut')"
        :aria-label="t('preview.zoomOut')"
        :disabled="!hasImage || atMinZoom"
        @click="zoomBy(1 / ZOOM_STEP)"
      >
        <ZoomOut
          :size="14"
          :stroke-width="1.8"
        />
      </button>
      <span class="ip-percent">{{ t('preview.percent', { percent }) }}</span>
      <button
        type="button"
        class="ip-button"
        data-test="preview-zoom-in"
        :title="t('preview.zoomIn')"
        :aria-label="t('preview.zoomIn')"
        :disabled="!hasImage || atMaxZoom"
        @click="zoomBy(ZOOM_STEP)"
      >
        <ZoomIn
          :size="14"
          :stroke-width="1.8"
        />
      </button>
      <button
        type="button"
        class="ip-button"
        data-test="preview-zoom-reset"
        :title="t('preview.zoomReset')"
        :aria-label="t('preview.zoomReset')"
        :disabled="!hasImage"
        @click="resetZoom"
      >
        <Maximize
          :size="14"
          :stroke-width="1.8"
        />
      </button>
    </div>
    <div
      ref="viewportEl"
      class="ip-viewport"
    >
      <img
        v-if="!failed"
        class="ip-image"
        :src="src"
        :alt="name"
        :style="imageStyle"
        decoding="async"
        draggable="false"
        @load="onLoad"
        @error="failed = true"
      >
      <p
        v-else
        class="ip-error"
        role="alert"
      >
        {{ t('preview.imageFailed') }}
      </p>
    </div>
  </div>
</template>

<style scoped>
.image-preview {
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  color: var(--app-text);
  background: var(--app-canvas);
}
.ip-toolbar {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: flex-end;
  gap: 4px;
  padding: 6px 10px;
  background: var(--app-panel);
  border-bottom: 1px solid color-mix(in srgb, var(--app-border) 72%, transparent);
}
.ip-button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  padding: 0;
  color: var(--app-muted);
  background: none;
  border: 0;
  border-radius: var(--app-radius-sm);
  cursor: pointer;
  transition:
    color var(--app-motion-fast) var(--app-ease),
    background var(--app-motion-fast) var(--app-ease);
}
.ip-button:hover:not(:disabled) {
  color: var(--app-text);
  background: var(--app-accent-soft);
}
.ip-button:focus-visible {
  outline: 2px solid var(--app-accent);
  outline-offset: 1px;
}
.ip-button:disabled {
  cursor: default;
  opacity: 0.38;
}
.ip-percent {
  min-width: 44px;
  font-family: var(--app-mono-font);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
  color: var(--app-muted);
  text-align: center;
}
.ip-viewport {
  display: flex;
  flex: 1;
  min-height: 0;
  overflow: auto;
  overscroll-behavior: contain;
  background: var(--app-canvas);
}
/* Auto margins, not `justify-content: center`: when the image is larger than
   the viewport they collapse to zero, so the scroll origin stays reachable. */
.ip-image {
  flex: none;
  margin: auto;
  object-fit: contain;
  user-select: none;
}
.ip-error {
  margin: auto;
  padding: 24px;
  font-size: 13px;
  color: var(--app-muted);
}
</style>
