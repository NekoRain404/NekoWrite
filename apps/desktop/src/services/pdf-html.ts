/**
 * The exported document as a pdfmake definition.
 *
 * The HTML this reads is the self-contained document `renderDocumentAsync`
 * produces with `imageSrcTarget: 'data'`. It is parsed with `DOMParser` and
 * walked as a tree; it is never inserted into the app's document (no
 * `v-html`, no `<template>`), because the note's own CSS and any raw markup
 * from a plugin have no business running inside the window — and because a
 * pdfmake definition is the only thing the PDF path needs from it.
 *
 * The walker is deliberately forgiving. It knows the shapes the renderer
 * emits, and anything else is reduced to the text it contains rather than
 * dropped: a note that exports a component this build does not recognise must
 * still arrive as a page with its words on it. The one rule it does not bend
 * is that images are only taken from `data:` URLs — pdfmake would happily
 * fetch an `https:` image, and a PDF export must not make network requests on
 * the user's behalf.
 */
import type { Content, TableCell } from 'pdfmake/interfaces'
import { pdfTextRuns } from './pdf-fonts'
import { mathMlToContent, mathMlToItems } from './pdf-math'

/** What the conversion needs to know about the page, all in PDF points. */
export interface PdfHtmlOptions {
  /** The printable width — the sheet minus its two margins. Rules span it and
   *  images are fitted to it. */
  contentWidthPt: number
  /** The printable height. An image taller than the page cannot be split by
   *  the layout engine: it is placed past the bottom margin and clipped, which
   *  reads as a picture that never appeared. Capping at the printable height
   *  keeps every picture on a page. */
  contentHeightPt: number
}

/** The converted document and its text, which the caller scans for glyphs the
 *  bundled font cannot draw. */
export interface PdfHtmlConversion {
  content: Content[]
  plainText: string
  /** True when the document contained a formula. The math faces are fetched
   *  only then — a note without math must not pay for them. */
  hasMath: boolean
}

/** Tags whose contents are not document text. `HEAD` matters even though the
 *  walk starts at `BODY`: a fragment parsed without one still gets a body. */
const SKIP_TAGS = new Set(['SCRIPT', 'STYLE', 'HEAD', 'META', 'TITLE', 'LINK', 'BASE'])

/** Elements the walker emits as blocks of their own. Everything else is
 *  treated as inline and folded into the current text run. */
const BLOCK_TAGS = new Set([
  'ADDRESS',
  'ARTICLE',
  'ASIDE',
  'BLOCKQUOTE',
  'DD',
  'DETAILS',
  'DIV',
  'DL',
  'DT',
  'FIELDSET',
  'FIGCAPTION',
  'FIGURE',
  'FOOTER',
  'FORM',
  'H1',
  'H2',
  'H3',
  'H4',
  'H5',
  'H6',
  'HEADER',
  'HR',
  'LI',
  'MAIN',
  'NAV',
  'OL',
  'P',
  'PRE',
  'SECTION',
  'SUMMARY',
  'TABLE',
  'UL',
])

const HEADING_SIZE: Record<string, number> = {
  H1: 22,
  H2: 18,
  H3: 15,
  H4: 13,
  H5: 12,
  H6: 11,
}

/** The inline properties the walker carries down the tree. Every HTML inline
 *  element either adds one of these or contributes nothing but its children —
 *  which is what keeps an unknown `<span class="…">` from swallowing text. */
interface InlineStyle {
  bold?: boolean
  italics?: boolean
  code?: boolean
  link?: string
  decoration?: 'underline' | 'lineThrough'
  background?: string
  sup?: boolean
  small?: boolean
}

/** KaTeX's wrappers. A display formula is `span.katex-display > span.katex`;
 *  an inline one is just `span.katex`. Both hold the MathML copy, the visual
 *  copy and the TeX annotation, and all three used to reach the page. */
function isKatexWrapper(el: Element): boolean {
  return el.classList.contains('katex') || el.classList.contains('katex-display')
}

