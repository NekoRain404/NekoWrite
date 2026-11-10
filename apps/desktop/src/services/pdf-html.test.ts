/**
 * The HTML-to-pdfmake walker, tested on the shapes the exporter emits.
 *
 * The point of these cases is coverage of the document, not of pdfmake's
 * layout: every supported element has to arrive in the content array, and an
 * element the walker does not know has to arrive as its text. A conversion
 * that silently drops a paragraph is the failure this file exists to catch.
 */
import { describe, expect, it } from 'vitest'
import { htmlToPdfContent } from './pdf-html'

const PAGE = { contentWidthPt: 400, contentHeightPt: 560 }

function convert(html: string) {
  return htmlToPdfContent(
    `<!DOCTYPE html><html><head><title>T</title></head><body>${html}</body></html>`,
    PAGE,
  )
}

function json(value: unknown): string {
  return JSON.stringify(value)
}

describe('htmlToPdfContent', () => {
  it('converts headings and paragraphs, keeping inline emphasis', () => {
    const { content, plainText } = convert(
      '<h1>Title</h1><p>plain <strong>bold</strong> <em>italic</em> <code>code</code> ' +
        '<a href="https://example.test/x">link</a> <mark>mark</mark> <del>gone</del></p>',
    )
    expect(content).toHaveLength(2)
    expect(json(content[0])).toContain('Title')
    expect(json(content[0])).toContain('"fontSize":22')
    const body = json(content[1])
    expect(body).toContain('"bold":true')
    expect(body).toContain('"italics":true')
    expect(body).toContain('"decoration":"lineThrough"')
    expect(body).toContain('"link":"https://example.test/x"')
    expect(body).toContain('"background":"#fff3b0"')
    expect(plainText).toContain('plain bold italic code link mark gone')
  })

  it('does not turn a javascript: href into a link', () => {
    const { content } = convert('<p><a href="javascript:alert(1)">safe text</a></p>')
    expect(json(content)).not.toContain('"link"')
    expect(json(content)).toContain('safe text')
  })

  it('converts ordered and unordered lists, with GFM task state as glyphs', () => {
    const { content } = convert(
      '<ul class="contains-task-list">' +
        '<li class="task-list-item"><input type="checkbox" disabled checked>' +
        '<span class="task-list-item-body"><p>done</p></span></li>' +
        '<li class="task-list-item"><input type="checkbox" disabled>' +
        '<span class="task-list-item-body"><p>todo</p></span></li>' +
        '</ul><ol start="3"><li><p>third</p></li></ol>',
    )
    const text = json(content)
    // The bundled faces have neither U+2610 nor U+2611; ASCII markers are the
    // honest glyph for an exported task list.
    expect(text).toContain('[x] ')
    expect(text).toContain('[ ] ')
    expect(text).toContain('"ol"')
    expect(text).toContain('"start":3')
  })

  it('converts a table with a header row and column alignment', () => {
    const { content } = convert(
      '<table><thead><tr><th>h1</th><th>h2</th></tr></thead>' +
        '<tbody><tr><td style="text-align: right">1</td><td>2</td></tr></tbody></table>',
    )
    expect(content).toHaveLength(1)
    const text = json(content)
    expect(text).toContain('"table"')
    expect(text).toContain('"headerRows":1')
    expect(text).toContain('"alignment":"right"')
    expect(text).toContain('h1')
  })

  it('keeps a data-URL image and falls back to alt text for anything else', () => {
    const png = 'data:image/png;base64,AAAA'
    const { content } = convert(
      `<p><img src="${png}" alt="one"></p><p><img src="https://example.test/a.webp" alt="remote"></p>`,
    )
    const text = json(content)
    expect(text).toContain(`"image":"${png}"`)
    expect(text).toContain('"maxWidth":400')
    expect(text).toContain('remote')
  })

  it('caps an image at the printable height, not at a page-and-a-half', () => {
    // pdfmake cannot split an image across pages: one taller than the printable
    // area is placed past the bottom margin and clipped, which is a picture
    // that silently never appears.
    const { content } = convert('<p><img src="data:image/png;base64,AAAA" alt="tall"></p>')
    const image = content[0] as unknown as { maxHeight: number; maxWidth: number }
    expect(image.maxWidth).toBe(400)
    expect(image.maxHeight).toBe(560)
  })

  it('keeps a picture that shares a paragraph with words', () => {
    // The inline path used to fold the image into its alt text, so a note with
    // a sentence and a picture on one line lost the picture entirely.
    const png = 'data:image/png;base64,AAAA'
    const { content } = convert(`<p>see this <img src="${png}" alt="inline pic"> please</p>`)
    const text = json(content)
    expect(text).toContain('see this')
    expect(text).toContain(`"image":"${png}"`)
    expect(text).toContain('please')
    expect(text).not.toContain('inline pic')
  })

  it('converts blockquotes, preformatted code, rules and footnote text', () => {
    const { content } = convert(
      '<blockquote><p>quoted</p></blockquote>' +
        '<pre><code>const a = 1;\n  const b = 2;</code></pre><hr>' +
        '<div class="footnote" id="fn-1"><span class="footnote-marker">[1]</span>' +
        '<div class="footnote-body"><p>the note<a class="footnote-backref" href="#fnref-1">↩</a></p></div></div>',
    )
    const text = json(content)
    expect(text).toContain('quoted')
    expect(text).toContain('const a = 1;')
    expect(text).toContain('"canvas"')
    expect(text).toContain('[1]')
    expect(text).toContain('the note')
  })

  it('degrades unknown structures to their text instead of dropping them', () => {
    const { content, plainText } = convert(
      '<div class="callout"><widget data-x="1"><p>inside the widget</p></widget></div>' +
        '<custom-inline-not-known>loose text</custom-inline-not-known>',
    )
    const text = json(content)
    expect(text).toContain('inside the widget')
    expect(text).toContain('loose text')
    expect(plainText).toContain('loose text')
  })

  it('ignores script and style content', () => {
    const { content, plainText } = convert(
      '<script>alert(1)</script><style>.x{color:red}</style><p>visible</p>',
    )
    expect(json(content)).toContain('visible')
    expect(plainText).not.toContain('alert(1)')
    expect(plainText).not.toContain('color:red')
  })

  it('keeps words apart across inline elements', () => {
    const { content } = convert('<p><strong>one</strong> <em>two</em> three</p>')
    const text = content[0] as { text: Array<{ text: string }> }
    expect(text.text.map((item) => item.text).join('')).toBe('one two three')
  })
})
