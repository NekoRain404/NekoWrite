/**
 * The pet window's wiring: what it draws, what it says about a task, and where a click goes.
 *
 * `usePetLifecycle` (D3) owns the *lifetime* — the subscription, the holds, the two scopes — and
 * this owns the two things a lifetime cannot: the character the window draws (read from the host,
 * and re-read when another window changes it) and the aggregate the sprite plays. Keeping them
 * apart is what lets each be tested on its own: a lifecycle test never needs a spritesheet, and a
 * mood test never needs a subscription.
 *
 * Three decisions are the acceptance clauses rather than taste:
 *
 * - **The appearance is *read*, never polled.** The host publishes an applied settings write on
 *   `pet-settings-changed`, and this listens: a character chosen in the main window's settings
 *   reaches a window that is already open, without a timer asking a file whether it changed. A
 *   domain this window does not draw from is ignored, so a write to `care` costs one comparison.
 * - **A read that failed is stated, not hidden.** The three arms of `PetAppearance` are states, and
 *   a rejected read is a fourth — "the host could not answer" — which the window says in the
 *   host's own words. Drawing nothing is also a state, and the difference between them is what
 *   tells a user whether their character is missing or their backend is.
 * - **The mood is derived, never stored.** `buildPetTaskView` is a function of the tasks and a
 *   clock (§9's 快照到展示), so a task list that changed while the window was hidden produces the
 *   right pose the moment it is shown again — there is no state to have gone stale.
 *
 * The clock is this file's, and it is a *hold*: §7.1 stops the drawing when the pet is hidden, and
 * a timer that kept recomputing a mood for a window nobody is looking at would be the same class
 * of work as animating it. The caller that hides the pet releases the drawing scope, which stops
 * this with it.
 */
import { computed, onScopeDispose, shallowRef, type ComputedRef, type ShallowRef } from 'vue'
import { isPetAppearance } from '../../../platform/gateways/pet-contracts'
import type {
  PetSettingsChange,
  PetTaskProjection,
  PetWindowGateway,
} from '../../../platform/gateways/pet-contracts'
import type { SpriteClock } from '../rendering/animation-bindings'
import { buildPetTaskView, type PetTaskMood } from '../services/pet-task-view'
import {
  PET_BUBBLE_VIEW_DEFAULTS,
  petAppearanceView,
  type PetAppearanceView,
  type PetBubbleView,
} from '../services/pet-appearance'
import { pickPetPhrase } from '../services/pet-message-template'
import {
  PET_PAGE_APPEARANCE_DEFAULTS,
  petHostAppearanceOf,
  type PetPageAppearance,
} from '../services/pet-page-appearance'
import type { PetHold } from './use-pet-lifecycle'

export interface PetWindowOptions {
  connection: PetWindowGateway
  /** The tasks the lifecycle holds. A getter, because the lifecycle replaces the array. */
  tasks: () => readonly PetTaskProjection[]
  /** How often the mood and the rows are recomputed while the pet is drawing. */
  tickMs?: number
  /** Register something the window holds (§7.1's drawing scope), so hiding releases it. */
  hold?: (hold: PetHold) => () => void
  /** The timer host, injected for tests (§10.2). */
  clock?: Pick<SpriteClock, 'setTimeout' | 'clearTimeout'>
}

export interface PetWindow {
  /** What to draw, or why nothing is drawn. `null` until the host has answered. */
  readonly appearance: ShallowRef<PetAppearanceView | null>
  /** The host's own words when the appearance could not be read. */
  readonly appearanceError: ShallowRef<string | null>
  /** The host's clock, in epoch ms, recomputed while the window draws. */
  readonly now: ShallowRef<number>
  /** §6.3's aggregate, as the row the sprite plays. */
  readonly mood: ComputedRef<PetTaskMood>
  /**
   * What the bubble shows and how (§5.2's 气泡与消息), as the last read carried it.
   *
   * Never null: before the host has answered it is the renderer's own defaults, which is the layout
   * this build's bubble was drawn with — so a window whose read is still in flight draws the bubble
   * it always did rather than nothing.
   */
  readonly bubble: ComputedRef<PetBubbleView>
  /**
   * The *app's* own appearance, as the host last answered it (§1's 「保留现有主题、强调色」).
   *
   * Never null, for the reason the bubble model is not: before the host has answered it is the app's
   * own defaults — the appearance a fresh install draws in — so a window whose read is still in
   * flight is the pet this build has always drawn rather than a pet with no palette at all. The page
   * root is where it is written (`usePetPageAppearance`), because the four axes and the body size
   * are page-level: they reach the bubble, the rows, the menu and the notice alike.
   */
  readonly hostAppearance: ShallowRef<PetPageAppearance>
  /**
   * The line the pet says when there is nothing to report, or null (§5.2's 自定义词句).
   *
   * `null` in two cases, and both are deliberate: `message.idle` is off, or the user has written no
   * lines. The bubble draws nothing then, which is what a fresh install did before this existed —
   * `message.quickBubbles` is empty by default on purpose, because those are the *user's* words and
   * putting this build's own English in their mouth is not a default a schema should decide.
   */
  readonly line: ComputedRef<string | null>
  /** Read the appearance, and start listening for another window's change to it. */
  start: () => Promise<void>
  /** A click on a row: back to the session it belongs to (§6.2's 点击返回任务). */
  select: (task: PetTaskProjection) => Promise<void>
  /** Release the settings subscription and the timer. */
  dispose: () => Promise<void>
}

