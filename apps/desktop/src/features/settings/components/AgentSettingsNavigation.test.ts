/**
 * The agents rail's own unit: the groups, the order, and the pages it may not draw.
 *
 * The section's suite mounts the dialog and reads the dialog's rail; this file is about this rail
 * alone, which the dialog does not draw (`showNavigation` is false there) but which a direct mount
 * and the probes do. What is asserted is structure rather than copy: the labels are the pages' own
 * `t()` keys resolved once at import, and a test that pinned their English words would be a second
 * copy of the catalogue.
 */
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createApp, h, nextTick, ref, type App as VueApp, type Ref } from 'vue'
import AgentSettingsNavigation from './AgentSettingsNavigation.vue'
import { setLocale } from '../../../i18n'
import type { AgentPageId } from '../types'

let mounted: VueApp[] = []

beforeEach(() => {
  setLocale('en')
  document.body.innerHTML = ''
  mounted = []
})

afterEach(() => {
  mounted.forEach((app) => app.unmount())
  mounted = []
  document.body.innerHTML = ''
})

interface MountedRail {
  host: HTMLElement
  active: Ref<AgentPageId>
  emitted: AgentPageId[]
}

/** Mount the rail behind a real `v-model:active`, so a click is seen as the parent would see it. */
function mountRail(pages: readonly AgentPageId[], initial: AgentPageId = 'runtime'): MountedRail {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const active = ref<AgentPageId>(initial)
  const emitted: AgentPageId[] = []
  const app = createApp({
    render: () =>
      h(AgentSettingsNavigation, {
        pages,
        active: active.value,
        'onUpdate:active': (page: AgentPageId) => {
          active.value = page
          emitted.push(page)
        },
      }),
  })
  app.mount(host)
  mounted.push(app)
  return { host, active, emitted }
}

const ALL_PAGES: readonly AgentPageId[] = [
  'runtime',
  'provider',
  'configuration',
  'skills',
  'permission',
  'registry',
  'catalogue',
]

function rows(host: HTMLElement): HTMLElement[] {
  return [...host.querySelectorAll<HTMLElement>('[role="tab"]')]
}

function groups(host: HTMLElement): string[] {
  return [...host.querySelectorAll<HTMLElement>('[data-group]')].map(
    (group) => group.dataset.group ?? '',
  )
}

describe('the agents rail', () => {
  it('groups the pages by what the user is doing, in reading order', () => {
    const { host } = mountRail(ALL_PAGES)

    expect(groups(host)).toEqual(['status', 'engines', 'configuration', 'permission'])
    // The priority the section is built around: status first, then the engines (installed before
    // installable), then the current engine's configuration, then what it may do.
    expect(rows(host).map((row) => row.dataset.page)).toEqual([
      'runtime',
      'registry',
      'catalogue',
      'provider',
      'configuration',
      'skills',
      'permission',
    ])
    const nav = host.querySelector('nav')
    expect(nav?.getAttribute('role')).toBe('tablist')
    expect(nav?.getAttribute('aria-label')).toBeTruthy()
    for (const row of rows(host)) expect(row.getAttribute('role')).toBe('tab')
  })

  it('does not draw a page this build cannot mount, and drops a group that empties', () => {
    const { host } = mountRail(['runtime', 'registry'], 'runtime')

    expect(rows(host).map((row) => row.dataset.page)).toEqual(['runtime', 'registry'])
    expect(groups(host)).toEqual(['status', 'engines'])
    expect(host.querySelector('[data-page="permission"]')).toBeNull()
    expect(host.querySelector('[data-group="configuration"]')).toBeNull()
    expect(host.querySelector('[data-group="permission"]')).toBeNull()
  })

  it('keeps the tablist contract while switching on a click', async () => {
    const { host, active, emitted } = mountRail(ALL_PAGES, 'runtime')
    const registry = host.querySelector<HTMLButtonElement>('[data-page="registry"]')
    expect(registry).not.toBeNull()

    registry?.click()
    await nextTick()

    expect(emitted).toEqual(['registry'])
    expect(active.value).toBe('registry')
    expect(registry?.getAttribute('aria-selected')).toBe('true')
    expect(
      host.querySelector('[data-page="runtime"]')?.getAttribute('aria-selected'),
    ).toBe('false')
  })
})