/** The `<math>` tree inside a KaTeX wrapper, if there is one. */
function mathTree(wrapper: Element): Element | null {
  return wrapper.querySelector('math')
}

function normalized(raw: string | null | undefined): string {
  return (raw ?? '').replace(/\s+/g, ' ')
}

function hasText(value: string): boolean {
  return value.trim().length > 0
}

/** Only the schemes a PDF may carry as a live link. `javascript:` and `data:`
 *  (the shapes the renderer itself refuses) never become a link here either,
 *  and an internal `#anchor` has no destination in a PDF, so it stays text. */
function safeLink(href: string | null): string | undefined {
  const value = (href ?? '').trim()
  if (/^https?:\/\//i.test(value) || /^mailto:/i.test(value)) return value
  return undefined
}

/** A pdfmake text run: one face for plain text, or one entry per face for a
 *  mixed string. Kept as a local shape rather than `Content` so callers can
 *  spread it into their own properties without an assertion. */
interface FontedText {
  text: string | { text: string; font: string; sup?: boolean; sub?: boolean }[]
  font?: string
}

/** One text node, set in the face(s) its characters belong to. A `10⁻¹⁰` is
 *  three runs (the digits, the raised sign, more digits) because no bundled
 *  face has the Unicode superscripts; the engine draws them as scripts. */
function fontedContent(text: string): FontedText {
  const runs = pdfTextRuns(text)
  if (runs.length === 1) {
    const run = runs[0]!
    const single: { text: string; font: string; sup?: boolean; sub?: boolean } = {
      text: run.text,
      font: run.font,
    }
    if (run.script === 'sup') single.sup = true
    else if (run.script === 'sub') single.sub = true
    return single
  }
  return {
    text: runs.map((run) => ({
      text: run.text,
      font: run.font,
      ...(run.script === 'sup' ? { sup: true } : {}),
      ...(run.script === 'sub' ? { sub: true } : {}),
    })),
  }
}

function textItem(text: string, style: InlineStyle): Content {
  const item: Record<string, unknown> = { ...fontedContent(text) }
  if (style.bold) item.bold = true
  if (style.italics) item.italics = true
  if (style.decoration) item.decoration = style.decoration
  if (style.background) item.background = style.background
  // An inline object keeps the sink that produced it; a style-level `<sup>`
  // in the HTML marks the whole node, which is the same property.
  if (style.sup) item.sup = true
  if (style.code) {
    item.background = '#f0f1f3'
    item.fontSize = 9.5
  }
  if (style.small) item.fontSize = 8
  if (style.link) {
    item.link = style.link
    item.color = '#0969da'
    item.decoration = 'underline'
  }
  return item as unknown as Content
}

/** Inline content of `node`: text with the styles its ancestors carry.
 *  Elements are unwrapped, never emitted as elements of their own.
 *
 *  `images` decides what an `<img>` contributes. An image that will also be
 *  emitted as a block (a paragraph carrying both words and a picture) must not
 *  leave its alt text behind as well — that printed the description of a
 *  picture that was right there. An image whose src cannot be embedded keeps
 *  its alt text, which is the only copy of it the page will have. */
function inlineNodes(node: Node, style: InlineStyle, images: 'alt' | 'skip' = 'alt'): Content[] {
  const out: Content[] = []
  for (const child of Array.from(node.childNodes)) {
    if (child.nodeType === 3) {
      const text = normalized(child.textContent)
      if (text !== '') out.push(textItem(text, style))
      continue
    }
    if (child.nodeType !== 1) continue
    const el = child as HTMLElement
    const tag = el.tagName
    if (SKIP_TAGS.has(tag)) continue
    // An inline formula is an inline run of its MathML tree. Falling through
    // walked the visual copy and the TeX annotation as well, which is how
    // `$K_3$` reached the page as `K3K_3K3`.
    if (isKatexWrapper(el)) {
      const math = mathTree(el)
      if (math) {
        out.push(...(mathMlToItems(math) as unknown as Content[]))
        continue
      }
    }

    switch (tag) {
      case 'BR':
        out.push({ text: '\n' })
        break
      case 'IMG': {
        // An inline image cannot be an inline text node in pdfmake. Keep its
        // description unless the caller is emitting the picture itself.
        if (images === 'skip') break
        const alt = normalized(el.getAttribute('alt')).trim()
        if (alt) out.push(textItem(alt, { ...style, italics: true }))
        break
      }
      case 'INPUT':
        // Task checkboxes are emitted by the list walker, where the item's
        // state is known. Any other input has no text to keep.
        break
      case 'STRONG':
      case 'B':
        out.push(...inlineNodes(el, { ...style, bold: true }))
        break
      case 'EM':
      case 'I':
        out.push(...inlineNodes(el, { ...style, italics: true }))
        break
      case 'CODE':
        out.push(...inlineNodes(el, { ...style, code: true }))
        break
      case 'MARK':
        out.push(...inlineNodes(el, { ...style, background: '#fff3b0' }))
        break
      case 'DEL':
      case 'S':
      case 'STRIKE':
        out.push(...inlineNodes(el, { ...style, decoration: 'lineThrough' }))
        break
      case 'SUP':
        out.push(...inlineNodes(el, { ...style, sup: true }))
        break
      case 'SUB':
        out.push(...inlineNodes(el, { ...style, small: true }))
        break
      case 'A': {
        const link = safeLink(el.getAttribute('href'))
        out.push(...inlineNodes(el, link ? { ...style, link } : style))
        break
      }
      default:
        out.push(...inlineNodes(el, style))
    }
  }
  return out
}

/** Drop the spaces HTML puts between block elements, and the empty items the
 *  whitespace-only text nodes leave behind. */
function trimRun(items: Content[]): Content[] {
  const out = items.filter((item) => {
    const text = (item as { text?: unknown }).text
    return typeof text !== 'string' || text.length > 0
  })
  const first = out[0] as { text?: unknown } | undefined
  if (first && typeof first.text === 'string') first.text = first.text.trimStart()
  const last = out[out.length - 1] as { text?: unknown } | undefined
  if (last && typeof last.text === 'string') last.text = last.text.trimEnd()
  return out.filter((item) => {
    const text = (item as { text?: unknown }).text
    return typeof text !== 'string' || text.length > 0
  })
}

function blockParagraph(el: HTMLElement, ctx: PdfHtmlOptions): Content[] {
  // An image standing alone in a paragraph is the common export shape. It is
  // a picture, not alt text, so hand it to the image path instead.
  const images = Array.from(el.querySelectorAll('img'))
  if (images.length > 0) {
    if (!hasText(normalized(el.textContent))) return images.flatMap((img) => imageBlocks(img, ctx))
    // A picture inline with a sentence cannot stay inline: pdfmake's text runs
    // hold glyphs, not images. Emitting the words and then the picture is the
    // honest arrangement — the alternative was the picture disappearing into
    // its alt text.
    const inline = trimRun(inlineNodes(el, {}, 'skip'))
    const text: Content[] = inline.length > 0 ? [{ text: inline, margin: [0, 0, 0, 6] }] : []
    return [...text, ...images.flatMap((img) => imageBlocks(img, ctx))]
  }
  const inline = trimRun(inlineNodes(el, {}))
  return inline.length > 0 ? [{ text: inline, margin: [0, 0, 0, 6] }] : []
}

function headingBlock(el: HTMLElement): Content[] {
  const inline = trimRun(inlineNodes(el, { bold: true }))
  if (inline.length === 0) return []
  const size = HEADING_SIZE[el.tagName] ?? 12
  return [
    {
      text: inline,
      fontSize: size,
      bold: true,
      color: '#111111',
      // Larger headings get more air above them; the first one on a page starts
      // at the paper's own margin, which is what a reader expects.
      margin: [0, size >= 15 ? 14 : 10, 0, 6],
    },
  ]
}

/** Put the task marker on the first line of the item instead of giving it a
 *  line of its own. pdfmake has no marker of its own for an unordered item,
 *  so the glyph is part of the text. */
function prefixFirst(content: Content[], marker: string): Content[] {
  const first = content[0] as { text?: unknown } | undefined
  const markerContent = fontedContent(marker)
  if (!first) return [markerContent]
  if (Array.isArray(first.text)) {
    first.text.unshift(markerContent)
    return content
  }
  if (typeof first.text === 'string') {
    // Keep the first item's own styles (a task marker inherits the row's
    // weight) and let the nested entries carry their own face.
    first.text = [markerContent, fontedContent(first.text)]
    return content
  }
  return [markerContent, ...content]
}

function listItemContent(li: HTMLElement, ctx: PdfHtmlOptions): Content[] {
  const checkbox = li.querySelector<HTMLInputElement>('input[type="checkbox"]')
  let content = blocksFrom(li, ctx)
  if (checkbox) {
    // GFM keeps the state only in the DOM: `checked` is a property, and
    // `hasAttribute` covers the markup the exporter writes for a static file.
    const checked = checkbox.checked || checkbox.hasAttribute('checked')
    content = prefixFirst(content, checked ? '[x] ' : '[ ] ')
  }
  return content.length > 0 ? content : [{ text: '' }]
}

function listBlock(el: HTMLElement, ctx: PdfHtmlOptions): Content | null {
  const items = Array.from(el.children)
    .filter((child) => child.tagName === 'LI')
    .map((li) => listItemContent(li as HTMLElement, ctx))
  if (items.length === 0) return null
  const ordered = el.tagName === 'OL'
  const content: Record<string, unknown> = {
    [ordered ? 'ol' : 'ul']: items,
    margin: [0, 0, 0, 6],
  }
  if (ordered) {
    const start = Number(el.getAttribute('start') ?? '1')
    if (Number.isFinite(start) && start > 1) content.start = start
  }
  return content as unknown as Content
}

function alignmentOf(cell: HTMLElement): 'left' | 'center' | 'right' | undefined {
  const value = (cell.style.textAlign || cell.getAttribute('align') || '').toLowerCase()
  return value === 'left' || value === 'center' || value === 'right' ? value : undefined
}

function tableBlock(el: HTMLElement, ctx: PdfHtmlOptions): Content | null {
  const table = el as HTMLTableElement
  const rows = Array.from(table.rows)
  if (rows.length === 0) return null

  const body: TableCell[][] = []
  let columns = 0
  for (const row of rows) {
    const cells = Array.from(row.cells)
    columns = Math.max(columns, cells.length)
    body.push(
      cells.map((cell) => {
        const content = blocksFrom(cell, ctx)
        const alignment = alignmentOf(cell)
        const value: Record<string, unknown> =
          content.length === 0
            ? { text: '' }
            : content.length === 1
              ? { ...(content[0] as unknown as Record<string, unknown>) }
              : { stack: content }
        if (alignment) value.alignment = alignment
        return value as TableCell
      }),
    )
  }
  if (columns === 0) return null
  for (const row of body) {
    while (row.length < columns) row.push({ text: '' })
  }

  // `thead` is the exporter's own header marker. A hand-written table whose
  // first row is all `<th>` is treated the same way, because that is what a
  // reader sees and what a PDF's repeating header rows are for.
  const headRows = table.tHead
    ? table.tHead.querySelectorAll('tr').length
    : rows[0] && Array.from(rows[0].cells).every((cell) => cell.tagName === 'TH')
      ? 1
      : 0

  return {
    table: {
      ...(headRows > 0 ? { headerRows: headRows } : {}),
      widths: new Array(columns).fill('*'),
      body,
    },
    layout: 'lightHorizontalLines',
    margin: [0, 4, 0, 10],
  } as unknown as Content
}

function imageBlocks(el: HTMLElement, ctx: PdfHtmlOptions): Content[] {
  const src = el.getAttribute('src') ?? ''
  // PDFKit decodes PNG and JPEG. The resolver hands this path a PNG for every
  // vault attachment, so anything else here is a payload the note itself
  // carried (an inline SVG, a WebP copy-paste) or a remote URL the export
  // refuses to fetch. Those become their description rather than failing the
  // whole document.
  if (/^data:image\/(?:png|jpe?g);base64,/i.test(src)) {
    const width = Math.max(1, ctx.contentWidthPt)
    // `max*` rather than `fit`: pdfmake's `fit` scales UP as well as down,
    // which turned a 32px icon into a full-page picture. These two cap the
    // picture at the printable area and leave a small one at its own size.
    // Both are read by pdfmake's DocMeasure; the bundled @types predate them,
    // hence the cast.
    return [
      {
        image: src,
        maxWidth: width,
        maxHeight: Math.max(1, Math.min(width * 1.5, ctx.contentHeightPt)),
        alignment: 'center',
        margin: [0, 4, 0, 8],
      } as unknown as Content,
    ]
  }
  const alt = normalized(el.getAttribute('alt')).trim()
  return alt ? [{ text: alt, italics: true, color: '#57606a', margin: [0, 0, 0, 6] }] : []
}

function footnoteBlock(el: HTMLElement, ctx: PdfHtmlOptions): Content[] {
  const marker = normalized(el.querySelector('.footnote-marker')?.textContent).trim()
  const body = el.querySelector('.footnote-body')
  const content = blocksFrom(body ?? el, ctx)
  const stack: Content[] = marker
    ? [{ ...fontedContent(marker), bold: true } as unknown as Content, ...content]
    : content
  return stack.length > 0 ? [{ stack, margin: [0, 0, 0, 6], color: '#57606a' }] : []
}

function elementBlocks(el: HTMLElement, ctx: PdfHtmlOptions): Content[] {
  // A display formula is a block of its own, not a paragraph: it is centred,
  // gets air above and below, and — when its structure had to be approximated —
  // keeps the TeX source beneath it. Both wrappers count: the renderer's own
  // `div.math-display` and KaTeX's inner `span.katex-display`.
  if (el.classList.contains('math-display') || el.classList.contains('katex-display')) {
    const math = mathTree(el)
    if (math) return mathMlToContent(math, { display: true })
    return []
  }
  switch (el.tagName) {
    case 'H1':
    case 'H2':
    case 'H3':
    case 'H4':
    case 'H5':
    case 'H6':
      return headingBlock(el)
    case 'P':
      return blockParagraph(el, ctx)
    case 'UL':
    case 'OL': {
      const list = listBlock(el, ctx)
      return list ? [list] : []
    }
    case 'LI':
      return [{ stack: listItemContent(el, ctx) }]
    case 'BLOCKQUOTE': {
      const content = blocksFrom(el, ctx)
      return content.length > 0 ? [{ stack: content, margin: [14, 0, 0, 8], color: '#57606a' }] : []
    }
    case 'PRE': {
      const text = el.textContent ?? ''
      if (text.length === 0) return []
      // Keep the code pane's shape, not only its characters: pdfmake honours
      // the newlines, and the background is what tells a reader it is code.
      return [
        {
          ...fontedContent(text),
          fontSize: 9,
          lineHeight: 1.25,
          background: '#f6f8fa',
          preserveLeadingSpaces: true,
          margin: [0, 2, 0, 8],
        } as unknown as Content,
      ]
    }
    case 'TABLE': {
      const table = tableBlock(el, ctx)
      return table ? [table] : []
    }
    case 'HR':
      return [
        {
          canvas: [
            {
              type: 'line',
              x1: 0,
              y1: 0,
              x2: Math.max(1, ctx.contentWidthPt),
              y2: 0,
              lineWidth: 1,
              lineColor: '#d0d7de',
            },
          ],
          margin: [0, 6, 0, 10],
        },
      ]
    case 'IMG':
      return imageBlocks(el, ctx)
    default: {
      if (el.classList.contains('footnote')) return footnoteBlock(el, ctx)
      const content = blocksFrom(el, ctx)
      if (content.length > 0) return content
      const text = normalized(el.textContent).trim()
      return text.length > 0
        ? [
            {
              ...fontedContent(text),
              margin: [0, 0, 0, 6],
            } as unknown as Content,
          ]
        : []
    }
  }
}

/** Convert the children of `parent` into block content. Inline content between
 *  two blocks is its own paragraph, which is what the browser would lay out. */
function blocksFrom(parent: Node, ctx: PdfHtmlOptions): Content[] {
  const out: Content[] = []
  let run: Content[] = []
  const flush = (): void => {
    const inline = trimRun(run)
    if (inline.length > 0) out.push({ text: inline, margin: [0, 0, 0, 6] })
    run = []
  }

  for (const child of Array.from(parent.childNodes)) {
    if (child.nodeType === 3) {
      const text = normalized(child.textContent)
      if (text === '') continue
      // Whitespace between two blocks is formatting, not a paragraph.
      if (!hasText(text) && run.length === 0) continue
      run.push(textItem(text, {}))
      continue
    }
    if (child.nodeType !== 1) continue
    const el = child as HTMLElement
    if (SKIP_TAGS.has(el.tagName)) continue
    if (BLOCK_TAGS.has(el.tagName)) {
      flush()
      out.push(...elementBlocks(el, ctx))
    } else {
      run.push(...inlineNodes(el, {}))
    }
  }
  flush()
  return out
}

/** The conversion entry point. `contentWidthPt` is threaded to the two places
 *  that need a width (rules and images), so the caller and the layout cannot
 *  disagree about the printable area. */
export function htmlToPdfContent(html: string, options: PdfHtmlOptions): PdfHtmlConversion {
  const parsed = new DOMParser().parseFromString(html, 'text/html')
  const body = parsed.body
  if (!body) return { content: [], plainText: '', hasMath: false }
  // Asked of the DOM rather than tracked through the walk: a formula inside a
  // table cell, a list item or a callout still needs the math faces, and a
  // counter threaded through every branch is a way to miss one.
  const hasMath = body.querySelector('math, .katex') !== null
  // `textContent` would include the exporter's own `<style>` (KaTeX CSS is
  // inlined into the head/body by some paths) and any script. The caller scans
  // this string for unsupported glyphs, so only what a reader sees belongs in
  // it.
  const readable = body.cloneNode(true) as HTMLElement
  readable.querySelectorAll('script,style,head,meta,title,link,base').forEach((el) => el.remove())
  // An image that cannot be embedded is printed as its alt text, so that text
  // is part of what the font has to draw and belongs in the coverage scan.
  readable.querySelectorAll('img').forEach((img) => {
    img.replaceWith(img.ownerDocument.createTextNode(img.getAttribute('alt') ?? ''))
  })
  // A formula is the same three copies here as it was in the walker: KaTeX's
  // visual glyph boxes, the MathML text, and the TeX source. Left in, a
  // Hangul scan or a coverage scan read all three — and the walker only ever
  // lays out the MathML. Each wrapper collapses to the text of its `<math>`
  // tree, annotation dropped.
  readable.querySelectorAll('.katex, .katex-display').forEach((wrapper) => {
    const math = wrapper.querySelector('math')
    if (!math) return
    math.querySelectorAll('annotation, annotation-xml').forEach((el) => el.remove())
    wrapper.replaceWith(math.ownerDocument.createTextNode(math.textContent ?? ' '))
  })
  return {
    content: blocksFrom(body, options),
    plainText: normalized(readable.textContent).trim(),
    hasMath,
  }
}
