/**
 * The agents section's own frame: the engine summary at the top, the empty-registry card, the
 * navigation's visibility, and the panel switch that lives at the bottom.
 *
 * The page components are asserted in `features/agent-settings` and in the dialog's
 * `SettingsPanel.agents.*` suites; this file mounts the section directly so it can give the
 * registry client its own answer and read the frame before any page's read settles. What is
 * asserted is the frame's two jobs — say which engine the pages are about, and offer the one
 * control that changes that state — plus the switch the section has always carried.
 */
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createApp, h, nextTick, ref, type App as VueApp, type Ref } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import AgentSettingsSection from './AgentSettingsSection.vue'
import { useSettingsStore } from '../../../stores/settings'
import { setLocale } from '../../../i18n'
import type { AgentSettingsClients } from '../../../app/agent-settings-composition'
import type {
  AgentRegistryClient,
  AgentRegistryEntry,
  AgentRegistryReadout,
} from '../../agent-settings/services/agent-registry-policy'
import type { AgentPermissionClient } from '../../agent-settings/services/agent-permission-ipc'
import type { AgentConfigClient } from '../../agent-settings/services/agent-config-ipc'
import type { AgentPageId } from '../types'

let mounted: VueApp[] = []

beforeEach(() => {
  setLocale('en')
  setActivePinia(createPinia())
  document.body.innerHTML = ''
  mounted = []
})

afterEach(() => {
  mounted.forEach((app) => app.unmount())
  mounted = []
  document.body.innerHTML = ''
})

const unused = async (): Promise<never> => {
  throw new Error('this client is not exercised by this test')
}

function entry(): AgentRegistryEntry {
  return {
    agentId: 'opencode',
    displayName: 'OpenCode',
    source: 'external',
    program: '/usr/bin/opencode',
    args: ['acp'],
    env: 'user-environment',
    envExtra: [],
    enabled: true,
    adapterId: 'opencode',
    reportedVersion: null,
    programState: 'launchable',
  }
}

function readout(entries: readonly AgentRegistryEntry[]): AgentRegistryReadout {
  return {
    defaultAgentId: entries.length === 0 ? '' : 'opencode',
    entries,
    adapterIds: ['generic-acp', 'opencode'],
    runningAgentIds: [],
    profileOwners: entries.length === 0 ? {} : { default: 'opencode' },
  }
}

/**
 * The clients the section needs to mount every page it can.
 *
 * The pages behind the frame read on mount, and a request this test does not care about rejects:
 * each page already draws an unreadable state for that, so the frame is what is being observed, not
 * the pages' content. Two of them are given real answers because the section's own landing runs
 * through them: the registry names the pair, and the runtime answers the page it lands on.
 */
function clients(answer: AgentRegistryReadout): AgentSettingsClients {
  const registry: AgentRegistryClient = {
    read: async () => answer,
    add: unused,
    update: unused,
    setEnabled: unused,
    delete: unused,
  }
  const permission: AgentPermissionClient = {
    read: async () => ({
      state: 'written',
      rules: [],
      optionKinds: [],
      limits: ['not-a-sandbox', 'no-isolation', 'stale-requests', 'no-silent-approval'],
    }),
    grants: async () => ({ kind: 'not-running' }),
    revoke: async () => ({ kind: 'not-running' }),
  }
  const config: AgentConfigClient = {
    read: async () => ({ state: 'no-document' }),
    edit: async () => ({ status: 'written', revision: '2' }),
  }
  return {
    registry,
    provider: { read: unused, write: unused },
    permission: () => permission,
    config: () => config,
    catalogue: { readCatalogue: unused },
    skills: () => ({ read: unused, preview: unused, import: unused, setEnabled: unused }),
    credentials: () => ({ write: unused, names: unused }),
    providerAuthoring: () => ({
      fetchModels: unused,
      setCredential: unused,
      removeCredential: unused,
      storedCredentials: unused,
    }),
    runtime: {
      read: async () => ({
        agentId: 'opencode',
        displayName: 'OpenCode',
        source: 'external',
        program: '/usr/bin/opencode',
        reportedVersion: null,
        adapterId: 'opencode',
        process: 'stopped',
        updatePolicy: 'reported-only',
        handshake: { status: 'not-read', reason: 'no-engine' },
        capabilities: [],
      }),
    },
  }
}

async function until(predicate: () => boolean, label: string): Promise<void> {
  for (let i = 0; i < 80 && !predicate(); i += 1) {
    await Promise.resolve()
    await nextTick()
    await new Promise((resolve) => setTimeout(resolve, 0))
  }
  if (!predicate()) throw new Error(`the section never reached: ${label}`)
}

interface MountedSection {
  host: HTMLElement
  page: Ref<AgentPageId>
}

function mountSection(answer: AgentRegistryReadout, showNavigation: boolean): MountedSection {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const page = ref<AgentPageId>('runtime')
  const app = createApp({
    render: () =>
      h(AgentSettingsSection, {
        clients: clients(answer),
        showNavigation,
        page: page.value,
        'onUpdate:page': (next: AgentPageId) => { page.value = next },
      }),
  })
  app.mount(host)
  mounted.push(app)
  return { host, page }
}

