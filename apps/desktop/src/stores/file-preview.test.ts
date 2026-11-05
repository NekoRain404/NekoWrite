import { beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useFilePreviewStore } from './file-preview'

describe('file preview store', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('names the file and decides its kind when opened', () => {
    const preview = useFilePreviewStore()
    preview.open('/vault/papers/Paper.pdf')
    expect(preview.request).toEqual({
      path: '/vault/papers/Paper.pdf',
      name: 'Paper.pdf',
      kind: 'pdf',
    })
  })

  it('keeps the platform separator when deriving the name', () => {
    const preview = useFilePreviewStore()
    preview.open('C:\\vault\\pictures\\cat.png')
    expect(preview.request?.name).toBe('cat.png')
    expect(preview.request?.kind).toBe('image')
  })

  it('closes back to no preview', () => {
    const preview = useFilePreviewStore()
    preview.open('/vault/a.txt')
    preview.close()
    expect(preview.request).toBeNull()
  })

  it('parks a different file behind the leave guard, then consumes it', () => {
    const preview = useFilePreviewStore()
    preview.open('/vault/a.txt')
    preview.setLeaveGuard(() => false)
    preview.open('/vault/b.png')

    expect(preview.request?.path).toBe('/vault/a.txt')
    expect(preview.pendingPath).toBe('/vault/b.png')
    expect(preview.consumePending()).toBe(true)
    expect(preview.request?.path).toBe('/vault/b.png')
    expect(preview.pendingPath).toBeNull()
  })

  it('opens directly when the guard allows it', () => {
    const preview = useFilePreviewStore()
    preview.open('/vault/a.txt')
    preview.setLeaveGuard(() => true)
    preview.open('/vault/b.png')
    expect(preview.request?.path).toBe('/vault/b.png')
    expect(preview.pendingPath).toBeNull()
  })
})
