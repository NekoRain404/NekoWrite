/**
 * The question a single close asks about an untitled document.
 *
 * Closing a dirty tab with no path is the one close whose answer cannot be a
 * write: there is no file to write until the user names one, so the X first has
 * to ask whether they want to save at all. The Save-As dialog is the second
 * question, not the first — the old order opened a file picker the user had not
 * asked for and left "don't save" with no route at all.
 *
 * This is a listener registry rather than a component import for the same reason
 * `services/errors` is: the tabs store is instantiated in tests with no dialogs
 * mounted. A listener that answers `'cancel'` is the default when none is
 * subscribed, because a prompt nobody can see must not silently save or discard.
 */

export type UntitledCloseAnswer = 'save' | 'discard' | 'cancel'

export interface UntitledCloseRequest {
  count: number
  resolve(answer: UntitledCloseAnswer): void
}

const listeners = new Set<(request: UntitledCloseRequest) => void>()

export function requestUntitledClosePrompt(count = 1): Promise<UntitledCloseAnswer> {
  return new Promise((resolve) => {
    if (listeners.size === 0) {
      // No surface is mounted (a store test, or a window that failed to build
      // its dialogs). Cancelling keeps the text; guessing either answer would
      // lose it without the user having seen a question.
      resolve('cancel')
      return
    }
    const request: UntitledCloseRequest = { count, resolve }
    for (const listener of [...listeners]) listener(request)
  })
}

export function onUntitledClosePrompt(
  listener: (request: UntitledCloseRequest) => void,
): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}
