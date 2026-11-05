<script setup lang="ts">
/**
 * Raw HTML rendered in its own document, never in the app's.
 *
 * `sandbox=""` is the whole security story: the empty value is the strongest
 * sandbox, withholding scripts, same-origin, forms, popups, top navigation,
 * downloads and modals in one attribute. Adding any `allow-*` token to make a
 * page "work" would hand a user-authored file the app's origin and its session.
 * The markup goes into `srcdoc` rather than `v-html` for the same reason: a
 * v-html render would execute in this DOM, before any of the sandbox rules can
 * apply, and would also inherit the app's CSS.
 *
 * `no-referrer` keeps the file's remote requests from carrying the app URL, and
 * the note above the frame tells the user why a script-driven page looks dead
 * instead of leaving them to file a bug about it.
 */
import { ShieldCheck } from 'lucide-vue-next'
import { t } from '../../../i18n'

defineProps<{
  /** The file's decoded text, passed straight through to the frame. */
  html: string
}>()
</script>

<template>
  <div class="html-preview">
    <p class="hp-note">
      <ShieldCheck
        class="hp-note-icon"
        :size="13"
        :stroke-width="1.8"
        aria-hidden="true"
      />
      {{ t('preview.htmlSandbox') }}
    </p>
    <iframe
      class="hp-frame"
      sandbox=""
      :srcdoc="html"
      referrerpolicy="no-referrer"
      :title="t('preview.title')"
    />
  </div>
</template>

<style scoped>
.html-preview {
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  color: var(--app-text);
  background: var(--app-canvas);
}
.hp-note {
  display: flex;
  flex: none;
  gap: 6px;
  align-items: center;
  margin: 0;
  padding: 8px 12px;
  font-size: 11px;
  line-height: 1.45;
  color: var(--app-muted);
  background: var(--app-panel);
  border-bottom: 1px solid color-mix(in srgb, var(--app-border) 72%, transparent);
}
.hp-note-icon {
  flex: none;
  color: var(--app-accent);
}
.hp-frame {
  flex: 1;
  width: 100%;
  min-height: 0;
  background: var(--app-elevated);
  border: 0;
}
</style>
