// CodeMirror setup for the preview overlay's editable text surface. It is
// deliberately small: the overlay edits HTML and plain text today, with CSS,
// JavaScript and JSON as the same family of files, and nothing here is shared
// with the Markdown source pane.
//
// The language packages are imported statically HERE because the only
// production caller is `CodeFileEditor.vue`, which the preview overlay reaches
// through `defineAsyncComponent`. Importing this module from an eagerly-loaded
// file would move those parsers into the startup graph — the same seam
// `vite.config.ts` documents for the source pane.
import { defaultKeymap, historyKeymap, indentWithTab } from '@codemirror/commands'
import { css } from '@codemirror/lang-css'
import { html } from '@codemirror/lang-html'
import { javascript } from '@codemirror/lang-javascript'
import { json } from '@codemirror/lang-json'
import { search, searchKeymap } from '@codemirror/search'
import type { Extension } from '@codemirror/state'
import {
  EditorView,
  drawSelection,
  highlightActiveLine,
  keymap,
  lineNumbers as lineNumbersGutter,
} from '@codemirror/view'
import { sourceTheme } from './cm-source-view'
import { extensionOf } from './file-preview'

export interface FileEditorExtensionsOptions {
  /** File path whose extension selects the language parser. */
  path: string
  /** Show the line-number gutter. Default true. */
  lineNumbers?: boolean
  /** Soft-wrap long lines. Default true. */
  softWrap?: boolean
}

const FILE_EDITOR_DEFAULTS: Required<Omit<FileEditorExtensionsOptions, 'path'>> = {
  lineNumbers: true,
  softWrap: true,
}

/**
 * The parser for `path`, or nothing for plain text.
 *
 * Markdown is intentionally absent: notes are edited in their own tab, and
 * pulling `@codemirror/lang-markdown` in here would drag the whole source-pane
 * language stack into the preview chunk for a file the overlay never previews.
 */
function languageFor(path: string): Extension[] {
  switch (extensionOf(path)) {
    case 'html':
    case 'htm':
    case 'xhtml':
      return [html()]
    case 'css':
      return [css()]
    case 'js':
    case 'mjs':
    case 'cjs':
    case 'jsx':
      return [javascript()]
    case 'json':
      return [json()]
    default:
      return []
  }
}

export function fileEditorExtensions(options: FileEditorExtensionsOptions): Extension[] {
  const lineNumbers = options.lineNumbers ?? FILE_EDITOR_DEFAULTS.lineNumbers
  const softWrap = options.softWrap ?? FILE_EDITOR_DEFAULTS.softWrap
  return [
    // `history()` is intentionally absent: the CodeMirror host owns the undo
    // stack in its own compartment so that mirroring a different file into the
    // same view rebuilds it (see services/code-mirror-host.ts). The keymap
    // below still drives whatever stack the host installs.
    ...languageFor(options.path),
    ...(lineNumbers ? [lineNumbersGutter()] : []),
    ...(softWrap ? [EditorView.lineWrapping] : []),
    drawSelection(),
    highlightActiveLine(),
    search(),
    keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap, indentWithTab]),
    sourceTheme,
  ]
}
