// Referenced so consumer packages compiling this source see the lazy
// `mathlive/static.css` module type (the desktop tsconfig has no `*.css`
// wildcard for library files).
// eslint-disable-next-line @typescript-eslint/triple-slash-reference
/// <reference path="./mathlive-css.d.ts" />
import type * as MathLiveNS from 'mathlive'

type MathLiveGlobal = {
  convertLatexToMarkup?(latex: string): string
  MathfieldElement?: typeof MathLiveNS.MathfieldElement
}

type MathLiveModule = typeof MathLiveNS

let mathlivePromise: Promise<MathLiveModule | null> | null = null
let mathliveModule: MathLiveModule | null = null

/**
 * Everything waiting to be told that MathLive is here.
 *
 * A listener list rather than one promise each, because the loader **retries**: a failed import clears
 * `mathlivePromise` (`catch` below) so the next caller starts a fresh attempt, while a promise the caller
 * already holds can never resolve to that later success. A node view that bound itself to the failed
 * attempt would keep showing the LaTeX source text after a retry had quietly succeeded — the very symptom
 * the notification exists to end.
 */
const readyListeners = new Set<() => void>()

function loadMathLive(): Promise<MathLiveModule | null> {
  if (!mathlivePromise) {
    mathlivePromise = import('mathlive')
      .then(async (mod) => {
        // MathLive's field styles are only needed once the math editor is
        // actually opened; load them on demand (rather than statically during
        // app bootstrap) so the startup bundle stays free of MathLive's CSS.
        // A CSS failure is cosmetic — the field just renders unstyled.
        try {
          await import('mathlive/static.css')
        } catch {
          /* no-op */
        }
        mathliveModule = mod
        // The listeners are told *here*, not by the promise: this runs once per successful attempt,
        // including a retry after a failure, and it runs before anyone can be handed a stale handle.
        for (const listener of [...readyListeners]) listener()
        readyListeners.clear()
        return mod
      })
      .catch(() => {
        mathlivePromise = null
        mathliveModule = null
        return null
      })
  }
  return mathlivePromise
}

export function warmMathLive(): Promise<void> {
  return loadMathLive().then(() => undefined)
}

/** Whether a render happening *now* can use MathLive. See {@link whenMathLiveReady} for the other half. */
export function mathLiveReady(): boolean {
  const live = getMathLive()
  return typeof live?.convertLatexToMarkup === 'function'
}

/**
 * Call `listener` when MathLive arrives, and answer the way to stop waiting.
 *
 * It fires for a **later** arrival only: a caller that can render right now asks {@link mathLiveReady}
 * first, so a node view opened after the library is loaded renders once instead of twice. The unsubscribe
 * matters because these listeners outlive views — a note can be closed while the import is still running.
 */
export function whenMathLiveReady(listener: () => void): () => void {
  readyListeners.add(listener)
  return () => readyListeners.delete(listener)
}

function getMathLive(): MathLiveGlobal | null {
  const w = globalThis as unknown as { MathLive?: MathLiveGlobal }
  if (w.MathLive) return w.MathLive
  if (mathliveModule) return mathliveModule as MathLiveGlobal
  return null
}

export interface MathEditorHandle {
  getValue(): string
  setValue(latex: string): void
  /**
   * Insert `latex` at the caret, keeping the text already in the field.
   *
   * The dialog's palette needs an edit, not a replacement: `setValue` would
   * discard the formula the user is editing. Focus returns to the field as
   * part of the operation, because the click that asked for the template took
   * it away.
   */
  insert(latex: string): void
  focus(): void
  dispose(): void
}

/**
 * Apply a palette template through `handle` and leave the caret in the field.
 *
 * A separate function keeps the palette's intent in one place and gives the
 * focus half of the action a name: an `insert` implementation that forgets to
 * refocus would otherwise turn every palette click into a click that ends
 * typing.
 */
export function insertMathTemplate(handle: MathEditorHandle, latex: string): void {
  handle.insert(latex)
  handle.focus()
}

