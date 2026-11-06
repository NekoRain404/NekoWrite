/**
 * Where the reader lands when the settings dialog swaps what it is showing.
 *
 * ## The defect this file exists for
 *
 * `.dialog-content` (`SettingsPanel.vue`) is the dialog's one scroll container, and it is reused
 * across every swap: the rail replaces the section inside it, and the agents section's own rail
 * replaces one page with another inside it. Nothing put it back at the top, so a switch kept the
 * previous content's offset — and because the new content is usually shorter than the old offset,
 * the browser clamps it to the *bottom* of the new section. Measured in Chromium at the 1280x800
 * window these numbers are always taken at, with the AI page scrolled to `1194/1230` and the
 * `editor` row pressed: the reader arrived at `186/186` — the last row of a page they had not seen
 * the top of. It is the same complaint the maintainer made about this dialog an hour before
 * (「比较乱」) and it is the one that survives every attempt to tidy the dialog's contents: no
 * amount of layout fixes a reader who is put down in the middle of the answer.
 *
 * ## The evidence each case carries
 *
 * Not "the section changed" — that was already true. Each case takes to the bottom a page that is
 * really taller than the viewport, presses the row that opens another one, and then measures **two
 * things that must agree**: the container's own `scrollTop` (read off the element), and where the
 * page that was opened actually landed (its first element's `getBoundingClientRect()` against the
 * container's box, compared with the same number taken from a container that had never scrolled).
 * A container that stayed put fails the first; a container reset to 0 in front of content that
 * rendered somewhere else fails the second. Both are reported whether they pass or not, so a run
 * says what the numbers were rather than only the verdict.
 *
 * Both swaps are covered because they are two rails with one container:
 *
 *   `AppShell.vue` status bar's settings button (`.status-btn`, the last one)
 *     → `AppDialogs.vue` mounts `SettingsPanel`
 *     → `SettingsNavigation.vue:50` a `.dialog-nav .nav-row`      (the dialog's rail)
 *     → `AgentSettingsNavigation.vue:69` an `.agent-settings__rail [role="tab"]`  (the agents tree's rail)
 */
import { expect, test, type Page } from '@playwright/test'
import { openNote } from './support/editorHarness'
import { settled } from './support/settled'

/** Every page id the agents rail must offer, in `AGENT_SETTINGS_SECTIONS`'s order. */
const AGENT_PAGES = ['runtime', 'registry', 'catalogue', 'provider', 'configuration', 'skills', 'permission']

/** The dialog rail's rows, in `SettingsNavigation.vue`'s order — the ids the spec clicks by index. */
const SECTIONS = ['usage', 'general', 'appearance', 'editor', 'shortcuts', 'export', 'ai', 'plugins', 'agents', 'desktop-pet', 'about']

/** The pet's own rail, in `DesktopPetSettings.vue`'s order — `PET_SETTINGS_PAGES`'s. */
const PET_PAGES = ['general', 'character', 'bubble', 'notification', 'care', 'project', 'advanced']

/**
 * The registry's answer, as `agent_registry_read` serializes it — the same shape
 * `settings-density.spec.ts` seeds, and the minimum that makes the five profile pages mount, so
 * the rails compared here are the seven a user with a configured engine sees.
 */
const REGISTRY = {
  defaultAgentId: 'opencode',
  entries: [
    {
      agentId: 'opencode',
      displayName: 'opencode',
      source: 'external',
      program: '/usr/bin/opencode',
      args: ['--acp'],
      env: 'profile-isolated',
      envExtra: [],
      enabled: true,
      adapterId: 'acp',
      reportedVersion: '1.2.3',
      programState: 'launchable',
    },
  ],
  adapterIds: ['acp'],
  runningAgentIds: [],
  profileOwners: { default: 'opencode' },
}

/** One reading of the container, of the row the rail says is selected, and of where the drawn
 *  page's own top edge ended up. */
interface Landing {
  /** The container's offset, and the largest offset it can hold for this content. */
  scrollTop: number
  scrollMax: number
  viewport: number
  /** The height of everything inside the container, which is how a page is known to be taller
   *  than the box before the switch is asked to mean anything. */
  contentHeight: number
  /** Which rail row claims to be open, read from ARIA rather than from this file's list. */
  selected: string | null
  /** The drawn page's first line, in the container's coordinates: 0 means its top is the
   *  container's top. `null` when the page has nothing drawn. */
  firstLineOffset: number | null
}

