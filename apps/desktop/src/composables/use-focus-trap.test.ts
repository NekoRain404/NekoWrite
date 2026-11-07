/* eslint-disable vue/one-component-per-file -- a test file legitimately defines
 * a small host component via defineComponent to exercise the focus trap. */
import { afterEach, describe, expect, it } from 'vitest'
import { createApp, defineComponent, h, nextTick, ref, type App as VueApp, type Ref } from 'vue'

import { useFocusTrap } from './use-focus-trap'

let mounted: VueApp[] = []

afterEach(() => {
  mounted.forEach((app) => app.unmount())
  mounted = []
  document.body.innerHTML = ''
})

/** Minimal host that renders a dialog container with two focusable buttons.
 *  `activeRef` is supplied by the test so the trap can be toggled externally. */
const Host = defineComponent({
  props: { activeRef: { type: Object, required: true } },
  setup(props) {
    const container = ref<HTMLElement | null>(null)
    useFocusTrap(container, props.activeRef as Ref<boolean>)
    return () =>
      h('div', { ref: container, class: 'dialog' }, [
        h('button', { class: 'first' }, 'First'),
        h('button', { class: 'second' }, 'Second'),
      ])
  },
})

function mount(active: Ref<boolean>): void {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(Host, { activeRef: active })
  app.mount(host)
  mounted.push(app)
}

/** The same trap, in a container whose class names the nesting level. */
const NamedHost = defineComponent({
  props: {
    activeRef: { type: Object, required: true },
    name: { type: String, required: true },
  },
  setup(props) {
    const container = ref<HTMLElement | null>(null)
    useFocusTrap(container, props.activeRef as Ref<boolean>)
    return () =>
      h('div', { ref: container, class: `dialog ${props.name}`, tabindex: -1 }, [
        h('button', { class: 'first' }, 'First'),
        h('button', { class: 'second' }, 'Second'),
      ])
  },
})

function mountNamed(active: Ref<boolean>, name: string): void {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(NamedHost, { activeRef: active, name })
  app.mount(host)
  mounted.push(app)
}

const settle = async (): Promise<void> => {
  await nextTick()
  await new Promise((r) => setTimeout(r, 0))
}

describe('useFocusTrap', () => {
  it('focuses the first focusable element on activation', async () => {
    mount(ref(true))
    await settle()
    expect(document.querySelector<HTMLElement>('.first')).toBe(document.activeElement)
  })

  it('wraps forward to the first element when tabbing from the last element', async () => {
    mount(ref(true))
    await settle()
    document.querySelector<HTMLElement>('.second')!.focus()
    const dialog = document.querySelector<HTMLDivElement>('.dialog')!
    dialog.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', bubbles: true }))
    expect(document.querySelector<HTMLElement>('.first')).toBe(document.activeElement)
  })

  it('wraps backward to the last element when shift-tabbing from the first element', async () => {
    mount(ref(true))
    await settle()
    document.querySelector<HTMLElement>('.first')!.focus()
    const dialog = document.querySelector<HTMLDivElement>('.dialog')!
    dialog.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, bubbles: true }),
    )
    expect(document.querySelector<HTMLElement>('.second')).toBe(document.activeElement)
  })

  it('keeps focus inside the container when tabbing from a non-focusable start', async () => {
    mount(ref(true))
    await settle()
    const dialog = document.querySelector<HTMLDivElement>('.dialog')!
    dialog.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', bubbles: true }))
    expect(document.activeElement).toBeTruthy()
    expect(dialog.contains(document.activeElement)).toBe(true)
  })

  it('takes Shift+Tab from the container to the last control, not out of the dialog', async () => {
    mount(ref(true))
    await settle()
    const dialog = document.querySelector<HTMLDivElement>('.dialog')!
    // Dialogs focus their own root on open (`tabindex="-1"`); Shift+Tab from
    // there used to walk backward into the toolbar behind the overlay.
    dialog.focus()
    const event = new KeyboardEvent('keydown', {
      key: 'Tab',
      shiftKey: true,
      bubbles: true,
      cancelable: true,
    })
    dialog.dispatchEvent(event)
    expect(event.defaultPrevented).toBe(true)
    expect(document.querySelector<HTMLElement>('.second')).toBe(document.activeElement)
  })

  it('lets only the topmost trap handle Tab when dialogs are stacked', async () => {
    const outer = ref(true)
    const inner = ref(false)
    mountNamed(outer, 'outer')
    mountNamed(inner, 'inner')
    await settle()
    inner.value = true
    await settle()

    const innerFirst = document.querySelector<HTMLElement>('.inner .first')!
    innerFirst.focus()
    const event = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true })
    innerFirst.dispatchEvent(event)
    // The outer trap sees focus outside itself; before the stack rule it
    // prevented the key and pulled focus to its own first control.
    expect(event.defaultPrevented).toBe(false)
    expect(document.activeElement).toBe(innerFirst)

    // Closing the top dialog returns the keyboard to the one below.
    inner.value = false
    await settle()
    innerFirst.focus()
    const after = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true })
    innerFirst.dispatchEvent(after)
    expect(after.defaultPrevented).toBe(true)
    expect(document.querySelector<HTMLElement>('.outer .first')).toBe(document.activeElement)
  })

  it('restores focus to the previously focused element on deactivation', async () => {
    const outside = document.createElement('button')
    document.body.appendChild(outside)
    outside.focus()

    const active = ref(true)
    mount(active)
    await settle()
    active.value = false
    await settle()
    expect(document.activeElement).toBe(outside)
  })

  it('does nothing when active stays false', async () => {
    mount(ref(false))
    await settle()
    expect(document.activeElement).not.toBe(document.querySelector<HTMLElement>('.first'))
  })
})
