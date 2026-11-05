import { describe, expect, it } from 'vitest'
import { extensionOf, isEditablePreview, isNotePath, isPreviewable, previewKindOf } from './file-preview'

describe('extensionOf', () => {
  it('reads the last dot of the final segment, for either separator', () => {
    expect(extensionOf('/vault/notes/a.md')).toBe('md')
    expect(extensionOf('C:\\vault\\notes\\a.MDX')).toBe('mdx')
    expect(extensionOf('vault/archive.tar.gz')).toBe('gz')
    expect(extensionOf('/vault/no-extension')).toBe('')
  })

  it('does not read a dotfile as an extension', () => {
    expect(extensionOf('/vault/.env')).toBe('')
    expect(extensionOf('/vault/.gitignore')).toBe('')
    expect(extensionOf('/vault/.hidden.txt')).toBe('txt')
  })
})

describe('previewKindOf', () => {
  it('classifies the kinds the preview pane renders', () => {
    expect(previewKindOf('/vault/pictures/cat.png')).toBe('image')
    expect(previewKindOf('/vault/pictures/cat.SVG')).toBe('image')
    expect(previewKindOf('/vault/papers/paper.pdf')).toBe('pdf')
    expect(previewKindOf('/vault/media/clip.mp4')).toBe('video')
    expect(previewKindOf('/vault/media/voice.mp3')).toBe('audio')
    expect(previewKindOf('/vault/notes/todo.txt')).toBe('text')
    expect(previewKindOf('/vault/data/table.csv')).toBe('text')
    expect(previewKindOf('/vault/site/index.html')).toBe('html')
    expect(previewKindOf('/vault/site/page.HTM')).toBe('html')
  })

  it('leaves documents to the editor', () => {
    for (const path of ['a.md', 'a.MDX', 'a.markdown', 'dir/b.md']) {
      expect(isNotePath(path)).toBe(true)
      expect(previewKindOf(path)).toBe('unsupported')
      expect(isPreviewable(path)).toBe(false)
    }
  })

  it('offers an editor only for text and HTML', () => {
    expect(isEditablePreview('text')).toBe(true)
    expect(isEditablePreview('html')).toBe(true)
    for (const kind of ['image', 'pdf', 'video', 'audio', 'unsupported'] as const) {
      expect(isEditablePreview(kind)).toBe(false)
    }
  })

  it('says unsupported rather than guessing at a binary', () => {
    expect(previewKindOf('/vault/archive.zip')).toBe('unsupported')
    expect(previewKindOf('/vault/program')).toBe('unsupported')
    expect(isPreviewable('/vault/archive.zip')).toBe(true)
  })
})
