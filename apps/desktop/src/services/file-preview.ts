/**
 * What kind of preview a vault file can have, decided from its name alone.
 *
 * The file tree lists every non-hidden file (references libraries, images,
 * archives, ...) while only Markdown/MDX opens in the editor. This module is the
 * one place that answers "what happens when the user clicks this row?", so the
 * tree, the preview pane and the attachment panel cannot disagree about which
 * extensions are previewable.
 *
 * The media sets are mirrored by the Rust `asset://` allowlist
 * (`storage::attachment_store::is_previewable_media`): the host is the
 * enforcement point, and the window needs the answer before it asks. A file
 * named here but refused there shows the host's refusal rather than a broken
 * image; `tests/asset_scope_test.rs` pins the host side.
 */

export type PreviewKind = 'image' | 'pdf' | 'video' | 'audio' | 'text' | 'html' | 'unsupported'

/** Extensions the editor opens as documents, not as previews. Kept in step with
 *  Rust's `domain::vault::is_mdx_path`. */
const NOTE_EXTENSIONS = new Set(['md', 'mdx', 'markdown'])

/** Images the editor already renders and the host already serves. */
const IMAGE_EXTENSIONS = new Set([
  'png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'avif', 'svg', 'ico', 'tiff', 'tif',
])

const VIDEO_EXTENSIONS = new Set(['mp4', 'm4v', 'webm', 'ogv', 'mov'])
const HTML_EXTENSIONS = new Set(['html', 'htm', 'xhtml'])
const AUDIO_EXTENSIONS = new Set(['mp3', 'wav', 'ogg', 'oga', 'flac', 'm4a', 'aac', 'opus'])

/**
 * Text-like files previewed read-only through the ordinary `read_file` command.
 *
 * Deliberately a list rather than "everything not already classified": a
 * `.zip` or a `.so` is not text, and trying to decode it would turn a click
 * into an error dialog. Unknown extensions fall to `unsupported`, which says
 * what happened and offers nothing false.
 */
const TEXT_EXTENSIONS = new Set([
  'txt', 'text', 'log', 'csv', 'tsv', 'json', 'jsonc', 'json5', 'yaml', 'yml',
  'toml', 'ini', 'conf', 'cfg', 'xml', 'css', 'scss', 'less',
  'js', 'mjs', 'cjs', 'ts', 'mts', 'cts', 'jsx', 'tsx', 'vue', 'svelte',
  'py', 'rs', 'go', 'java', 'kt', 'c', 'h', 'cc', 'cpp', 'hpp', 'cs', 'rb',
  'php', 'sh', 'bash', 'zsh', 'fish', 'ps1', 'sql', 'diff', 'patch', 'bib',
  'ris', 'csl', 'tex', 'latex',
])

/** The extension of `path`, lower-cased, with either separator. Empty when the
 *  name has none (`.env` is a name, not an extension). */
export function extensionOf(path: string): string {
  const name = path.replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? ''
  const dot = name.lastIndexOf('.')
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : ''
}

/** Whether the path is a document the editor owns. */
export function isNotePath(path: string): boolean {
  return NOTE_EXTENSIONS.has(extensionOf(path))
}

/** The preview a click on this path should open. Notes are `unsupported` here
 *  on purpose: callers check {@link isNotePath} first and open them in a tab,
 *  so a preview of a note is never the right answer. */
export function previewKindOf(path: string): PreviewKind {
  if (isNotePath(path)) return 'unsupported'
  const extension = extensionOf(path)
  if (IMAGE_EXTENSIONS.has(extension)) return 'image'
  if (extension === 'pdf') return 'pdf'
  if (VIDEO_EXTENSIONS.has(extension)) return 'video'
  if (AUDIO_EXTENSIONS.has(extension)) return 'audio'
  if (HTML_EXTENSIONS.has(extension)) return 'html'
  if (TEXT_EXTENSIONS.has(extension)) return 'text'
  return 'unsupported'
}

/** Whether a preview exists for this path. `unsupported` still opens the pane,
 *  because a click that does nothing is the bug this feature exists to fix. */
export function isPreviewable(path: string): boolean {
  return !isNotePath(path)
}

/** Whether the preview offers an editor. Only text files do; a PDF or an image
 *  is a rendered surface, and a note is edited in its own tab. */
export function isEditablePreview(kind: PreviewKind): boolean {
  return kind === 'text' || kind === 'html'
}