/**
 * Insert into a plain contenteditable host without replacing its content.
 *
 * The Range path is the load-bearing one: happy-dom (where the tests run) has
 * no `document.execCommand`, and engines that do have it may report success
 * while changing nothing. Where it genuinely works it is preferred, because
 * the insertion joins the native undo stack.
 */
function insertIntoContentEditable(el: HTMLElement, latex: string): void {
  // The palette button took focus on mousedown (the dialog prevents that, but
  // an insert may also be triggered programmatically), and the selection the
  // caret lives in is only usable once the box is focused again.
  el.focus()
  const selection = typeof document.getSelection === 'function' ? document.getSelection() : null
  const range = selection && selection.rangeCount > 0 ? selection.getRangeAt(0) : null
  // A caret anywhere else in the document is not this field's caret; appending
  // is safer than inserting a stray text node into the editor behind the dialog.
  const inEditor = range !== null && el.contains(range.commonAncestorContainer)

  if (range && inEditor && typeof document.execCommand === 'function') {
    const before = el.textContent ?? ''
    try {
      const applied = document.execCommand('insertText', false, latex)
      // A true that changed nothing is the silent no-op some engines ship, so
      // the resulting text — not the return value — decides whether to stop.
      if (applied && (el.textContent ?? '') !== before) return
    } catch {
      /* fall through to the Range path */
    }
  }

  if (range && inEditor) {
    range.deleteContents()
    const node = document.createTextNode(latex)
    range.insertNode(node)
    range.setStartAfter(node)
    range.collapse(true)
    selection?.removeAllRanges()
    selection?.addRange(range)
  } else {
    // No caret in the box (first open, or focus went elsewhere): append, the
    // one position that cannot destroy the existing formula.
    el.appendChild(document.createTextNode(latex))
    if (selection) {
      const end = document.createRange()
      end.selectNodeContents(el)
      end.collapse(false)
      selection.removeAllRanges()
      selection.addRange(end)
    }
  }
  // Programmatic insertion fires no `input`, and every consumer (the dialog's
  // value, a preview) listens for that event rather than polling the DOM.
  el.dispatchEvent(new Event('input', { bubbles: true }))
}

/**
 * Swap the fallback editor inside `el` for a MathLive field, carrying the
 * current value across.
 *
 * Returns the new handle, or null when MathLive could not be used (the caller
 * then keeps the fallback, which is still a working editor).
 */
export async function upgradeMathEditor(
  el: HTMLElement,
  /** Read the CURRENT text at swap time, not at call time: the load is async,
   *  and anything the user typed while it was in flight would otherwise be
   *  replaced by the value captured before they typed it. */
  currentValue: () => string,
  onChange?: (latex: string) => void,
): Promise<MathEditorHandle | null> {
  const mod = await loadMathLive()
  if (!mod || typeof mod.MathfieldElement !== 'function') return null
  const current = currentValue()
  // Drop everything the fallback left in the host (its text node and the
  // contenteditable attribute) or the MathLive field would sit beside stale text.
  el.textContent = ''
  el.removeAttribute('contenteditable')
  const handle = createMathEditor(el, { value: current, onChange })
  return handle
}

/** MathLive commands that attach a caller-supplied string to an HTML
 *  attribute. `\htmlClass` writes the class attribute unescaped, so a note can
 *  break out of it and inject markup; `\htmlStyle` can pin an overlay over the
 *  editor. They have no place in a note, and a formula is user content — strip
 *  them (and keep the visible argument) before anything renders or edits them.
 *  See `docs/SECURITY.md` §2. */
const LATEX_HTML_COMMANDS = new Set(['htmlClass', 'htmlStyle', 'cssId', 'htmlData', 'href'])

function skipSpace(input: string, from: number): number {
  let i = from
  while (i < input.length && /\s/.test(input[i]!)) i += 1
  return i
}

/** The index just past the balanced group that starts at `start`. */
function groupEnd(input: string, start: number, open: string, close: string): number {
  let depth = 0
  for (let i = start; i < input.length; i += 1) {
    if (input[i] === open) depth += 1
    else if (input[i] === close) {
      depth -= 1
      if (depth === 0) return i + 1
    }
  }
  return input.length
}

