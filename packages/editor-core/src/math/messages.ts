/**
 * User-visible strings for the math dialog.
 *
 * editor-core is a reusable package with no i18n of its own, so the dialog used
 * to ship hardcoded Chinese inside an otherwise localizable app. The host
 * installs its own strings here, the same way it does for the image node view;
 * the English defaults keep a bare consumer (tests, the demo page) working
 * unchanged.
 */

export interface MathDialogMessages {
  /** Dialog heading: insert a new formula or edit an existing one. */
  title: string
  /** Radio label for inline math. The `$..$` delimiters are part of the text. */
  inlineLabel: string
  /** Radio label for display math. The `$$..$$` delimiters are part of the text. */
  displayLabel: string
  cancel: string
  confirm: string
  /** Headings for the template palette's three groups. */
  paletteGroup: {
    structure: string
    common: string
    greek: string
  }
  /**
   * A display-math insert was refused because the caret is in a table cell.
   *
   * The engine refuses rather than letting the block split the table, so the
   * dialog stays open and must say why instead of appearing to do nothing.
   */
  refusalInCell: string
}

const DEFAULTS: MathDialogMessages = {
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

let messages: MathDialogMessages = { ...DEFAULTS, paletteGroup: { ...DEFAULTS.paletteGroup } }

/** Install the host's strings. Pass null (or omit keys) to restore defaults. */
export function configureMathDialogMessages(next: Partial<MathDialogMessages> | null): void {
  messages = next
    ? {
        ...DEFAULTS,
        ...next,
        // Merged separately so a host that localizes one group does not lose
        // the other two to the spread.
        paletteGroup: { ...DEFAULTS.paletteGroup, ...next.paletteGroup },
      }
    : { ...DEFAULTS, paletteGroup: { ...DEFAULTS.paletteGroup } }
}

/** The strings the dialog currently renders. */
export function mathDialogMessages(): MathDialogMessages {
  return messages
}
