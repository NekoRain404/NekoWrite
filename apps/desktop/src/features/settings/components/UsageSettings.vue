<script setup lang="ts">
/**
 * Token usage: what this machine has spent, what the last month looked like,
 * and which models it went to.
 *
 * The ledger (`services/ai-usage.ts`) already aggregates by day and model; this
 * component is the read-only projection plus a confirmed clear. It re-reads on
 * every ledger change, so a request that finishes while the page is open moves
 * the curve without a reload.
 */
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { BarChart3, Trash2 } from 'lucide-vue-next'
import { getLocale, t } from '../../../i18n'
import {
  clearAiUsage,
  onAiUsageChanged,
  snapshotAiUsage,
  type AiUsageSnapshot,
} from '../../../services/ai-usage'
import UsageTrendChart from './UsageTrendChart.vue'

const snapshot = ref<AiUsageSnapshot>(snapshotAiUsage())
const confirming = ref(false)
let stopListening: (() => void) | null = null

function refresh(): void {
  snapshot.value = snapshotAiUsage()
}

onMounted(() => { stopListening = onAiUsageChanged(refresh) })
onBeforeUnmount(() => { stopListening?.(); stopListening = null })

const formatter = computed(() => new Intl.NumberFormat(getLocale()))
const number = (value: number): string => formatter.value.format(value)
const percent = (share: number): string => `${Math.round(share * 100)}%`

const topModels = computed(() => snapshot.value.models.slice(0, 8))

function clear(): void {
  if (!confirming.value) {
    confirming.value = true
    return
  }
  clearAiUsage()
  confirming.value = false
}
</script>

<template>
  <section class="settings-section usage-settings">
    <div class="usage-head">
      <div>
        <span class="settings-label">{{ t('settings.usage.title') }}</span>
        <p class="settings-note">
          {{ t('settings.usage.hint') }}
        </p>
      </div>
      <BarChart3
        :size="18"
        :stroke-width="1.6"
        class="usage-head-icon"
      />
    </div>

    <div
      v-if="!snapshot.hasData"
      class="usage-empty"
      data-test="usage-empty"
    >
      <p class="usage-empty-title">
        {{ t('settings.usage.noData') }}
      </p>
      <p class="settings-note">
        {{ t('settings.usage.noDataHint') }}
      </p>
    </div>

    <template v-else>
      <div
        class="usage-cards"
        data-test="usage-summary"
      >
        <div class="usage-card">
          <span class="usage-card-label">{{ t('settings.usage.requests') }}</span>
          <strong>{{ number(snapshot.allTime.requests) }}</strong>
        </div>
        <div class="usage-card">
          <span class="usage-card-label">{{ t('settings.usage.tokens') }}</span>
          <strong>{{ number(snapshot.allTime.total) }}</strong>
        </div>
        <div class="usage-card">
          <span class="usage-card-label">{{ t('settings.usage.promptTokens') }}</span>
          <strong>{{ number(snapshot.allTime.prompt) }}</strong>
        </div>
        <div class="usage-card">
          <span class="usage-card-label">{{ t('settings.usage.completionTokens') }}</span>
          <strong>{{ number(snapshot.allTime.completion) }}</strong>
        </div>
      </div>

      <div class="usage-section">
        <span class="settings-label">{{ t('settings.usage.trendTitle') }}</span>
        <UsageTrendChart :points="snapshot.trend" />
      </div>

      <div class="usage-section">
        <span class="settings-label">{{ t('settings.usage.modelTitle') }}</span>
        <table
          class="usage-table"
          data-test="usage-models"
        >
          <thead>
            <tr>
              <th>{{ t('settings.usage.colModel') }}</th>
              <th class="num">
                {{ t('settings.usage.colRequests') }}
              </th>
              <th class="num">
                {{ t('settings.usage.colTokens') }}
              </th>
              <th class="share">
                {{ t('settings.usage.colShare') }}
              </th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="row in topModels"
              :key="`${row.provider}/${row.model}`"
            >
              <td>
                <span class="usage-model">{{ row.model }}</span>
                <span class="usage-provider">{{ row.provider === 'unknown' ? t('settings.usage.unknownModel') : row.provider }}</span>
              </td>
              <td class="num">
                {{ number(row.requests) }}
              </td>
              <td class="num">
                {{ number(row.total) }}
              </td>
              <td class="share">
                <span class="usage-share-track"><span :style="{ width: percent(row.share) }" /></span>
                <span class="usage-share-value">{{ percent(row.share) }}</span>
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <p
        v-if="snapshot.unknownRequests > 0"
        class="settings-note usage-unknown"
        data-test="usage-unknown"
      >
        {{ t('settings.usage.unknownRequests') }}: {{ number(snapshot.unknownRequests) }} — {{ t('settings.usage.unknownHint') }}
      </p>

      <div class="usage-clear">
        <button
          type="button"
          class="btn btn-secondary btn-sm"
          data-test="usage-clear"
          @click="clear"
        >
          <Trash2
            :size="13"
            :stroke-width="1.7"
          />
          {{ confirming ? t('settings.usage.clearConfirm') : t('settings.usage.clear') }}
        </button>
        <button
          v-if="confirming"
          type="button"
          class="btn btn-secondary btn-sm"
          @click="confirming = false"
        >
          {{ t('common.cancel') }}
        </button>
      </div>
    </template>
  </section>
</template>

<style scoped>
.usage-settings { display: flex; flex-direction: column; gap: 16px; }
.usage-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
.usage-head-icon { flex: none; color: var(--app-accent); }
.usage-empty {
  padding: 28px 20px;
  border: 1px dashed var(--app-border);
  border-radius: var(--app-radius);
  text-align: center;
  color: var(--app-muted);
}
.usage-empty-title { margin: 0 0 6px; color: var(--app-text); font-size: 13px; font-weight: 600; }
.usage-cards { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px; }
.usage-card {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px 12px;
  border: 1px solid var(--app-border);
  border-radius: var(--app-radius-sm);
  background: color-mix(in srgb, var(--app-panel) 45%, transparent);
}
.usage-card-label { color: var(--app-muted); font-size: 10px; }
.usage-card strong { color: var(--app-text); font-size: 16px; font-weight: 650; font-variant-numeric: tabular-nums; }
.usage-section { display: flex; flex-direction: column; gap: 8px; }
.usage-table { width: 100%; border-collapse: collapse; font-size: 11px; }
.usage-table th { padding: 4px 6px; color: var(--app-muted); font-weight: 500; text-align: left; border-bottom: 1px solid var(--app-border); }
.usage-table td { padding: 6px; color: var(--app-text); border-bottom: 1px solid color-mix(in srgb, var(--app-border) 65%, transparent); }
.usage-table .num { text-align: right; font-variant-numeric: tabular-nums; }
.usage-table .share { width: 38%; }
.usage-model { display: block; font-weight: 600; }
.usage-provider { display: block; margin-top: 1px; color: var(--app-muted); font-size: 10px; }
.usage-share-track { display: inline-block; width: calc(100% - 38px); height: 5px; margin-right: 6px; overflow: hidden; border-radius: 3px; background: color-mix(in srgb, var(--app-text) 10%, transparent); vertical-align: middle; }
.usage-share-track > span { display: block; height: 100%; border-radius: inherit; background: var(--app-accent); }
.usage-share-value { color: var(--app-muted); font-variant-numeric: tabular-nums; }
.usage-unknown { color: var(--app-muted); }
.usage-clear { display: flex; gap: 8px; }
@media (max-width: 620px) {
  .usage-cards { grid-template-columns: repeat(2, minmax(0, 1fr)); }
}
</style>
