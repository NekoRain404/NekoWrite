import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest'
import {
  createMathEditor,
  createMathEditorWhenReady,
  insertMathTemplate,
  renderLatexMarkup,
  stripLatexHtmlCommands,
  upgradeMathEditor,
  warmMathLive,
} from './atoms'

const { MFE, instances } = vi.hoisted(() => {
  type MockMathfield = HTMLElement & {
    value: string
    inserted: string[]
    focuses: number
    insert(latex: string): void
    focus(): void
  }
  const instances: MockMathfield[] = []
  class MockMFE extends HTMLElement {
    value = ''
    inserted: string[] = []
    focuses = 0
    constructor() {
      super()
      instances.push(this)
    }
    insert(latex: string): void {
      this.inserted.push(latex)
    }
    focus(): void {
      this.focuses += 1
    }
  }
  customElements.define('math-field-mock', MockMFE)
  return { MFE: MockMFE, instances }
})

vi.mock('mathlive', () => ({ MathfieldElement: MFE, convertLatexToMarkup: undefined }))

describe('renderLatexMarkup', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('returns MathLive markup when available', () => {
    vi.stubGlobal('MathLive', { convertLatexToMarkup: (s: string) => `<math>${s}</math>` })
    expect(renderLatexMarkup('E=mc^2')).toBe('<math>E=mc^2</math>')
  })

  it('never hands HTML-attaching commands to MathLive', () => {
    const seen: string[] = []
    vi.stubGlobal('MathLive', {
      convertLatexToMarkup: (value: string) => {
        seen.push(value)
        return `<math>${value}</math>`
      },
    })
    expect(renderLatexMarkup('\\htmlClass{evil}{x}')).toBe('<math>x</math>')
    expect(seen).toEqual(['x'])
  })

  it('degrades to escaped latex when MathLive unavailable', () => {
    vi.stubGlobal('MathLive', undefined)
    expect(renderLatexMarkup('a < b')).toBe('a &lt; b')
  })
})

describe('stripLatexHtmlCommands', () => {
  it('removes the attribute of a MathLive HTML command and keeps the visible text', () => {
    expect(stripLatexHtmlCommands('\\htmlClass{evil"}{x}')).toBe('x')
    expect(stripLatexHtmlCommands('\\htmlStyle{position:fixed;inset:0}{x}')).toBe('x')
    expect(stripLatexHtmlCommands('\\cssId{id}{x}')).toBe('x')
    expect(stripLatexHtmlCommands('\\htmlData{data}{x}')).toBe('x')
    expect(stripLatexHtmlCommands('\\href{https://evil.example}{click}')).toBe('click')
  })

  it('handles braces inside the attribute value', () => {
    expect(stripLatexHtmlCommands('\\htmlStyle{background:url("a{b}")}{x}')).toBe('x')
  })

  it('leaves ordinary formulas alone', () => {
    expect(stripLatexHtmlCommands('\\frac{a}{b}+x^2')).toBe('\\frac{a}{b}+x^2')
  })

  it('drops an unterminated command rather than passing the markup through', () => {
    expect(stripLatexHtmlCommands('\\htmlClass{evil')).toBe('')
  })
})

