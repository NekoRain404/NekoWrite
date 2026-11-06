import { afterEach, describe, expect, it } from 'vitest'

import { configureMathDialogMessages, mathDialogMessages, type MathDialogMessages } from './messages'

/**
 * A copy of the defaults, written out instead of derived from the module: the
 * point of this test is to pin what a bare consumer sees, and asking the
 * module for the answer would make a changed default pass.
 */
const ENGLISH_DEFAULTS: MathDialogMessages = {
  title: 'Insert / edit formula',
  inlineLabel: 'Inline $…$',
  displayLabel: 'Display $$…$$',
  cancel: 'Cancel',
  confirm: 'Confirm',
  paletteGroup: {
    structure: 'Structure',
    common: 'Common',
    greek: 'Greek letters',
  },
  refusalInCell:
    'Display math $$…$$ cannot be inserted inside a table cell — it would split the table in two. Use inline math $…$ instead, or insert it outside the table.',
}

afterEach(() => {
  configureMathDialogMessages(null)
})

describe('math dialog messages', () => {
  it('ships English defaults for every string the dialog renders', () => {
    expect(mathDialogMessages()).toEqual(ENGLISH_DEFAULTS)
  })

  it('installs host strings and keeps unspecified defaults', () => {
    configureMathDialogMessages({
      title: 'Formel einfügen',
      cancel: 'Abbrechen',
      paletteGroup: { structure: 'Struktur', common: 'Häufig', greek: 'Griechisch' },
    })

    const messages = mathDialogMessages()
    expect(messages.title).toBe('Formel einfügen')
    expect(messages.cancel).toBe('Abbrechen')
    expect(messages.confirm, 'an unspecified key keeps its default').toBe('Confirm')
    expect(messages.paletteGroup.common).toBe('Häufig')
  })

  it('restores the defaults when configured with null', () => {
    configureMathDialogMessages({ confirm: 'Los' })
    expect(mathDialogMessages().confirm).toBe('Los')

    configureMathDialogMessages(null)

    expect(mathDialogMessages()).toEqual(ENGLISH_DEFAULTS)
  })
})
