<script setup lang="ts">
/**
 * Video and audio playback through the platform's own controls.
 *
 * The element is native on purpose: codec support belongs to WebKitGTK, and a
 * custom control layer would have to reimplement seeking, volume, captions and
 * keyboard behaviour while still failing on the same codecs. `preload="metadata"`
 * asks for the duration and dimensions without downloading the whole file —
 * the preview is opened by a click, not chosen as the next thing to watch.
 *
 * Nothing autoplays. A file selected in the tree is not a request to make
 * sound, and an autoplay that the webview blocks would leave the surface
 * looking silent and broken.
 */
import { computed, ref, watch } from 'vue'
import { t } from '../../../i18n'

const props = defineProps<{
  /** An `asset://` or `data:` URL served by the host. */
  src: string
  kind: 'video' | 'audio'
  /** The file's display name, used as the control's accessible name. */
  name: string
}>()

const failed = ref(false)

/** Two literal calls, not a built key: the catalogue stays statically
 *  checkable and a missing audio string cannot silently fall back to video's. */
const failure = computed(() =>
  props.kind === 'video' ? t('preview.videoFailed') : t('preview.audioFailed'),
)

// Switching files in the same pane has to clear the previous refusal, or a
// playable file would inherit the old one's error message.
watch(
  () => [props.src, props.kind] as const,
  () => {
    failed.value = false
  },
)

function onError(): void {
  failed.value = true
}
</script>

<template>
  <div
    class="media-preview"
    :class="`is-${kind}`"
  >
    <video
      v-if="kind === 'video'"
      v-show="!failed"
      class="media-preview-el media-preview-video"
      controls
      preload="metadata"
      playsinline
      :src="src"
      :aria-label="name"
      @error="onError"
    />
    <audio
      v-else
      v-show="!failed"
      class="media-preview-el media-preview-audio"
      controls
      preload="metadata"
      :src="src"
      :aria-label="name"
      @error="onError"
    />
    <p
      v-if="failed"
      class="media-preview-error"
      role="alert"
    >
      {{ failure }}
    </p>
  </div>
</template>

<style scoped>
.media-preview {
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 14px;
  height: 100%;
  min-height: 0;
  padding: 24px;
  box-sizing: border-box;
  color: var(--app-text);
  background: var(--app-canvas);
}
.media-preview.is-video {
  padding: 0;
}
.media-preview-el {
  max-width: 100%;
  max-height: 100%;
}
.media-preview-video {
  flex: 1;
  width: 100%;
  min-height: 0;
  object-fit: contain;
  background: var(--app-canvas);
}
.media-preview-audio {
  flex: none;
  width: min(100%, 520px);
}
.media-preview-error {
  margin: 0;
  padding: 8px 12px;
  font-size: 13px;
  color: var(--app-muted);
  text-align: center;
}
</style>
