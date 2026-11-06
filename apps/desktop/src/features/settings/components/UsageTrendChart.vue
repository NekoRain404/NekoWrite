<script setup lang="ts">
/**
 * The token curve, drawn as an inline SVG.
 *
 * A chart of thirty points does not need a charting library: adding one would
 * put a second rendering model, a second theme and a second set of accessibility
 * decisions in the bundle for one view. The geometry here is the whole job —
 * scale the window's largest day to the plot height, draw the area and line,
 * and let pointer/focus report the day under the cursor.
 */
import { computed, ref } from 'vue'
import { getLocale, t } from '../../../i18n'
import type { AiUsageTrendPoint } from '../../../services/ai-usage'

const props = defineProps<{ points: AiUsageTrendPoint[] }>()

const WIDTH = 360
const HEIGHT = 150
const PAD = 12

const max = computed(() => Math.max(1, ...props.points.map((point) => point.total)))
const count = computed(() => Math.max(1, props.points.length - 1))
const xFor = (index: number): number => PAD + (index / count.value) * (WIDTH - PAD * 2)
const yFor = (value: number): number => HEIGHT - PAD - (value / max.value) * (HEIGHT - PAD * 2)

const coordinates = computed(() =>
  props.points.map((point, index) => ({
    ...point,
    x: xFor(index),
    y: yFor(point.total),
  })),
)

const line = computed(() => coordinates.value.map((point) => `${point.x},${point.y}`).join(' '))
const area = computed(() => {
  const first = coordinates.value[0]
  const last = coordinates.value[coordinates.value.length - 1]
  if (!first || !last) return ''
  return `M ${first.x},${HEIGHT - PAD} L ${line.value.replaceAll(' ', ' L ')} L ${last.x},${HEIGHT - PAD} Z`
})

const labels = computed(() => {
  const list = props.points
  if (list.length === 0) return []
  const indexes = [0, Math.floor((list.length - 1) / 2), list.length - 1]
  return [...new Set(indexes)].map((index) => ({
    x: xFor(index),
    text: list[index]?.date.slice(5) ?? '',
  }))
})

const active = ref<number | null>(null)
const formatter = computed(() => new Intl.NumberFormat(getLocale()))

const activePoint = computed(() => (active.value === null ? null : coordinates.value[active.value]))
const tooltipStyle = computed(() => {
  const point = activePoint.value
  if (!point) return {}
  return {
    left: `${(point.x / WIDTH) * 100}%`,
    top: `${(point.y / HEIGHT) * 100}%`,
  }
})
</script>

<template>
  <div class="usage-chart">
    <svg
      :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
      role="img"
      :aria-label="t('settings.usage.trendAria', { days: points.length })"
      preserveAspectRatio="none"
    >
      <line
        v-for="ratio in [0, 0.5, 1]"
        :key="ratio"
        class="usage-grid"
        :x1="PAD"
        :x2="WIDTH - PAD"
        :y1="PAD + ratio * (HEIGHT - PAD * 2)"
        :y2="PAD + ratio * (HEIGHT - PAD * 2)"
      />
      <path
        class="usage-area"
        :d="area"
      />
      <polyline
        class="usage-line"
        :points="line"
      />
      <g
        v-for="(point, index) in coordinates"
        :key="point.date"
        class="usage-hit"
        tabindex="0"
        @mouseenter="active = index"
        @mouseleave="active = null"
        @focus="active = index"
        @blur="active = null"
      >
        <rect
          :x="point.x - (WIDTH - PAD * 2) / (coordinates.length * 2)"
          :y="PAD"
          :width="(WIDTH - PAD * 2) / coordinates.length"
          :height="HEIGHT - PAD * 2"
          fill="transparent"
        />
        <circle
          class="usage-dot"
          :cx="point.x"
          :cy="point.y"
          :r="active === index ? 3.5 : 0"
        />
        <title>{{ t('settings.usage.tooltip', { date: point.date, tokens: formatter.format(point.total), requests: point.requests }) }}</title>
      </g>
      <text
        v-for="label in labels"
        :key="label.text"
        class="usage-axis"
        :x="label.x"
        :y="HEIGHT - 1"
        text-anchor="middle"
      >{{ label.text }}</text>
    </svg>
    <div
      v-if="activePoint"
      class="usage-tooltip"
      :style="tooltipStyle"
      role="status"
    >
      {{ t('settings.usage.tooltip', {
        date: activePoint.date,
        tokens: formatter.format(activePoint.total),
        requests: activePoint.requests,
      }) }}
    </div>
  </div>
</template>

<style scoped>
.usage-chart {
  position: relative;
  width: 100%;
  height: 160px;
}
svg {
  display: block;
  width: 100%;
  height: 100%;
  overflow: visible;
}
.usage-grid {
  stroke: color-mix(in srgb, var(--app-border) 78%, transparent);
  stroke-width: 1;
  stroke-dasharray: 3 4;
}
.usage-area {
  fill: color-mix(in srgb, var(--app-accent) 14%, transparent);
}
.usage-line {
  fill: none;
  stroke: var(--app-accent);
  stroke-width: 2;
  stroke-linejoin: round;
  stroke-linecap: round;
}
.usage-dot {
  fill: var(--app-accent);
  stroke: var(--app-canvas);
  stroke-width: 1.5;
}
.usage-hit {
  outline: none;
  cursor: crosshair;
}
.usage-hit:focus-visible rect {
  stroke: var(--app-accent);
  stroke-width: 1;
}
.usage-axis {
  fill: var(--app-muted);
  font-size: 8px;
}
.usage-tooltip {
  position: absolute;
  transform: translate(-50%, -130%);
  padding: 4px 7px;
  border: 1px solid var(--app-border);
  border-radius: var(--app-radius-sm);
  background: var(--app-elevated);
  box-shadow: var(--app-shadow-card);
  color: var(--app-text);
  font-size: 10px;
  white-space: nowrap;
  pointer-events: none;
}
</style>
