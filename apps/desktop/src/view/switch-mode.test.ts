import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia, type Pinia } from 'pinia'
import { switchViewMode } from './switch-mode'
import { setRenderedFlush } from '../services/editor-ownership'
import { useViewStore } from '../stores/view'

let pinia: Pinia

beforeEach(() => {
  pinia = createPinia()
  setActivePinia(pinia)
})

afterEach(() => {
  setRenderedFlush(null)
})

describe('switchViewMode', () => {
  it('waits for the pane being left to publish before flipping', async () => {
    const view = useViewStore()
    let flushed = false
    setRenderedFlush(async () => {
      flushed = true
    })

    const pending = switchViewMode(view, 'source')
    // The user still sees the old pane while its debounce is being drained.
    expect(view.mode).toBe('rendered')
    await pending

    expect(flushed).toBe(true)
    expect(view.mode).toBe('source')
  })

  it('does nothing when the requested mode is already active', async () => {
    const view = useViewStore()
    let flushes = 0
    setRenderedFlush(async () => {
      flushes += 1
    })

    await switchViewMode(view, 'rendered')

    expect(flushes).toBe(0)
  })
})
