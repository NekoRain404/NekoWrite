<script setup lang="ts">
/**
 * The answer for a file this build cannot display.
 *
 * It names the file and where it lives, says what can be previewed, and stops
 * there. There is no "Open" button and no guessed application: the renderer has
 * no way to launch one, and a button that cannot do what its label says is
 * worse than an honest dead end. The path is shown because the user's next step
 * is usually to open it elsewhere, and finding it should not require a second
 * search.
 */
import { FileQuestion } from 'lucide-vue-next'
import { t } from '../../../i18n'

defineProps<{
  name: string
  path: string
}>()
</script>

<template>
  <div class="unsupported-preview">
    <div class="up-card">
      <FileQuestion
        class="up-icon"
        :size="34"
        :stroke-width="1.4"
        aria-hidden="true"
      />
      <h2 class="up-title">
        {{ t('preview.unsupportedTitle') }}
      </h2>
      <p class="up-name">
        {{ name }}
      </p>
      <code class="up-path">{{ path }}</code>
      <p class="up-hint">
        {{ t('preview.unsupportedHint') }}
      </p>
    </div>
  </div>
</template>

<style scoped>
.unsupported-preview {
  display: flex;
  flex: 1;
  min-width: 0;
  align-items: center;
  justify-content: center;
  height: 100%;
  padding: 32px;
  overflow: auto;
  box-sizing: border-box;
  color: var(--app-text);
  background: var(--app-canvas);
}
.up-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  max-width: 460px;
  text-align: center;
}
.up-icon {
  margin-bottom: 12px;
  color: var(--app-muted);
}
.up-title {
  margin: 0 0 8px;
  font-size: 15px;
  font-weight: 600;
  color: var(--app-text);
}
.up-name {
  margin: 0;
  font-size: 13px;
  font-weight: 500;
  color: var(--app-text);
  overflow-wrap: anywhere;
}
.up-path {
  max-width: 100%;
  margin: 10px 0 16px;
  padding: 4px 8px;
  overflow-wrap: anywhere;
  font-family: var(--app-mono-font);
  font-size: 11px;
  color: var(--app-muted);
  background: var(--app-panel);
  border: 1px solid color-mix(in srgb, var(--app-border) 72%, transparent);
  border-radius: var(--app-radius-sm);
}
.up-hint {
  margin: 0;
  font-size: 12px;
  line-height: 1.6;
  color: var(--app-muted);
}
</style>