/** Read the container, the rail's own selection and the drawn page's first line, in one pass. */
async function landing(page: Page, selector: string, rail: string): Promise<Landing> {
  return page.evaluate(
    ([shownSelector, railSelector]: [string, string]) => {
      const content = document.querySelector('.dialog-content') as HTMLElement
      const shown = [...document.querySelectorAll<HTMLElement>(shownSelector)].find(
        (el) => getComputedStyle(el).display !== 'none',
      )
      const first = shown?.querySelector<HTMLElement>('*') ?? shown ?? null
      const box = content.getBoundingClientRect()
      const selected = document.querySelector(`${railSelector}[aria-selected="true"]`)
      return {
        scrollTop: Math.round(content.scrollTop),
        scrollMax: Math.round(content.scrollHeight - content.clientHeight),
        viewport: Math.round(content.clientHeight),
        contentHeight: Math.round(content.scrollHeight),
        selected:
          selected === null
            ? null
            : ((selected as HTMLElement).dataset.page ?? (selected.textContent ?? '').trim()),
        firstLineOffset:
          first === null ? null : Math.round(first.getBoundingClientRect().top - box.top),
      }
    },
    [selector, rail] as [string, string],
  )
}

/**
 * The roots every landing in this file is read through: the settings content, whose own page swap
 * is the arrival that decides where a landing is.
 *
 * The reader itself is `support/settled.ts`'s — the same one the select's width, the panel's picker
 * and the pet's bubble page read through, because it is one question: *has the arrival finished?*
 *
 * It was written here, and the numbers it was written from are these. A landing is where the reader
 * *ends up*, and a reading taken while the swap's own transition is still running is a reading of
 * the motion. Measured in Chromium at the 1280x800 window this file uses, pressing the pet rail's
 * `care` row from `bubble` with the container at 16px, the page root's offset from the container is:
 *
 *   252ms after the press:  108.49520874023438   → `Math.round` 108
 *   294ms and after:        108.5                → `Math.round` 109
 *
 * with the swap's transition still `running` at 336ms — and every press in this file is read on a
 * fixed wait (350ms, 650ms, 250ms). So the pair of readings one case compares can come back
 * `(108, 109)` for a page that never moved: the whole difference is 0.0048px of an unfinished 6px
 * entry translate, and `Math.round`'s half-up rule turns that into a pixel of verdict. This is the
 * failure the pet case was red with, and it reproduces on this tree: a run during that repair came
 * back `character: 0/108 (at rest 109)` with the product untouched.
 *
 * **Why the condition is the motion, and not two equal readings.** Comparing consecutive samples
 * was the first attempt and it is not proof: 25ms apart, two of them can be the same main thread
 * frame, or both inside the flat tail before the last frame of a spring lands — and a run took the
 * `108` above through exactly that gap. What has to be true is that the swap has *finished*, so
 * the question is asked of the animations themselves. The fixed wait before each call stays: it is
 * what makes the swap having happened certain, so a reading is never of the page being left.
 *
 * **Why an endless animation cannot hold a reading back.** Only a running animation that has an
 * end counts, so a spinner or a blinking caret somewhere under the content is not a landing this
 * waits for — and a perpetual one can never stall it. A CSS transition and a finite keyframe
 * animation both end, so the wait is bounded by the swap's own duration.
 *
 * The pet rail's own geometry is read through this too, and needs it for the same reason: its
 * `reach` measures 15.735076904296875 while the section is still entering and exactly 16 once
 * still, so a run that read it early took an offset one pixel smaller than the rail's geometry.
 *
 * It asks one thing more now than it did here — that no box about to be read is *carried* by a
 * transform — which the three files that share it need for the frame before an arrival exists;
 * `support/settled.ts` carries that measurement and the reason it exists.
 */
const SETTLES = ['.dialog-content'] as const

/**
 * The same reading, taken only once the swap has stopped moving the page.
 *
 * **Why every case that compares a landing reads through this, and not only the pet's.** The pet
 * rail is where the race shows: its page root settles on exactly 108.5 — half a pixel, because the
 * note above the body is 11px text on a 1.5 line height, 16.5px — so `Math.round`'s answer is
 * decided by whether the transition's last frame has landed. The other two settle clear of a
 * boundary, at 16 for the dialog's `editor` and 266.96875 for the agents' `runtime`, and they
 * passed by luck rather than by being settled: the agents rail read 266.8288269042969 when
 * `openAgents`'s wait was still inside its entry, against 266.96875 once still. One reader for one
 * question is what keeps the file's numbers comparable.
 *
 * The row-by-row case for the dialog's rail is the one that does not use it, because it reads only
 * the container's own offset: the reset sets that in the same tick as the swap, so there is no
 * landing in it to wait for.
 */
async function landed(page: Page, selector: string, rail: string): Promise<Landing> {
  await settled(page, SETTLES)
  return landing(page, selector, rail)
}