function pageBox(host: HTMLElement, id: AgentPageId): HTMLElement | null {
  return host.querySelector<HTMLElement>(
    `[data-test="agents-pages"] > [data-page="${id}"]`,
  )
}

function pageVisible(host: HTMLElement, id: AgentPageId): boolean {
  const box = pageBox(host, id)
  return box !== null && box.style.display !== 'none'
}

function navTab(host: HTMLElement, id: AgentPageId): HTMLElement | null {
  return host.querySelector<HTMLElement>(`.agents-rail [data-page="${id}"]`)
}

describe('the agents section’s frame', () => {
  it('shows an empty-registry card, and its button opens the registry', async () => {
    const { host } = mountSection(readout([]), true)
    await until(() => host.querySelector('[data-test="agents-empty"]') !== null, 'the empty card')

    const card = host.querySelector('[data-test="agents-empty"]')
    expect(card?.textContent).toContain('No ACP engine is registered yet')
    // Nothing is registered, so the pair-driven pages are not mountable and have no row at all.
    expect(
      [...host.querySelectorAll<HTMLElement>('.agents-rail [role="tab"]')].map(
        (row) => row.dataset.page,
      ),
    ).toEqual(['runtime', 'registry', 'catalogue'])
    expect(navTab(host, 'provider')).toBeNull()

    // The landing page with no engine is the registry; move away from it first so the button's
    // own effect is what the assertion below sees.
    navTab(host, 'runtime')?.click()
    await nextTick()
    expect(pageVisible(host, 'runtime')).toBe(true)
    expect(pageVisible(host, 'registry')).toBe(false)

    const action = host.querySelector<HTMLButtonElement>('[data-test="agents-empty-manage"]')
    expect(action).not.toBeNull()
    action?.click()
    await nextTick()

    expect(pageVisible(host, 'registry')).toBe(true)
    expect(pageVisible(host, 'runtime')).toBe(false)
    expect(navTab(host, 'registry')?.getAttribute('aria-selected')).toBe('true')
  })

  it('summarises the default engine by name, source and status, with a way to manage it', async () => {
    const { host } = mountSection(readout([entry()]), true)
    await until(() => host.querySelector('[data-test="agents-engine-name"]') !== null, 'the summary')

    expect(host.querySelector('[data-test="agents-engine-name"]')?.textContent).toContain('OpenCode')
    expect(host.querySelector('[data-test="agents-engine-source"]')?.textContent).toContain(
      'Your own installation',
    )
    expect(host.querySelector('[data-test="agents-engine-status"]')?.textContent).toContain(
      'Not running',
    )
    expect(pageVisible(host, 'runtime')).toBe(true)

    host.querySelector<HTMLButtonElement>('[data-test="agents-manage"]')?.click()
    await nextTick()

    expect(pageVisible(host, 'registry')).toBe(true)
    expect(navTab(host, 'registry')?.getAttribute('aria-selected')).toBe('true')
  })

  it('switches pages from the empty card when the caller owns navigation', async () => {
    const { host, page } = mountSection(readout([]), false)
    await until(() => host.querySelector('[data-test="agents-empty"]') !== null, 'the empty card')

    expect(host.querySelector('.agents-rail')).toBeNull()
    // The real settings dialog owns the page model and draws the list in its own rail; the card
    // still has to reach the registry, because that is the only place the scan and the add form
    // live. Stand in for the dialog by moving the model directly.
    page.value = 'runtime'
    await nextTick()
    expect(pageVisible(host, 'runtime')).toBe(true)

    host.querySelector<HTMLButtonElement>('[data-test="agents-empty-manage"]')?.click()
    await nextTick()

    expect(page.value).toBe('registry')
    expect(pageVisible(host, 'registry')).toBe(true)
  })

  it('does not draw the rail when the caller owns navigation', async () => {
    const { host } = mountSection(readout([entry()]), false)
    await until(() => host.querySelector('[data-test="agents-engine-name"]') !== null, 'the summary')

    expect(host.querySelector('.agents-rail')).toBeNull()
    expect(pageVisible(host, 'runtime')).toBe(true)
  })

  it('keeps the panel switch, in its own group, and writes it through', async () => {
    const { host } = mountSection(readout([entry()]), false)
    await until(() => host.querySelector('[data-test="agents-engine-name"]') !== null, 'the summary')

    const input = host.querySelector<HTMLInputElement>('[data-agent-panel-switch]')
    expect(input).not.toBeNull()
    expect(input?.closest('[data-test="agents-panel"]')).not.toBeNull()

    const store = useSettingsStore()
    const before = store.agentPanel
    if (!input) throw new Error('the panel switch is missing')
    input.checked = !before
    input.dispatchEvent(new Event('change'))
    await nextTick()

    expect(store.agentPanel).toBe(!before)
  })
})
