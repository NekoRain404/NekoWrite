import { createApp, h, ref, type App, type ComponentPublicInstance, type VNode } from 'vue'
import type { EditorView } from '@milkdown/prose/view'
import type { Schema } from '@milkdown/prose/model'

import {
  createMathEditor,
  insertMathTemplate,
  upgradeMathEditor,
  warmMathLive,
  type MathEditorHandle,
} from './atoms'
import { insertMath } from './feature'
import { mathDialogMessages, type MathDialogMessages } from './messages'
import { MATH_PALETTE, MATH_PALETTE_GROUPS, type MathPaletteItem } from './palette'

export interface OpenMathOptions {
  mode: 'inline' | 'display'
  latex?: string
  existingPos?: number | null
  schema?: Schema
}

/**
 * The palette's layout lives with the dialog that renders it.
 *
 * editor-core writes class names and lets the host style them, but the palette
 * cannot wait for a host rule that does not exist yet: without a scroll
 * container its 47 buttons push the dialog past the viewport. The selector is
 * scoped to `.math-dialog`, so it cannot leak, and a host rule of equal or
 * greater specificity still overrides it. The element is unmounted with the
 * dialog.
 */
const PALETTE_STYLE = `
.math-dialog .math-palette {
  display: flex;
  flex-direction: column;
  gap: 8px;
  max-height: 180px;
  margin: 0 0 12px;
  overflow-y: auto;
}
.math-dialog .math-palette-heading {
  margin: 0 0 4px;
  color: var(--app-muted, #6b7280);
  font-size: 12px;
  font-weight: 600;
}
.math-dialog .math-palette-items {
  display: flex;
  gap: 4px;
  padding-bottom: 4px;
  overflow-x: auto;
}
.math-dialog .math-palette-button {
  flex: none;
  min-width: 32px;
  padding: 4px 8px;
  border: 1px solid var(--app-border, #d4d4d4);
  border-radius: var(--app-radius, 6px);
  background: var(--app-panel, transparent);
  color: var(--app-text, inherit);
  font: inherit;
  font-size: 14px;
  line-height: 1.4;
  white-space: nowrap;
  cursor: pointer;
}
.math-dialog .math-palette-button:hover {
  background: color-mix(in srgb, currentColor 10%, transparent);
}
`

/** One template button. `current` is read on click, never captured, because
 *  the lazy MathLive upgrade replaces the handle after the dialog has rendered:
 *  a click before it must land in the fallback, a click after it in the field. */
const paletteButton = (
  item: MathPaletteItem,
  current: () => MathEditorHandle | null,
): VNode =>
  h(
    'button',
    {
      type: 'button',
      class: 'math-palette-button',
      'aria-label': item.aria ?? item.label,
      title: item.latex,
      // Keep the caret in the math field: without this the button takes focus
      // on mousedown and the insertion point is lost before click arrives.
      onMousedown: (e: MouseEvent) => e.preventDefault(),
      onClick: () => {
        const handle = current()
        if (handle) insertMathTemplate(handle, item.latex)
      },
    },
    item.label,
  )

const renderPalette = (
  messages: MathDialogMessages,
  current: () => MathEditorHandle | null,
): VNode =>
  h(
    'div',
    { class: 'math-palette' },
    MATH_PALETTE_GROUPS.map((group) =>
      h('div', { class: 'math-palette-group', 'data-group': group }, [
        h('div', { class: 'math-palette-heading' }, messages.paletteGroup[group]),
        h(
          'div',
          { class: 'math-palette-items' },
          MATH_PALETTE.filter((item) => item.group === group).map((item) =>
            paletteButton(item, current),
          ),
        ),
      ]),
    ),
  )

