import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, defineComponent, h, nextTick, ref, type App as VueApp } from 'vue'
import { createPinia, setActivePinia, type Pinia } from 'pinia'
import { EditorState } from '@codemirror/state'
import { language } from '@codemirror/language'
import { EditorView } from '@codemirror/view'
import CodeFileEditor from './CodeFileEditor.vue'
import { fileEditorExtensions } from '../../../services/file-editor-extensions'

function languageNameOf(path: string): string | null {
  const state = EditorState.create({ doc: '', extensions: fileEditorExtensions({ path }) })
  return state.facet(language)?.name ?? null
}

describe('fileEditorExtensions', () => {
  it.each([
    ['page.html', 'html'],
    ['page.htm', 'html'],
    ['page.xhtml', 'html'],
    ['style.css', 'css'],
    ['app.js', 'javascript'],
    ['app.mjs', 'javascript'],
    ['app.cjs', 'javascript'],
    ['app.jsx', 'javascript'],
    ['data.json', 'json'],
  ] as Array<[string, string]>)('parses %s with the %s language', (path, expected) => {
    expect(languageNameOf(path)).toBe(expected)
  })

  it('leaves plain text without a parser, including markdown', () => {
    // A note is edited in its own tab; the preview overlay must not pull the
    // Markdown parser (and the source pane's stack) into its chunk.
    expect(languageNameOf('notes.txt')).toBeNull()
    expect(languageNameOf('LICENSE')).toBeNull()
    expect(languageNameOf('note.md')).toBeNull()
  })

  it('drops exactly the gutters and wrapping the layout switches turn off', () => {
    const both = fileEditorExtensions({ path: 'notes.txt' })
    const neither = fileEditorExtensions({ path: 'notes.txt', lineNumbers: false, softWrap: false })
    expect(both.length - neither.length).toBe(2)
    expect(fileEditorExtensions({ path: 'notes.txt', lineNumbers: false }).length).toBe(both.length - 1)
    expect(fileEditorExtensions({ path: 'notes.txt', softWrap: false }).length).toBe(both.length - 1)
  })
})

describe('CodeFileEditor', () => {
  let pinia: Pinia
  let apps: VueApp[] = []
  let destroySpy: ReturnType<typeof vi.spyOn>

  interface Harness {
    host: HTMLElement
    app: VueApp
    doc: ReturnType<typeof ref<string>>
    path: ReturnType<typeof ref<string>>
    editor: ReturnType<typeof ref<{ flush(): string } | null>>
    emitted: string[]
  }

  function mountEditor(initial: { doc: string; path: string }): Harness {
    const doc = ref(initial.doc)
    const path = ref(initial.path)
    const editor = ref<{ flush(): string } | null>(null)
    const emitted: string[] = []
    const Wrapper = defineComponent({
      setup() {
        return () =>
          h(CodeFileEditor, {
            ref: editor,
            doc: doc.value,
            path: path.value,
            'onUpdate:doc': (value: string) => {
              emitted.push(value)
              doc.value = value
            },
          })
      },
    })
    const host = document.createElement('div')
    document.body.appendChild(host)
    const app = createApp(Wrapper)
    app.use(pinia)
    app.mount(host)
    apps.push(app)
    return { host, app, doc, path, editor, emitted }
  }

  function viewOf(host: HTMLElement): EditorView {
    const dom = host.querySelector('.cm-editor')
    if (!(dom instanceof HTMLElement)) throw new Error('CodeMirror did not mount')
    const view = EditorView.findFromDOM(dom)
    if (!view) throw new Error('the mounted DOM has no EditorView')
    return view
  }

  beforeEach(() => {
    pinia = createPinia()
    setActivePinia(pinia)
    destroySpy = vi.spyOn(EditorView.prototype, 'destroy')
  })

  afterEach(() => {
    for (const app of apps) app.unmount()
    apps = []
    destroySpy.mockRestore()
    document.body.innerHTML = ''
  })

  it('mirrors an external doc change into the editor', async () => {
    const harness = mountEditor({ doc: 'first', path: 'file.txt' })
    await nextTick()
    expect(viewOf(harness.host).state.doc.toString()).toBe('first')

    harness.doc.value = 'external write'
    await nextTick()
    expect(viewOf(harness.host).state.doc.toString()).toBe('external write')
  })

  it('publishes a local edit through update:doc and flush', async () => {
    const harness = mountEditor({ doc: 'first', path: 'file.txt' })
    await nextTick()
    const view = viewOf(harness.host)
    view.dispatch({ changes: { from: view.state.doc.length, insert: '!' } })
    expect(view.state.doc.toString()).toBe('first!')
    // The host debounces local edits; the emit is still pending here.
    expect(harness.emitted).toEqual([])

    expect(harness.editor.value?.flush()).toBe('first!')
    expect(harness.emitted).toEqual(['first!'])
  })

  it('rebuilds the parser when the file path changes', async () => {
    const harness = mountEditor({ doc: 'a { color: red }', path: 'file.txt' })
    await nextTick()
    expect(viewOf(harness.host).state.facet(language)).toBeNull()

    harness.path.value = 'style.css'
    await nextTick()
    expect(viewOf(harness.host).state.facet(language)?.name).toBe('css')
  })

  it('destroys the CodeMirror view on unmount', async () => {
    const harness = mountEditor({ doc: 'text', path: 'file.txt' })
    await nextTick()
    const editorDom = harness.host.querySelector('.cm-editor')
    expect(editorDom).not.toBeNull()

    harness.app.unmount()
    apps = apps.filter((app) => app !== harness.app)

    expect(destroySpy).toHaveBeenCalledTimes(1)
    expect(harness.host.querySelector('.cm-editor')).toBeNull()
    expect((editorDom as HTMLElement).isConnected).toBe(false)
  })
})