/** Put the container at the bottom and answer what it landed on, so a case can prove the page it
 *  started from really was taller than the box. */
async function scrollToBottom(page: Page): Promise<{ top: number; max: number }> {
  return page.evaluate(() => {
    const content = document.querySelector('.dialog-content') as HTMLElement
    content.scrollTop = content.scrollHeight
    return { top: Math.round(content.scrollTop), max: Math.round(content.scrollHeight - content.clientHeight) }
  })
}

/** Open the dialog on the agents section, with the registry seeded so all seven pages mount. */
async function openAgents(page: Page): Promise<void> {
  await openNote(page)
  await page.locator('.status-btn').last().click()
  await page.locator('.settings-overlay').waitFor({ state: 'visible', timeout: 5000 })
  await page.evaluate((readout: unknown) => {
    const internals = (
      window as unknown as {
        __TAURI_INTERNALS__: { invoke: (cmd: string, args?: unknown) => Promise<unknown> }
      }
    ).__TAURI_INTERNALS__
    const original = internals.invoke
    internals.invoke = async (cmd: string, args?: unknown) =>
      cmd === 'agent_registry_read' ? readout : original(cmd, args)
  }, REGISTRY)
  await page.locator('.dialog-nav .nav-row').nth(SECTIONS.indexOf('agents')).click()
  await page.locator('.agent-settings__rail').waitFor({ state: 'visible', timeout: 5000 })
  await page.waitForFunction(
    () => document.querySelectorAll('.agent-settings__rail [role="tab"]').length === 7,
    undefined,
    { timeout: 5000 },
  )
  await page.waitForTimeout(300)
}

