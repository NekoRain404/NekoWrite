<script setup lang="ts">
/**
 * The first question a close asks about an untitled document.
 *
 * Three answers, and none of them is a surprise: Save names the file next, Don't
 * save takes the tab away, Cancel leaves everything as it was. The old flow
 * skipped this question and opened the native Save-As dialog directly, so the
 * only way to close an unnamed scratch note was to name a file or press Escape
 * in a dialog that had already asked the wrong question.
 */
import { nextTick, ref } from 'vue'
import { t } from '../i18n'
import { useFocusTrap } from '../composables/use-focus-trap'
import { useModalEscape } from '../composables/use-modal-escape'

defineProps<{ count: number }>()
const emit = defineEmits<{
  (e: 'answer', answer: 'save' | 'discard' | 'cancel'): void
}>()

const dialogEl = ref<HTMLElement | null>(null)
const active = ref(true)
useFocusTrap(dialogEl, active, { initialFocus: false })
useModalEscape('untitled-close', () => emit('answer', 'cancel'))
nextTick(() => dialogEl.value?.focus())
</script>

<template>
  <div class="dialog-overlay">
    <div
      ref="dialogEl"
      class="dialog untitled-close"
      role="dialog"
      aria-modal="true"
      aria-labelledby="untitled-close-title"
      tabindex="-1"
    >
      <h2
        id="untitled-close-title"
        class="uc-title"
      >
        {{ t('tabs.untitledCloseTitle') }}
      </h2>
      <p class="uc-body">
        {{ t('tabs.untitledClosePrompt', { count }) }}
      </p>
      <div class="uc-actions">
        <button
          type="button"
          class="btn btn-secondary btn-sm"
          @click="emit('answer', 'cancel')"
        >
          {{ t('common.cancel') }}
        </button>
        <button
          type="button"
          class="btn btn-secondary btn-sm"
          @click="emit('answer', 'discard')"
        >
          {{ t('tabs.untitledCloseDiscard') }}
        </button>
        <button
          type="button"
          class="btn btn-primary btn-sm"
          @click="emit('answer', 'save')"
        >
          {{ t('tabs.untitledCloseSave') }}
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.untitled-close {
  width: min(380px, calc(100% - 40px));
  padding: 20px;
}
.uc-title {
  margin: 0 0 8px;
  color: var(--app-text);
  font-size: 14px;
  font-weight: 650;
}
.uc-body {
  margin: 0 0 18px;
  color: var(--app-muted);
  font-size: 12px;
  line-height: 1.6;
}
.uc-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
