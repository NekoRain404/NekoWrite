/**
 * The outline's current-section highlight.
 *
 * The panes measure the workspace; this component only hears their report. The
 * cases below drive that report directly — a published heading lights its row
 * and is brought into view, a document switch clears it — so the outline's half
 * of the contract is pinned without mounting CodeMirror or Milkdown.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, ref, type App as VueApp } from 'vue'
import OutlineList from './OutlineList.vue'
import type { OutlineItem } from '../../../services/outline'

const OUTLINE_POSITION_EVENT = 'nekowite:outline-position'
const OUTLINE_POSITION_REQUEST_EVENT = 'nekowite:outline-position-request'

const ITEMS: OutlineItem[] = [
  { level: 1, text: 'Alpha', line: 0, index: 0 },
  { level: 2, text: 'Beta', line: 3, index: 1 },
  { level: 2, text: 'Gamma', line: 8, index: 2 },
]

let app: VueApp | null = null
let host: HTMLElement
let scrollIntoView: ReturnType<typeof vi.fn>
let scrolled: HTMLElement[]
const originalScrollIntoView = HTMLElement.prototype.scrollIntoView

function mount(initial: OutlineItem[] = ITEMS) {
  const items = ref<OutlineItem[]>(initial)
  const noteOpen = ref(true)
  host = document.createElement('div')
  document.body.appendChild(host)
  app = createApp({
    setup() {
      return () =>
        h(OutlineList, {
          items: items.value,
          noteOpen: noteOpen.value,
        })
    },
  })
  app.mount(host)
  return { items, noteOpen }
}

function publish(item: OutlineItem | null): void {
  window.dispatchEvent(
    new CustomEvent(OUTLINE_POSITION_EVENT, {
      detail: { tabId: 't1', pane: 'rendered', item },
    }),
  )
}

function rows(): HTMLElement[] {
  return [...host.querySelectorAll<HTMLElement>('.outline-item')]
}

/** The auto-scroll watcher awaits a tick of its own before touching the row. */
async function settle(): Promise<void> {
  await nextTick()
  await nextTick()
}

beforeEach(() => {
  scrolled = []
  scrollIntoView = vi.fn(function (this: HTMLElement) {
    scrolled.push(this)
  })
  ;(HTMLElement.prototype as { scrollIntoView?: unknown }).scrollIntoView = scrollIntoView
  document.body.innerHTML = ''
})

afterEach(() => {
  app?.unmount()
  app = null
  host?.remove()
  if (originalScrollIntoView) HTMLElement.prototype.scrollIntoView = originalScrollIntoView
  else delete (HTMLElement.prototype as { scrollIntoView?: unknown }).scrollIntoView
  document.body.innerHTML = ''
})

describe('OutlineList current section', () => {
  it('highlights the heading a pane reports as current', async () => {
    mount()

    publish(ITEMS[1])
    await nextTick()

    const [alpha, beta, gamma] = rows()
    expect(beta!.classList.contains('is-active')).toBe(true)
    expect(beta!.getAttribute('aria-current')).toBe('location')
    expect(beta!.dataset.active).toBe('true')
    expect(alpha!.classList.contains('is-active')).toBe(false)
    expect(gamma!.classList.contains('is-active')).toBe(false)
  })

  it('asks the panes where they are when the panel opens', async () => {
    // A panel opened after the reader scrolled away gets no scroll event of its
    // own; the request is what makes the current row appear at all.
    const requests: Event[] = []
    const respond = (event: Event): void => {
      requests.push(event)
      publish(ITEMS[2])
    }
    window.addEventListener(OUTLINE_POSITION_REQUEST_EVENT, respond)
    try {
      mount()
      await settle()

      expect(requests).toHaveLength(1)
      expect(rows()[2]!.classList.contains('is-active')).toBe(true)
    } finally {
      window.removeEventListener(OUTLINE_POSITION_REQUEST_EVENT, respond)
    }
  })

  it('brings the current row into view without moving the others', async () => {
    mount()

    publish(ITEMS[2])
    await settle()

    expect(scrollIntoView).toHaveBeenCalledTimes(1)
    expect(scrollIntoView).toHaveBeenCalledWith({ block: 'nearest', inline: 'nearest' })
    expect(scrolled[0]).toBe(rows()[2])
  })

  it('clears the highlight when the pane reports a document without headings', async () => {
    mount()
    publish(ITEMS[1])
    await nextTick()
    expect(rows()[1]!.classList.contains('is-active')).toBe(true)

    publish(null)
    await nextTick()

    expect(rows().some((row) => row.classList.contains('is-active'))).toBe(false)
  })

  it('ignores a stale heading that is not one of the rows on screen', async () => {
    mount()

    publish({ level: 2, text: 'Gone', line: 99, index: 9 })
    await nextTick()

    expect(rows().some((row) => row.classList.contains('is-active'))).toBe(false)
  })

  it('resets when the document changes', async () => {
    const { items } = mount()
    publish(ITEMS[1])
    await nextTick()
    expect(rows()[1]!.classList.contains('is-active')).toBe(true)

    items.value = [
      { level: 1, text: 'Other', line: 0, index: 0 },
      { level: 2, text: 'Section', line: 4, index: 1 },
    ]
    await nextTick()

    expect(rows().some((row) => row.classList.contains('is-active'))).toBe(false)
  })

  it('keeps the current row when the same headings are parsed again', async () => {
    const { items } = mount()
    publish(ITEMS[1])
    await nextTick()

    // Editing body text re-parses the note; the outline's identity is unchanged,
    // so the row the reader is in stays highlighted.
    items.value = ITEMS.map((item) => ({ ...item }))
    await nextTick()

    expect(rows()[1]!.classList.contains('is-active')).toBe(true)
  })

  it('clears the highlight when the outline is unmounted from the note', async () => {
    const { noteOpen } = mount()
    publish(ITEMS[1])
    await nextTick()

    noteOpen.value = false
    await nextTick()

    expect(rows()).toHaveLength(0)
  })
})