export function stripLatexHtmlCommands(latex: string): string {
  let out = ''
  let i = 0
  while (i < latex.length) {
    if (latex[i] !== '\\') {
      out += latex[i]
      i += 1
      continue
    }
    const command = /^\\([a-zA-Z]+)/.exec(latex.slice(i))
    if (!command || !LATEX_HTML_COMMANDS.has(command[1]!)) {
      out += latex[i]
      i += 1
      continue
    }
    let j = skipSpace(latex, i + command[0].length)
    // The attribute argument (and any optional argument before it) goes away.
    if (latex[j] === '[') j = groupEnd(latex, j, '[', ']')
    j = skipSpace(latex, j)
    if (latex[j] === '{') j = groupEnd(latex, j, '{', '}')
    j = skipSpace(latex, j)
    // The visible argument stays; only its braces are dropped.
    if (latex[j] === '{') {
      const end = groupEnd(latex, j, '{', '}')
      out += latex.slice(j + 1, end - 1)
      i = end
    } else {
      i = j
    }
  }
  return out
}

export function renderLatexMarkup(latex: string): string {
  const safe = stripLatexHtmlCommands(latex)
  const { convertLatexToMarkup } = getMathLive() ?? {}
  if (typeof convertLatexToMarkup === 'function') {
    try {
      return convertLatexToMarkup(safe)
    } catch {
      /* fall through */
    }
  }
  warmMathLive()
  return safe.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}

/**
 * Create the BEST editor `el` can host, waiting for MathLive if it is still
 * loading.
 *
 * `createMathEditor` degrades to a plain contenteditable box when MathLive has
 * not finished its lazy import yet — which is exactly the state on the FIRST
 * open of the dialog, so a user's first formula got a bare text field and the
 * visual editor only appeared on some later open. Callers that can wait should
 * await this instead; the sync version stays for the instant-but-degraded path.
 *
 * Resolves to `null` when MathLive is genuinely unavailable (offline, blocked),
 * in which case the caller keeps whatever it already had.
 */
export async function createMathEditorWhenReady(
  el: HTMLElement,
  options: { value?: string; onChange?: (latex: string) => void } = {},
): Promise<MathEditorHandle | null> {
  const mod = await loadMathLive()
  if (!mod || typeof mod.MathfieldElement !== 'function') return null
  return createMathEditor(el, options)
}

export function createMathEditor(
  el: HTMLElement,
  options: { value?: string; onChange?: (latex: string) => void } = {},
): MathEditorHandle {
  const value = stripLatexHtmlCommands(options.value ?? '')
  const { MathfieldElement: MFE } = getMathLive() ?? {}
  if (typeof MFE === 'function') {
    const mfe = new MFE()
    mfe.value = value
    const onInput = (): void => options.onChange?.(mfe.value)
    mfe.addEventListener('input', onInput)
    el.appendChild(mfe)
    return {
      getValue: () => mfe.value,
      setValue: (l) => {
        mfe.value = l
      },
      // MathLive inserts at its own selection and keeps the existing formula.
      // Focus follows the insert, as the palette contract promises.
      insert: (latex) => {
        mfe.insert(latex)
        mfe.focus()
      },
      focus: () => mfe.focus(),
      dispose: () => {
        mfe.removeEventListener('input', onInput)
        mfe.remove()
      },
    }
  }
  warmMathLive()
  el.setAttribute('contenteditable', 'true')
  el.textContent = value
  const onInput = (): void => options.onChange?.(el.textContent ?? '')
  el.addEventListener('input', onInput)
  return {
    getValue: () => el.textContent ?? '',
    setValue: (l) => {
      el.textContent = l
    },
    insert: (latex) => insertIntoContentEditable(el, latex),
    focus: () => el.focus(),
    dispose: () => {
      el.removeEventListener('input', onInput)
      el.removeAttribute('contenteditable')
    },
  }
}
