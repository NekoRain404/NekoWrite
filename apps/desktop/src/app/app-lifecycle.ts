import { getCurrentWindow, type CloseRequestedEvent } from '@tauri-apps/api/window'
import { useTabsStore } from '../stores/tabs'
import { useAppearanceStore } from '../stores/appearance'
import { createUnflushableRescue } from '../stores/unflushable-rescue'
import { createUntitledRescue } from '../stores/untitled-rescue'
import type { WindowTracking } from './window-state'
import { flushSourceEdits } from '../services/source-view'
import { notifyError, notifyRecovery } from '../services/errors'
import { requestUntitledVaultSwitch } from './recovery-closed-loop'
import { t } from '../i18n'

export interface AppLifecycleHandle {
  /** Register OS-theme, window-visibility, window-blur, before-unload and (in
   *  Tauri) the native close-requested listener. */
  mount(): void
  /** Flush session/window state, dispose the runtime and detach every listener.
   *  Idempotent. This is the single app teardown entry point: it owns BOTH the
   *  runtime disposal (vault switch / recovery / index / plugins / editor session
   *  / window tracking) and this module's own listeners. */
  unmount(): void
}

function isTauriRuntime(): boolean {
  return typeof (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ !== 'undefined'
}

/**
 * App-level window lifecycle: system-theme tracking, autosave-on-blur, and the
 * close-save that must never drop unsaved work. The load path lives in
 * appBootstrap; this module is only about the browser/window listeners and the
 * closure save.
 *
 * Close is handled two ways, and both ask the same question the same way — the
 * source pane is flushed BEFORE it, because `dirty` is set at the publish and a
 * burst still inside its debounce window is exactly the case that would be lost
 * (`hasUnsavedWorkAfterFlush`):
 *   - In the packaged Tauri app, the window `close-requested` listener runs the
 *     real save: when unsaved work exists it PREVENTS the close, reconciles the
 *     tabs whose first read has not landed (their typing moves to a tab of its
 *     own, which the save-as prompt then covers — `reconcilePlaceholders` in
 *     `tab-close.ts`), `flushDirty()`s the rest (and routes unnamed dirty tabs
 *     through the existing save-as prompt path), and only then closes. If a save
 *     fails the window stays open so the work is not lost — and when it failed
 *     because the file refuses the write, the user is offered the one route out
 *     that does not need that file (a copy under another name,
 *     `stores/unflushable-rescue.ts` — the same route "Close all" takes),
 *     because "some files could not be saved" on its own leaves them with an X
 *     that never works.
 *   - In the browser Demo (no Tauri runtime, no `close-requested`), the
 *     `beforeunload` fallback just prompts, because an async flush cannot be
 *     reliably awaited during an unload.
 *
 * `onBeforeUnload` stays idempotent and always captures the session + window
 * geometry so a hot teardown still persists layout. `onCloseRequested` is
 * re-entrancy-guarded (`closing`) so the `win.close()` it issues to finish the
 * native close is allowed through a second time.
 */
export function createAppLifecycle(deps: {
  windowTracking: WindowTracking
  /** Called from `unmount()` to tear down the application runtime (vault switch /
   *  recovery / index / plugins / editor session / window tracking). Wired by the
   *  composition root (`App.vue`) so the runtime and lifecyle cleanup paths meet. */
  disposeRuntime?: () => void
}): AppLifecycleHandle {
  const tabs = useTabsStore()
  const appearance = useAppearanceStore()
  let unlistenMedia: (() => void) | null = null
  let unlistenCloseRequested: (() => void) | null = null
  /**
   * Bumped by every mount and every unmount. `onCloseRequested` resolves after
   * an await, and a teardown — or a later mount — can overtake it; the
   * registration that lands then belongs to a cycle that is over, and only the
   * continuation holding it can release it (unmount() sees whatever the
   * variable holds, which is nothing or a newer one).
   */
  let closeRegistrationSeq = 0
  let blurSaving = false
  let closing = false
  let mounted = false

  // Save on window blur when enabled, but only for tabs with unsaved work so a
  // mere focus change never produces a no-op write or a spurious history entry.
  function onWindowBlur(): void {
    if (!appearance.autosaveOnBlur) return
    const tab = tabs.activeTab
    if (!tab?.dirty || blurSaving) return
    blurSaving = true
    // `saveTab` rather than `saveActive`: losing focus is not the user asking
    // for anything, and a save that answers a refusal with a file dialog would
    // throw a picker into whatever window they just switched to. The same rule
    // covers a tab that has no path yet — `saveTab` will not name a new file for
    // a caller that does not speak for the user (`TabSaveOptions`), so a blur
    // over an untitled note writes nothing and leaves it dirty.
    void tabs.saveTab(tab.id).finally(() => {
      blurSaving = false
    })
  }

  /**
   * A minimized or fully covered window still animates: the webview keeps its
   * timeline running and the compositor keeps producing frames nobody sees.
   * `visibilitychange` is the only signal the DOM gives for that state, so mirror
   * it onto the root element and let one stylesheet rule (`styles/motion.css`)
   * pause the animations app-wide. An attribute rather than a class keeps the
   * state inspectable from CSS alone, and removing it on "visible" means no
   * component has to distinguish "false" from "absent".
   */
  function onVisibilityChange(): void {
    const root = document.documentElement
    if (document.hidden) root.setAttribute('data-window-hidden', 'true')
    else root.removeAttribute('data-window-hidden')
  }

  /**
   * The way out of a close that a refused save would otherwise block forever:
   * the copy route, one loop for both controls that need it
   * (`stores/unflushable-rescue.ts` — "Close all" asks the same question through
   * the store, and a second copy of the loop is how the two came to disagree).
   *
   * Wired to THIS store's own ports, and called at the same point it always was:
   * `reconcilePlaceholders` → `flushDirty` → this rescue → the untitled prompt.
   */
  const rescueUnflushableTabs = createUnflushableRescue({
    listTabs: () => tabs.tabs,
    t,
    notifyRecovery,
    saveTab: (id, opts) => tabs.saveTab(id, opts),
    saveUntilSettled: (id) => tabs.saveUntilSettled(id),
  })

  /**
   * The question this close asks about untitled dirty tabs, at the moment the
   * window actually goes (`stores/untitled-rescue.ts`, where the loop lives —
   * "Close all" and the vault switch ask the same factory for it).
   *
   * It is asked HERE, and not of a snapshot taken before the prompt, because the
   * prompt is a corner toast with no focus trap: the app stays live while the
   * user reads it, and every tab they can type into is one they can type into
   * DURING it. `getCurrentWindow().close()` below ends the process, and with it
   * every autosave timer the typing armed.
   */
  const rescueUntitledTabs = createUntitledRescue({
    listUntitledDirty: () => tabs.untitledDirtyTabs(),
    listTabs: () => tabs.tabs,
    ask: (count) =>
      requestUntitledVaultSwitch({
        count,
        notify: notifyRecovery,
        // The close-all wording: the default names a vault switch, which is not
        // what this user is doing.
        messageKey: 'tabs.untitledCloseAllMsg',
      }),
    settle: (id, opts) => tabs.saveUntilSettled(id, opts),
    // A tab the user chose to discard leaves the set as the answer arrives, as
    // it always did: a later refusal can still keep the window open, and a tab
    // they ruled on must not be waiting behind it.
    onDiscard: (tab) => tabs.removeTab(tab.id),
  })

  /**
   * Is anything unsaved — asked about text the panes have actually published?
   *
   * Both routes below ask this for one purpose, "is the work about to be lost",
   * and both used to ask it of `dirty` alone. `dirty` is set at the PUBLISH, and
   * the source pane coalesces a burst for `SOURCE_SNAPSHOT_DEBOUNCE_MS`
   * (`services/code-mirror-host.ts`), so while the user is typing every tab
   * reads clean and the answer was "nothing to lose" about the sentence in front
   * of them: the window went over it, and the Demo confirm was never raised.
   *
   * The flush is the SOURCE pane's, the one pane that can be behind the flag —
   * the rendered pane marks its tab at the keystroke
   * (`features/editor/controller/editor-persistence.ts`), so a tab it holds text
   * in is already dirty, and the save that follows flushes it before its own
   * write (`tab-save.ts`).
   *
   * One function for both callers because the rule IS "flush, then ask", and a
   * second copy of a rule is how two routes come to disagree. Not inside
   * `hasUnsavedWork()`: that is a query, and a predicate that publishes a pane
   * behind the caller's back is the coupling §10.3 keeps out of the store. And
   * not an await — `flushSourceEdits()` is synchronous, which is what lets the
   * `beforeunload` route, that cannot await at all, have it.
   */
  function hasUnsavedWorkAfterFlush(): boolean {
    flushSourceEdits()
    return tabs.hasUnsavedWork()
  }

  // With autosave on, a dirty tab's pending timer may never fire if the window
  // is closed first. Rather than silently losing those edits, prompt the user
  // (the webview surfaces the native "leave?" confirm); the crash-recovery
  // history path still preserves the last autosaved snapshot on reopen. Kept as
  // the browser-Demo fallback where an async flush cannot be awaited.
  function onBeforeUnload(e?: BeforeUnloadEvent): void {
    // The flush is all this route can do: it publishes the pending burst into
    // the tab (and arms that tab's autosave), but the save itself is an await
    // and an unload has nowhere to put one. It is what makes the question below
    // about the text the user can see, and the confirm is what saves it.
    if (hasUnsavedWorkAfterFlush()) {
      e?.preventDefault()
      if (e) e.returnValue = t('tabs.unsavedWorkPrompt')
    }
    tabs.captureSession()
    deps.windowTracking.flush()
  }

  // Native close (Tauri). `close-requested` CAN await an async save, so this is
  // where dirty work is really flushed — not merely prompted.
  async function onCloseRequested(e: CloseRequestedEvent): Promise<void> {
    // The `win.close()` we issue to finish a prevented close re-fires this event;
    // let that second request through without preventing it again.
    if (closing) return
    // Before the question, not after it: this read is in FRONT of the
    // `flushDirty()` that would otherwise have flushed, so a gate answered on
    // the flag alone returns here over a burst nothing has published.
    if (!hasUnsavedWorkAfterFlush()) {
      // Nothing to save: capture session/geometry and allow the native close.
      tabs.captureSession()
      deps.windowTracking.flush()
      return
    }
    // There IS unsaved work: prevent the close and flush it first.
    e.preventDefault()
    closing = true
    try {
      // A tab whose first read has not landed is a placeholder — an EMPTY
      // document wearing the note's path — and nothing can write it, so the
      // `flushDirty()` below answers false for it forever, and the copy prompt
      // below cannot deliver either (its save is refused for the same reason).
      // The X therefore did nothing, on every press: a user could not close the
      // application. What the user typed into that tab is not the note's text
      // and must not go to the note's file, so it moves to a tab of its own
      // first — the SAME step, in the same place (before the flush and before
      // the untitled prompt), that `closeAll` runs. One function, both routes.
      await tabs.reconcilePlaceholders()
      const flushed = await tabs.flushDirty()
      if (!flushed && !(await rescueUnflushableTabs())) {
        // A path'd save failed, and the user did not (or could not) route the
        // text elsewhere — keep the window open so the work is not lost. The
        // wording is this path's own: the shared sentence describes a vault
        // switch, which is not what the user just tried to do.
        notifyError(t('tabs.unsavedWorkBlockerClose'))
        return
      }
      // Unnamed dirty docs need a Save-As dialog a background flush must not open,
      // so route them through the existing keep-or-discard prompt, saving each (or
      // discarding) before the window closes. Asked at the moment the window goes
      // rather than at the moment the set was first read, and repeated while the
      // flush's answer is overtaken by typing — see `rescueUntitledTabs`.
      if (!(await rescueUntitledTabs())) {
        notifyError(t('tabs.unsavedWorkBlockerClose'))
        return
      }
      // All work is on disk (or explicitly discarded): capture + flush, then close.
      tabs.captureSession()
      deps.windowTracking.flush()
      // With `closing` still true, the re-fired close-requested falls through and
      // allows the native close.
      await getCurrentWindow().close()
    } catch {
      // Never let an unexpected save/flush error swallow the user's X. Try the
      // native close; if even that fails, fall back to destroy so the process
      // cannot become unclosable. Data protection is still best-effort above.
      notifyError(t('tabs.unsavedWorkBlockerClose'))
      await getCurrentWindow().close().catch(async () => {
        await getCurrentWindow().destroy().catch(() => undefined)
      })
    } finally {
      closing = false
    }
  }

  function mount(): void {
    if (mounted) return
    mounted = true
    closeRegistrationSeq += 1
    const registration = closeRegistrationSeq
    if (typeof window.matchMedia === 'function') {
      const mq = window.matchMedia('(prefers-color-scheme: dark)')
      const onChange = (): void => {
        appearance.touchSystem()
      }
      if (typeof mq.addEventListener === 'function') {
        mq.addEventListener('change', onChange)
        unlistenMedia = (): void => mq.removeEventListener('change', onChange)
      }
    }
    window.addEventListener('blur', onWindowBlur)
    window.addEventListener('beforeunload', onBeforeUnload)
    document.addEventListener('visibilitychange', onVisibilityChange)
    // The app can boot into a hidden window - a restored session minimized by
    // the window manager - and then no `visibilitychange` arrives to mark it;
    // applying the current state here is what keeps the first hidden frame from
    // running a full animation budget.
    onVisibilityChange()
    if (isTauriRuntime()) {
      void (async () => {
        try {
          const win = getCurrentWindow()
          const off = await win.onCloseRequested(onCloseRequested)
          // The registration settles after an await: a teardown that already
          // ran must release it here, because nothing else holds its
          // unsubscriber (the `disposed` shape `useNoteGraph` uses).
          if (registration !== closeRegistrationSeq) {
            off()
            return
          }
          unlistenCloseRequested = off
        } catch {
          // A missing/broken Tauri bridge must not break the app; the browser
          // `beforeunload` confirm remains the fallback. Only clear what this
          // cycle owns — a newer one may have registered meanwhile.
          if (registration === closeRegistrationSeq) unlistenCloseRequested = null
        }
      })()
    }
  }

  function unmount(): void {
    // Flush once even if mount() never ran, so a hot teardown of an unstubbed
    // shell still captures the session and window geometry. This must run BEFORE
    // runtime disposal (which releases window tracking), so the freshest layout is
    // persisted.
    onBeforeUnload()
    // Dispose the runtime: cancel in-flight vault switches / recovery, detach the
    // index coordinator (unsubscribes the fs watcher), deactivate plugins, destroy
    // editor sessions and release window tracking. Idempotent.
    deps.disposeRuntime?.()
    unlistenMedia?.()
    unlistenMedia = null
    // Any close registration still in flight is now superseded, and will
    // release itself when it lands.
    closeRegistrationSeq += 1
    unlistenCloseRequested?.()
    unlistenCloseRequested = null
    window.removeEventListener('blur', onWindowBlur)
    window.removeEventListener('beforeunload', onBeforeUnload)
    document.removeEventListener('visibilitychange', onVisibilityChange)
    // The pause is a property of the running window, not of the session: a hot
    // teardown must leave no attribute behind for the next mount to inherit.
    document.documentElement.removeAttribute('data-window-hidden')
    deps.windowTracking.dispose()
    mounted = false
  }

  return { mount, unmount }
}
