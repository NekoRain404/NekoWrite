/**
 * User-visible strings for the table size dialog.
 *
 * `editor-core` is a reusable package with no i18n of its own, so this dialog
 * shipped hardcoded Chinese inside an app that now offers six interface
 * languages. The host installs its own strings here, the same way it does for
 * the image node view and the formula dialog; the English defaults keep a bare
 * consumer (tests, the demo page) working unchanged.
 */

export interface TableDialogMessages {
  /** Dialog heading. */
  title: string
  /** Stepper label for the number of rows (header row included). */
  rows: string
  /** Stepper label for the number of columns. */
  columns: string
  cancel: string
  confirm: string
  /**
   * Said when the insert is refused because the caret sits inside a cell:
   * a block table inside a cell would be lifted out and split the host table.
   */
  refusalInCell: string
}

const DEFAULTS: TableDialogMessages = {
  title: 'Insert table',
  rows: 'Rows',
  columns: 'Columns',
  cancel: 'Cancel',
  confirm: 'Confirm',
  refusalInCell:
    'A table cannot be inserted inside a table cell — it would split the current table in two. Close this dialog, move the caret outside the table, and insert it there.',
}

let messages: TableDialogMessages = { ...DEFAULTS }

/** Install the host's strings. Pass null (or omit keys) to restore defaults. */
export function configureTableDialogMessages(next: Partial<TableDialogMessages> | null): void {
  messages = next ? { ...DEFAULTS, ...next } : { ...DEFAULTS }
}

/** The strings the dialog currently renders. */
export function tableDialogMessages(): TableDialogMessages {
  return messages
}