test.describe('the settings dialog, when its content is swapped', () => {
  test('puts the reader at the top of the new section, not at the bottom of it', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 800 })
    await openNote(page)
    await page.locator('.status-btn').last().click()
    await page.locator('.settings-overlay').waitFor({ state: 'visible', timeout: 5000 })

    // Where the `editor` section stands when the container is at rest, taken the one way that
    // cannot be the thing under test: opening it from `general`, whose content is shorter than the
    // box, so the offset can only be 0. This is the independently measured half — the container's
    // own `scrollTop` is the other.
    await page.locator('.dialog-nav .nav-row').nth(SECTIONS.indexOf('editor')).click()
    await page.waitForTimeout(650)
    const rest = await landed(page, '.settings-section', '.dialog-nav .nav-row')
    expect(rest.scrollTop).toBe(0)

    // A page that really is taller than the box, scrolled as far as it goes. Without this the case
    // would pass on a container that could not have been anywhere else.
    await page.locator('.dialog-nav .nav-row').nth(SECTIONS.indexOf('ai')).click()
    await page.waitForTimeout(300)
    const from = await scrollToBottom(page)
    expect(from.max).toBeGreaterThan(0)
    expect(from.top).toBe(from.max)

    await page.locator('.dialog-nav .nav-row').nth(SECTIONS.indexOf('editor')).click()
    await page.waitForTimeout(650)

    const to = await landed(page, '.settings-section', '.dialog-nav .nav-row')
    // Reported, so a run says which page was left and where the reader was put down.
    console.log(
      `editor after the swap: ${to.scrollTop}/${to.scrollMax} of ${to.contentHeight}px, first line at ${to.firstLineOffset} (at rest ${rest.firstLineOffset})`,
    )
    expect(to.scrollTop).toBe(0)
    expect(to.firstLineOffset).toBe(rest.firstLineOffset)
  })

  test('does the same for every row of the dialog rail', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 })
    await openNote(page)
    await page.locator('.status-btn').last().click()
    await page.locator('.settings-overlay').waitFor({ state: 'visible', timeout: 5000 })

    const seen: string[] = []
    for (const id of SECTIONS) {
      const index = SECTIONS.indexOf(id)
      // Read every section from a page that had somewhere to scroll to, so no case can pass for
      // the trivial reason.
      await page.locator('.dialog-nav .nav-row').nth((index + 4) % SECTIONS.length).click()
      await page.waitForTimeout(250)
      await scrollToBottom(page)
      await page.locator('.dialog-nav .nav-row').nth(index).click()
      await page.waitForTimeout(350)
      const to = await landing(page, '.settings-section', '.dialog-nav .nav-row')
      seen.push(`${id}:${to.scrollTop}`)
      expect(to.scrollTop).toBe(0)
    }
    console.log(`the dialog rail: ${seen.join(' ')}`)
  })

  test('does the same for every row of the agents tree’s rail', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 })
    await openAgents(page)

    // Where a page stands when the container is at rest: the section has just opened on `runtime`
    // and nothing has been scrolled, so this number cannot be the thing under test.
    const rest = await landed(page, '[data-test="agents-pages"] > [data-page]', '.agent-settings__rail [role="tab"]')
    expect(rest.scrollTop).toBe(0)

    const seen: string[] = []
    for (const id of AGENT_PAGES) {
      // Every row is opened from *another* page, and from the bottom of it. Pressing the row that
      // is already selected is not a swap — the section opens on `runtime`, so the first pass of a
      // loop that pressed each row where it stood would measure a no-op against itself and report
      // whatever offset the case had just set. The one after it is always a different page.
      const from_ = AGENT_PAGES[(AGENT_PAGES.indexOf(id) + 1) % AGENT_PAGES.length]
      await page.locator(`.agent-settings__rail [role="tab"][data-page="${from_}"]`).click()
      await page.waitForTimeout(200)
      const from = await scrollToBottom(page)
      expect(from.max, `the page before ${id} had nothing to scroll`).toBeGreaterThan(0)
      await page.locator(`.agent-settings__rail [role="tab"][data-page="${id}"]`).click()
      await page.waitForTimeout(250)
      const to = await landed(page, '[data-test="agents-pages"] > [data-page]', '.agent-settings__rail [role="tab"]')
      seen.push(`${id}:${to.scrollTop}/${to.firstLineOffset}`)
      // Two measurements that must agree, the same pair the first case takes: the container's own
      // offset, and where the page that was opened actually landed. Before the fix the first of
      // these read **108** — 108px down a page the reader had just opened — and the second read 108
      // less than the at-rest number below.
      expect(to.selected).toBe(id)
      expect(to.scrollTop).toBe(0)
      expect(to.firstLineOffset).toBe(rest.firstLineOffset)
    }
    console.log(`the agents rail (scrollTop/firstLine): ${seen.join(' ')} at rest ${rest.firstLineOffset}`)
  })

  /**
   * The pet's pages, opened from the dialog rail's sub-tree.
   *
   * The pet rail moved out of `.dialog-content` when the section became a section of the dialog:
   * its seven pages are rows of the dialog's own rail now, and `SettingsPanel` mounts the section
   * with `show-navigation="false"`. A reader can therefore press a pet row at any offset, which is
   * why the old "reach" measurement (the rail could only be pressed while it was inside the
   * scrolled box) is gone. The rule this case measures is unchanged: the page that was opened
   * starts at its own top, not at the offset the page the reader left had.
   */
  test('does the same for every row of the pet’s rail', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 })
    await openNote(page)
    await page.locator('.status-btn').last().click()
    await page.locator('.settings-overlay').waitFor({ state: 'visible', timeout: 5000 })
    await page.locator('.dialog-nav .nav-row').nth(SECTIONS.indexOf('desktop-pet')).click()
    await page.locator('.pet-settings__rail').waitFor({ state: 'visible', timeout: 5000 })
    await page.waitForFunction(
      (count) => document.querySelectorAll('.pet-settings__tab').length === count,
      PET_PAGES.length,
      { timeout: 5000 },
    )
    await page.waitForTimeout(300)

    const openPetTab = async (id: string): Promise<void> => {
      await page.locator(`.pet-settings__tab[data-page="${id}"]`).click()
      await page.waitForTimeout(350)
      await settled(page, SETTLES)
    }

    const seen: string[] = []
    for (const id of PET_PAGES) {
      // Every row is opened from a *different*, taller page, so the offset the case sets is not
      // clamped away before the row is pressed.
      const source = id === 'bubble' ? 'character' : 'bubble'

      // This page's own at-rest number: opened from the other page with the container at its top.
      await openPetTab(source)
      await page.evaluate(() => {
        ;(document.querySelector('.dialog-content') as HTMLElement).scrollTop = 0
      })
      await openPetTab(id)
      const baseline = await landed(page, '.pet-settings__content', '.pet-settings__tab')
      expect(baseline.scrollTop).toBe(0)

      // Open it again from the bottom of a page that really had somewhere to scroll.
      await openPetTab(source)
      const from = await scrollToBottom(page)
      expect(from.max, `the page before ${id} had nothing to scroll`).toBeGreaterThan(0)
      await page.locator(`.pet-settings__tab[data-page="${id}"]`).click()
      await page.waitForTimeout(350)
      const to = await landed(page, '.pet-settings__content', '.pet-settings__tab')
      seen.push(`${id}: ${to.scrollTop}/${to.firstLineOffset} (at rest ${baseline.firstLineOffset})`)
      expect(to.selected).toBe(id)
      expect(to.scrollTop).toBe(0)
      expect(to.firstLineOffset).toBe(baseline.firstLineOffset)
    }
    console.log(`the pet rail: ${seen.join('; ')}`)
  })
})
