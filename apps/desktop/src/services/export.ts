/**
 * The exporters, one function per destination.
 *
 * This file is the orchestration only: read the source, render it, hand the
 * bytes to the vault. The pieces that are worth testing on their own live in
 * the siblings — `export-render` (the settings and render options every
 * exporter shares), `export-page` (paper size, orientation, margin and the
 * `@page` rule they produce), `export-image` (the long image),
 * `export-text` (plain text and CSV) and `export-name` (what the file is
 * called). It was 181 lines with two exporters and would have been past the
 * 300-line planning rung with six; splitting now is cheaper than splitting
 * after.
 */
import { fsService } from '../platform/gateways/fs'
import { buildComponentRenderers } from './export-renderers'
import { renderHtmlToImage, type ExportImageFormat } from './export-image'
import { htmlTablesToCsv, htmlToPlainText } from './export-text'
import {
  exportSettings,
  prepareSource,
  renderDocumentAsync,
  toRenderOptions,
  type ExportUiOptions,
} from './export-render'

export { buildComponentRenderers }
export type { ExportUiOptions } from './export-render'
export type { ExportImageFormat } from './export-image'
export { EXPORT_EXTENSIONS, exportBaseName, exportFileName } from './export-name'
export type { ExportFileFormat } from './export-name'
export {
  EXPORT_MARGIN_MM_DEFAULT,
  EXPORT_MARGIN_MM_MAX,
  EXPORT_MARGIN_MM_MIN,
  EXPORT_PAGE_SIZES,
  pageSizeMm,
  type ExportOrientation,
  type ExportPageSize,
} from './export-page'

export async function exportHtml(
  source: string,
  vault: string,
  savePath: string,
  opts: ExportUiOptions,
): Promise<void> {
  const { includeFrontmatter } = exportSettings()
  // A file the user saves has to stand on its own, images included.
  const html = await renderDocumentAsync(
    prepareSource(source, includeFrontmatter),
    toRenderOptions(opts, 'data'),
  )
  await fsService.write(vault, savePath, html)
}

/** Render the document once for every exporter, so they agree about what the
 *  document is before they disagree about what to do with it. Only the image
 *  path asks for inlined images; the others keep the cheap display URL. */
async function renderExportDocument(
  source: string,
  opts: ExportUiOptions,
  imageSrcTarget: 'display' | 'data' | 'pdf',
): Promise<string> {
  const { includeFrontmatter } = exportSettings()
  return renderDocumentAsync(
    prepareSource(source, includeFrontmatter),
    toRenderOptions(opts, imageSrcTarget),
  )
}

export interface ExportImageResult {
  /** The encoded bytes, base64 — what `saveAttachment` takes, because it is the
   *  vault's only binary write path (`fs.write` takes a string, and a data URL
   *  in a `.png` is not a PNG). */
  base64: string
  /** The MIME actually produced, read back from the data URL rather than
   *  assumed, so the caller can refuse to write JPEG bytes into a `.png`. */
  mime: string
  width: number
  height: number
  /** Encoded size in bytes, so the caller can say how big it came out and
   *  check it against the vault's own limit before shipping it over IPC. */
  bytes: number
}

/** The long image: one picture of the whole document, PNG or JPEG. */
export async function exportImage(
  source: string,
  format: ExportImageFormat,
  quality: number,
  opts: ExportUiOptions,
): Promise<ExportImageResult> {
  const html = await renderExportDocument(source, opts, 'data')
  const image = await renderHtmlToImage(html, format, quality)
  return {
    base64: image.base64,
    mime: image.mime,
    width: image.width,
    height: image.height,
    bytes: base64Bytes(image.base64),
  }
}

function base64Bytes(base64: string): number {
  const padding = base64.endsWith('==') ? 2 : base64.endsWith('=') ? 1 : 0
  return Math.max(0, Math.floor((base64.length * 3) / 4) - padding)
}

/** The document as plain text, for pasting where markup is not welcome. */
export async function renderPlainText(source: string, opts: ExportUiOptions): Promise<string> {
  const html = await renderExportDocument(source, opts, 'display')
  return htmlToPlainText(html)
}

/** The document's tables as CSV, or `null` when it has none — writing an empty
 *  file and calling it an export is worse than saying there is nothing to
 *  export. */
export async function renderCsv(source: string, opts: ExportUiOptions): Promise<string | null> {
  const html = await renderExportDocument(source, opts, 'display')
  return htmlTablesToCsv(html)
}