/** Upstream's repaint cadence, and the same one `TaskHistory`'s coalescing window assumes. */
export const PET_TICK_MS = 500

export function usePetWindow(options: PetWindowOptions): PetWindow {
  const clock = options.clock ?? {
    setTimeout: (handler: () => void, ms: number) => globalThis.setTimeout(handler, ms),
    clearTimeout: (handle: ReturnType<typeof globalThis.setTimeout>) => globalThis.clearTimeout(handle),
  }
  const appearance = shallowRef<PetAppearanceView | null>(null)
  const appearanceError = shallowRef<string | null>(null)
  const hostAppearance = shallowRef<PetPageAppearance>(PET_PAGE_APPEARANCE_DEFAULTS)
  const now = shallowRef(Date.now())
  let unsubscribe: (() => void) | null = null
  let unsubscribeHostAppearance: (() => void) | null = null
  let timer: ReturnType<typeof globalThis.setTimeout> | null = null
  let disposed = false
  /**
   * Which read is allowed to write the draft.
   *
   * `readAppearance` is called by `start` and by every settings frame, so two reads can overlap.
   * Without this counter a slower earlier answer could land after a newer one and leave the window
   * drawing a character the user already replaced.
   */
  let readGeneration = 0
  /** The same guard for the app's appearance, whose channel has the same two-source race. */
  let hostReadGeneration = 0

  /**
   * Whether a settings write matters to this window.
   *
   * Two domains, and they are the two the appearance read carries: `character` decides what the
   * sprite draws, and `message` carries the bubble's background alpha (§5.2's 气泡与消息), which is
   * drawn by the bubble in this window. A comparison rather than a re-read of everything, and the
   * *only* reason this listener exists is that a write in another window is otherwise invisible
   * here — which is what would have made a poll necessary.
   *
   * **`general` is deliberately not here**, and the reason is a fact about this surface rather
   * than about the setting: the read carries `general.motion` too (see `pet-appearance.ts`), and
   * this window has no CSS motion for it to change — upstream's kill list turns off `#pet.bob`
   * (`references/desktop-pet/windows/src/styles.css:1280-1287`), a bob this port never carried,
   * and the sprite's own frames are the drawing rather than an animation beside it. The ball
   * window is the surface that moves, and `PetBallWindow.vue` is where the policy is applied.
   * Re-reading here would be a call per motion change that changes nothing on this surface.
   */
  function onSettingsChanged(change: PetSettingsChange): void {
    if (change.domain !== 'character' && change.domain !== 'message') return
    void readAppearance()
  }

  async function readAppearance(): Promise<void> {
    const mine = ++readGeneration
    try {
      const read = await options.connection.appearance()
      if (disposed || mine !== readGeneration) return
      if (!isPetAppearance(read)) {
        // An answer that is not an appearance is not an appearance: a browser build answers every
        // command its stub does not know with `undefined`, and reading that for a `status` threw
        // while the window rendered — the same defect that reached the settings side through the
        // capability report. Stated rather than substituted, and stated *without* pretending to be
        // an answer: "nothing is chosen" would be a claim this window cannot make.
        appearanceError.value = 'the host answered something that is not a character to draw'
        return
      }
      appearance.value = petAppearanceView(read)
      appearanceError.value = null
    } catch (cause) {
      if (disposed || mine !== readGeneration) return
      // The host's own sentence, kept apart from `appearance.value`: the window says which of the
      // two it is holding, and a window that folded them would show "no character is selected" for
      // a backend that could not answer.
      appearanceError.value = cause instanceof Error ? cause.message : String(cause)
    }
  }

  /**
   * The app's appearance, read from the host — the one call this module makes that is not about the
   * character.
   *
   * A refused read is deliberately *not* an error state here, and that is the difference from
   * {@link readAppearance}: the character read decides whether there is a pet at all, while these
   * four axes only decide which palette it is drawn in. A host that cannot answer leaves the page at
   * the app's own defaults, which is exactly what this window drew with before the appearance
   * crossed — a palette, not a missing pet.
   */
  async function readHostAppearance(): Promise<void> {
    const mine = ++hostReadGeneration
    try {
      const read = await options.connection.hostAppearance()
      if (disposed || mine !== hostReadGeneration) return
      hostAppearance.value = petHostAppearanceOf(read)
    } catch {
      // Nothing to state on screen, and nothing swallowed either: the value stays the one the page
      // mounted with, and the window is still a window. The host's own sentence belongs to the
      // appearance read, which is the one that decides whether anything is drawn at all.
    }
  }

  async function start(): Promise<void> {
    if (disposed) return
    // The first read draws the first frame without waiting for the channel to be registered —
    // a `listen` is a round trip, and a blank pet until it answers is a visible cost. It is not
    // enough on its own: a write that lands between this read and the listener going live is
    // delivered to nobody, so the read is repeated once the subscriptions resolve.
    await readAppearance()
    // The app's appearance is read *while* the channels are registered — independent calls, and
    // neither may hold the other up.
    const hostRead = readHostAppearance()
    // Register the palette's channel before the settings one: the re-read below must not be able
    // to delay it, and the two channels are independent.
    const hostSubscription = options.connection
      .subscribeHostAppearance((next) => {
        // Invalidate a read still in flight — the event is newer than whatever that read asked.
        hostReadGeneration += 1
        if (!disposed) hostAppearance.value = petHostAppearanceOf(next)
      })
      .then((off) => {
        if (disposed) off()
        else unsubscribeHostAppearance = off
      })
      .catch(() => {
        // A host that cannot deliver the channel still has a working `hostAppearance` read, and
        // the window keeps the appearance it just read. Turning that into a state would say the
        // pet is broken because it cannot hear about a colour change.
      })
    try {
      const off = await options.connection.subscribeSettings(onSettingsChanged)
      if (disposed) off()
      else unsubscribe = off
    } catch (cause) {
      // A host that cannot deliver the channel still has a working `appearance` read: the window
      // keeps drawing what it has and does not turn a listener failure into a state, because the
      // next write is not this window's to know about.
      appearanceError.value ??= cause instanceof Error ? cause.message : String(cause)
    }
    await hostRead
    await hostSubscription
    // Close the mount gaps. Both listeners are live now, so anything that was written while the
    // first reads were in flight is either in the store these reads see or has already arrived on
    // a channel. `readGeneration` makes the newer answer win over an older one still in flight,
    // and the listeners handle everything written from here on. The palette read is not awaited:
    // it is a colour, not what decides whether a pet is drawn.
    if (!disposed) {
      void readHostAppearance()
      await readAppearance()
    }
    arm()
  }

  function tick(): void {
    if (disposed) return
    now.value = Date.now()
    arm()
  }

  function arm(): void {
    if (disposed || timer !== null) return
    timer = clock.setTimeout(tick, options.tickMs ?? PET_TICK_MS)
  }

  function release(): void {
    if (timer !== null) {
      clock.clearTimeout(timer)
      timer = null
    }
  }

  async function dispose(): Promise<void> {
    if (disposed) return
    disposed = true
    release()
    unsubscribe?.()
    unsubscribe = null
    unsubscribeHostAppearance?.()
    unsubscribeHostAppearance = null
  }

  const view = computed(() =>
    buildPetTaskView({ tasks: options.tasks(), now: now.value }),
  )

  /**
   * The layout and the phrases, from the read. Not a copy of the domain: `PetBubble` resolves the
   * layout through its own rule, so nothing here reads a field.
   */
  const bubble = computed<PetBubbleView>(() => appearance.value?.bubble ?? PET_BUBBLE_VIEW_DEFAULTS)

  /**
   * Which of the user's lines the pet says, picked by the mood — and picked *deterministically*.
   *
   * Upstream calls `pickMoodLine` on every mood transition and picks with `Math.random()`
   * (`windows/src/main.ts:251-257`, the pick at `:256`). The same shape is kept here — a new mood may be a new
   * line — but the pick is the project's own djb2 (`pickPetPhrase`), for a reason this window has
   * and upstream's had too: the line is recomputed on every tick (`PET_TICK_MS`, 500ms), and a
   * random pick on the render path would change the text twice a second, which is not a phrase the
   * user can read. Seeded by the mood it is stable for as long as the mood is, which is the
   * observable half of upstream's rule.
   */
  const line = computed<string | null>(() => {
    const view_ = bubble.value
    if (!view_.idle || view_.lines.length === 0) return null
    return pickPetPhrase(view_.lines, view.value.mood)
  })

  // §7.1's drawing scope: hiding the pet stops the drawing, and this timer is drawing. Registered
  // with the lifecycle rather than beside it, so there is one place that knows what a hold is.
  options.hold?.({ scope: 'drawing', release })

  // A window that unmounts without disposing is the leak D3's composable exists to prevent; this
  // one registers its own teardown for the same reason, and `dispose` is idempotent.
  onScopeDispose(() => void dispose())

  return {
    appearance,
    appearanceError,
    hostAppearance,
    now,
    mood: computed(() => view.value.mood),
    bubble,
    line,
    start,
    select: async (task) => {
      // The key and nothing else: which window or session that becomes is the main window's
      // decision, and §6.3's limited-target rule is what keeps a click from naming one itself.
      await options.connection.openTask(task.key)
    },
    dispose,
  }
}