describe('createMathEditor', () => {
  beforeEach(() => {
    instances.length = 0
  })

  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('uses MathfieldElement and fires onChange on input', async () => {
    await warmMathLive()
    const el = document.createElement('div')
    const onChange = vi.fn()
    const editor = createMathEditor(el, { value: 'x^2', onChange })
    expect(instances).toHaveLength(1)
    const mfe = instances[0]
    expect(mfe.value).toBe('x^2')
    mfe.dispatchEvent(new Event('input'))
    expect(onChange).toHaveBeenCalledWith('x^2')
    editor.setValue('y^3')
    expect(mfe.value).toBe('y^3')
    expect(editor.getValue()).toBe('y^3')
    expect(el.contains(mfe as unknown as Node)).toBe(true)
    editor.dispose()
    expect(el.contains(mfe as unknown as Node)).toBe(false)
  })

  it('insert() delegates to the MathLive field and keeps focus in it', async () => {
    await warmMathLive()
    const el = document.createElement('div')
    const editor = createMathEditor(el, { value: 'a+' })
    const mfe = instances[0]

    editor.insert('\\alpha')
    expect(mfe.inserted).toEqual(['\\alpha'])
    expect(mfe.focuses, 'the insert leaves the caret in the field').toBe(1)

    editor.focus()
    expect(mfe.focuses).toBe(2)
    // Insertion is MathLive's job; the handle must still report the whole
    // current value, not just what was inserted by the palette.
    expect(editor.getValue()).toBe('a+')
  })

  it('contenteditable fallback fires onChange on input', () => {
    vi.stubGlobal('MathLive', {})
    const el = document.createElement('div')
    const onChange = vi.fn()
    const editor = createMathEditor(el, { value: 'a < b', onChange })
    expect(el.getAttribute('contenteditable')).toBe('true')
    el.dispatchEvent(new Event('input'))
    expect(onChange).toHaveBeenCalledWith('a < b')
    editor.setValue('c^2')
    expect(editor.getValue()).toBe('c^2')
    editor.dispose()
    expect(el.getAttribute('contenteditable')).toBeNull()
  })

  it('inserts into the fallback value without replacing it and refocuses the box', () => {
    vi.stubGlobal('MathLive', {})
    const el = document.createElement('div')
    document.body.appendChild(el)
    const onChange = vi.fn()
    const editor = createMathEditor(el, { value: 'a+', onChange })

    editor.insert('\\frac{}{}')

    expect(editor.getValue(), 'existing text must survive a template').toBe('a+\\frac{}{}')
    expect(document.activeElement).toBe(el)
    expect(onChange).toHaveBeenLastCalledWith('a+\\frac{}{}')
    editor.dispose()
    el.remove()
  })

  it('inserts at the caret, not at the end', () => {
    vi.stubGlobal('MathLive', {})
    const el = document.createElement('div')
    document.body.appendChild(el)
    const editor = createMathEditor(el, { value: 'a+b' })

    const text = el.firstChild as Text
    const range = document.createRange()
    range.setStart(text, 2)
    range.collapse(true)
    const selection = document.getSelection() as Selection
    selection.removeAllRanges()
    selection.addRange(range)

    editor.insert('\\alpha')

    expect(editor.getValue()).toBe('a+\\alphab')
    editor.dispose()
    el.remove()
  })
})

describe('insertMathTemplate', () => {
  it('inserts through the handle and then focuses it', () => {
    const calls: string[] = []
    const handle = {
      getValue: () => '',
      setValue: () => undefined,
      insert: (latex: string) => {
        calls.push(`insert:${latex}`)
      },
      focus: () => {
        calls.push('focus')
      },
      dispose: () => undefined,
    }

    insertMathTemplate(handle, '\\beta')

    expect(calls).toEqual(['insert:\\beta', 'focus'])
  })
})

describe('upgradeMathEditor', () => {
  beforeEach(() => {
    instances.length = 0
  })

  it('replaces the fallback with a MathLive field and carries the value over', async () => {
    // The fallback is what `createMathEditor` produces while MathLive is still
    // loading — always the case on the first open of the dialog. Without the
    // upgrade the user's first formula got a bare text box.
    const el = document.createElement('div')
    document.body.appendChild(el)
    // Simulate the fallback state: contenteditable plus a text node.
    el.setAttribute('contenteditable', 'true')
    el.textContent = 'x+1'

    const upgraded = await upgradeMathEditor(el, () => 'x+1')

    expect(upgraded).not.toBeNull()
    expect(el.getAttribute('contenteditable')).toBeNull()
    expect(el.textContent).toBe('') // fallback text removed
    expect(el.querySelector('math-field-mock')).not.toBeNull()
    expect(upgraded!.getValue()).toBe('x+1') // value carried over
  })

  it('reads the value at SWAP time, not when the upgrade was requested', async () => {
    // The load is async, so anything typed while it is in flight must survive:
    // capturing the value at call time replaced the user's typing with whatever
    // was there before ('' on a freshly opened dialog).
    const el = document.createElement('div')
    document.body.appendChild(el)
    let typed = 'early'
    const pending = upgradeMathEditor(el, () => typed)
    typed = 'late'
    const upgraded = await pending
    expect(upgraded!.getValue()).toBe('late')
  })

  it('leaves the host untouched when MathLive is unavailable', async () => {
    const el = document.createElement('div')
    document.body.appendChild(el)
    el.setAttribute('contenteditable', 'true')
    el.textContent = 'y'
    vi.resetModules()
    vi.doMock('mathlive', () => ({ MathfieldElement: undefined, convertLatexToMarkup: undefined }))
    const mod = await import('./atoms')
    const upgraded = await mod.upgradeMathEditor(el, () => 'y')
    expect(upgraded).toBeNull()
    expect(el.getAttribute('contenteditable')).toBe('true')
    expect(el.textContent).toBe('y')
    vi.doUnmock('mathlive')
    vi.resetModules()
  })
})

describe('createMathEditorWhenReady', () => {
  it('produces a real MathLive field on the first call', async () => {
    instances.length = 0
    const el = document.createElement('div')
    document.body.appendChild(el)
    const editor = await createMathEditorWhenReady(el, { value: 'a^2' })
    expect(editor).not.toBeNull()
    expect(el.querySelector('math-field-mock')).not.toBeNull()
    expect(editor!.getValue()).toBe('a^2')
  })
})
