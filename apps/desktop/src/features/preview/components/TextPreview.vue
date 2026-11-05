<script setup lang="ts">
/**
 * A read-only plain-text surface.
 *
 * `<pre>` carries the two facts that matter — the content is text, and every
 * space and newline is literal — without a parser in between. `white-space:
 * pre` plus `overflow: auto` is the horizontal-scroll choice: wrapping a log or
 * a JSON line would change the shape of the data, and a wrapped line number no
 * longer matches the file. Syntax highlighting is deliberately absent; this is
 * the "what is in the file" view, and colouring it would imply an editor.
 *
 * Already-decoded text arrives as a prop (the overlay owns the read and the
 * size limit), so nothing here can trigger a second file read.
 */
defineProps<{
  text: string
}>()
</script>

<template>
  <pre
    class="text-preview"
    tabindex="0"
    spellcheck="false"
  >{{ text }}</pre>
</template>

<style scoped>
.text-preview {
  flex: 1;
  min-width: 0;
  height: 100%;
  margin: 0;
  padding: 16px 18px;
  overflow: auto;
  overscroll-behavior: contain;
  font-family: var(--app-mono-font);
  font-size: 13px;
  line-height: 1.65;
  tab-size: 4;
  color: var(--app-text);
  white-space: pre;
  background: var(--app-canvas);
}
.text-preview:focus-visible {
  outline: 2px solid var(--app-accent);
  outline-offset: -2px;
}
</style>