export function openMathDialog(view: EditorView, opts: OpenMathOptions): void {
  warmMathLive()
  const overlay = document.createElement('div')
  overlay.className = 'math-overlay'
  document.body.appendChild(overlay)

  let mf: MathEditorHandle | null = null
  let resolved: 'inline' | 'display' = opts.mode
  let app: App | null = null
  // The dialog's own message area, filled in only by a refused insert — the one
  // outcome that keeps the dialog open.
  const refusal = ref<string | null>(null)
  // Set once the dialog is closed, so an upgrade that resolves late does not
  // attach a MathLive field to a host that is already detached.
  let closed = false
  const isEditingExisting = opts.existingPos != null && opts.schema != null

  /**
   * Give the host a working editor immediately, then swap in MathLive once its
   * (lazily imported) module arrives.
   *
   * `createMathEditor` degrades to a plain contenteditable box while MathLive is
   * still loading — and on the FIRST open it always is, because the import only
   * starts here. Without the upgrade the visual editor appeared only on some
   * later open, so a user's first formula got a bare text field. Upgrading
   * instead of blocking keeps the dialog usable at once, and the text already
   * typed is carried across.
   */
  const attachEditor = (el: HTMLElement): void => {
    const options = { value: opts.latex ?? '' }
    mf = createMathEditor(el, options)
    void upgradeMathEditor(el, () => mf?.getValue() ?? '').then((better) => {
      if (!better) return
      if (closed || !overlay.isConnected) {
        better.dispose()
        return
      }
      // Read, swap, then dispose: the confirm handler reads `mf` at any moment,
      // and a window where it pointed at a disposed editor would drop the user's
      // formula on confirm.
      //
      // The value is not read again here — the swap already carries it.
      // `upgradeMathEditor` read it at swap time and built this field with it,
      // so `better` holds what the user typed. Re-reading `mf` to re-apply it
      // asks the FALLBACK handle, whose getValue is the host's `textContent`:
      // the upgrade has just cleared that text, and it stays empty because
      // MathLive renders into a shadow root. The read returns '' and writing it
      // onto `better` undoes the carry — the formula that arrived empty.
      const previous = mf
      mf = better
      previous?.dispose()
    })
  }

  const cleanup = (): void => {
    closed = true
    mf?.dispose()
    mf = null
    app?.unmount()
    app = null
    overlay.remove()
  }

  const onConfirm = (): void => {
    // `dispose` stays false for exactly one outcome: a refused insert. The
    // dialog is the only place the typed LaTeX exists, so closing it would
    // destroy the user's work and any message afterwards would be an apology for
    // a loss. Every other outcome — an insert that landed, an empty field, a
    // throw from the dispatch — disposes, as it always has; a dialog that never
    // closes would be its own defect.
    let dispose = true
    try {
      const latex = mf?.getValue() ?? ''
      if (!latex.trim()) return
      const nodeMode = isEditingExisting ? opts.mode : resolved
      if (opts.existingPos != null && opts.schema) {
        const tr = view.state.tr
        const nodeType =
          nodeMode === 'inline' ? opts.schema.nodes.math_inline : opts.schema.nodes.math_display
        const node = nodeType.create({ latex })
        view.dispatch(tr.replaceWith(opts.existingPos, opts.existingPos + 1, node))
      } else if (!insertMath(view, latex, nodeMode)) {
        refusal.value = mathDialogMessages().refusalInCell
        dispose = false
      }
    } finally {
      if (dispose) cleanup()
    }
  }

  const onCancel = (): void => {
    cleanup()
  }

  app = createApp({
    setup() {
      const mode = ref<'inline' | 'display'>(opts.mode)
      const setMode = (m: 'inline' | 'display'): void => {
        if (isEditingExisting) return
        resolved = m
        mode.value = m
        // The message describes the mode just left. Keeping it while the user
        // picks the one that would work would accuse the wrong action.
        refusal.value = null
      }
      return () => {
        // Read per render rather than once at setup: a host that installs its
        // strings while the dialog is open still gets the new wording.
        const messages = mathDialogMessages()
        return h('div', { class: 'math-dialog', onClick: (e: MouseEvent) => e.stopPropagation() }, [
          h('div', { class: 'math-dialog-title' }, messages.title),
          h('div', {
            ref: (el: Element | ComponentPublicInstance | null) => {
              // Runs once when the host is created: attach the editor and queue
              // the MathLive upgrade.
              if (el && !mf) attachEditor(el as HTMLElement)
            },
            class: 'math-field-host',
          }),
          renderPalette(messages, () => mf),
          h('div', { class: 'math-mode-toggle' }, [
            h('label', [
              h('input', {
                type: 'radio',
                name: 'math-mode',
                checked: mode.value === 'inline',
                onChange: () => setMode('inline'),
              }),
              ` ${messages.inlineLabel}`,
            ]),
            h('label', [
              h('input', {
                type: 'radio',
                name: 'math-mode',
                checked: mode.value === 'display',
                onChange: () => setMode('display'),
              }),
              ` ${messages.displayLabel}`,
            ]),
          ]),
          // `role="alert"` so the refusal is announced, not just painted: the
          // dialog is not a native modal and focus does not move.
          refusal.value
            ? h('div', { class: 'math-dialog-refusal', role: 'alert' }, refusal.value)
            : null,
          h('div', { class: 'math-actions' }, [
            h('button', { onClick: onCancel }, messages.cancel),
            h('button', { class: 'primary', onClick: onConfirm }, messages.confirm),
          ]),
          h('style', PALETTE_STYLE),
        ])
      }
    },
  })

  overlay.addEventListener('click', (e) => {
    if (e.target === overlay) onCancel()
  })
  // Escape is the dialog's own dismissal, and it is the one gesture that does
  // not depend on finding the Cancel button: without it a keyboard user had no
  // way out but to confirm a formula they did not want.
  overlay.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape') return
    e.preventDefault()
    e.stopPropagation()
    onCancel()
  })
  app.mount(overlay)
  ;(overlay.firstElementChild as HTMLElement | null)?.focus?.()
}
