import { afterEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App as VueApp } from 'vue'
import UntitledCloseDialog from './UntitledCloseDialog.vue'

let mounted: VueApp[] = []

function mount(): { host: HTMLElement; answers: string[] } {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const answers: string[] = []
  const app = createApp(UntitledCloseDialog, {
    count: 1,
    onAnswer: (answer: string) => answers.push(answer),
  })
  app.mount(host)
  mounted.push(app)
  return { host, answers }
}

describe('UntitledCloseDialog', () => {
  afterEach(() => {
    mounted.forEach((app) => app.unmount())
    mounted = []
    document.body.innerHTML = ''
  })

  it('offers save, discard and cancel as three separate answers', async () => {
    const { host, answers } = mount()
    await nextTick()
    const buttons = [...host.querySelectorAll<HTMLButtonElement>('button')]
    expect(buttons.map((b) => b.textContent?.trim())).toEqual(['取消', '不保存', '保存'])
    buttons[2].click()
    buttons[1].click()
    buttons[0].click()
    expect(answers).toEqual(['save', 'discard', 'cancel'])
  })

  it('answers cancel on Escape', async () => {
    const { answers } = mount()
    await nextTick()
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    expect(answers).toEqual(['cancel'])
  })
})
