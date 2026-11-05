<script setup lang="ts">
// Editable CodeMirror surface for the preview overlay's text-like files.
//
// Lifecycle, the 50 ms edit debounce and the external-write echo guard all live
// in `createCodeMirrorHost`; this component only wires that host to the
// `v-model:doc` contract and rebuilds the extension set when the file or the
// editor layout settings change. The overlay imports this component through
// `defineAsyncComponent`, so the language packages stay out of the startup
// graph (see services/file-editor-extensions.ts).
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useAppearanceStore } from '../../../stores/appearance'
import { createCodeMirrorHost, type CodeMirrorHostHandle } from '../../../services/code-mirror-host'
import { fileEditorExtensions } from '../../../services/file-editor-extensions'

const props = defineProps<{
  doc: string
  path: string
}>()

const emit = defineEmits<{
  (e: 'update:doc', value: string): void
}>()

const appearance = useAppearanceStore()
const container = ref<HTMLDivElement | null>(null)
let host: CodeMirrorHostHandle | null = null

function currentExtensions(): ReturnType<typeof fileEditorExtensions> {
  return fileEditorExtensions({
    path: props.path,
    lineNumbers: appearance.lineNumbers,
    softWrap: appearance.softWrap,
  })
}

onMounted(() => {
  if (!container.value) return
  host = createCodeMirrorHost({
    doc: props.doc,
    extensions: currentExtensions(),
    onChange: (value) => emit('update:doc', value),
  })
  host.mount(container.value)
})

// External writes (a reload, a conflict resolution) are whole-document swaps.
// The host tags them so they do not echo back through `update:doc`; conversely
// a local edit reaching this watcher through the parent is a no-op because the
// host already tracks it as its last emitted text.
watch(
  () => props.doc,
  (doc) => host?.setText(doc),
)

watch(
  () => props.path,
  () => {
    host?.reconfigure(currentExtensions())
    // A different file is a different document even when its text happens to
    // match (two empty files, two copies of a template): `setText` only
    // recognises a swap by text, so the stale undo stack has to be dropped
    // here. Same reasoning as SourcePane's tab-change reset.
    host?.resetHistory()
  },
)

watch(
  [() => appearance.lineNumbers, () => appearance.softWrap],
  () => host?.reconfigure(currentExtensions()),
)

/** The current text, for the caller to save. */
function flush(): string {
  return host?.flush() ?? props.doc
}

defineExpose({ flush })

onBeforeUnmount(() => {
  // `destroy()` flushes the pending debounce before tearing the view down, so
  // an edit made in the last 50 ms is not lost when the overlay closes.
  host?.destroy()
  host = null
})
</script>

<template>
  <div
    ref="container"
    class="code-file-editor"
    data-testid="code-file-editor"
  />
</template>

<style scoped>
.code-file-editor {
  height: 100%;
  min-height: 0;
  overflow: hidden;
}
</style>
