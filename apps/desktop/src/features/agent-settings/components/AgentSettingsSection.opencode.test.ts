/**
 * The regression that removing the bundled engine could have introduced.
 *
 * The permission page's configuration editor used to open only for an engine whose `source` was
 * not `external` — a proxy for the OpenCode build this app shipped. Every engine is external now,
 * so that proxy would have disabled the editor for the one adapter it exists for. The gate is the
 * adapter id: a user's own OpenCode installation must still get the editor, and an engine on
 * another adapter must not.
 */
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App as VueApp } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import AgentSettingsSection from '../../settings/components/AgentSettingsSection.vue'
import type { AgentSettingsClients } from '../../../app/agent-settings-composition'
import type { AgentRegistryClient, AgentRegistryEntry } from '../services/agent-registry-policy'
import type { AgentPermissionClient } from '../services/agent-permission-ipc'
import type { AgentConfigClient } from '../services/agent-config-ipc'
import { setLocale } from '../../../i18n'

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

function registryEntry(adapterId: string): AgentRegistryEntry {
  return {
    agentId: 'opencode',
    displayName: 'OpenCode',
    source: 'external',
    program: '/usr/bin/opencode',
    args: ['acp'],
    env: 'user-environment',
    envExtra: [],
    enabled: true,
    adapterId,
    reportedVersion: null,
    programState: 'launchable',
  }
}

const unused = async (): Promise<never> => {
  throw new Error('this client is not exercised by this test')
}

function clients(adapterId: string, entries: AgentRegistryEntry[] = [registryEntry(adapterId)]): AgentSettingsClients {
  const profileOwners: Readonly<Record<string, string>> = entries.length === 0 ? {} : { default: 'opencode' }
  const registry: AgentRegistryClient = {
    read: async () => ({
      defaultAgentId: entries.length === 0 ? '' : 'opencode',
      entries,
      adapterIds: ['generic-acp', 'opencode'],
      runningAgentIds: [],
      profileOwners,
    }),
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
        adapterId,
        process: 'stopped',
        updatePolicy: 'reported-only',
        handshake: { status: 'not-read', reason: 'no-engine' },
        capabilities: [],
      }),
    },
  }
}

async function untilDom(predicate: () => boolean): Promise<void> {
  for (let i = 0; i < 80 && !predicate(); i += 1) {
    await Promise.resolve()
    await nextTick()
    await new Promise((resolve) => setTimeout(resolve, 0))
  }
  if (!predicate()) throw new Error('the section never reached the permission page')
}

async function mount(adapterId: string): Promise<void> {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(AgentSettingsSection, { clients: clients(adapterId), page: 'permission' })
  app.mount(host)
  mounted.push(app)
  await untilDom(() => document.querySelector('[data-test="permission-editor"]') !== null)
}

function el(dataTest: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-test="${dataTest}"]`)
}

describe('the empty registry', () => {
  it('lands on the registry page and offers the runtime no-engine state', async () => {
    // No identity is the state the registry page fixes. Landing on the runtime page would show a
    // read the backend refuses to answer, so the section draws the registry instead — and the
    // runtime page, when reached, says what to register rather than "could not read, retry".
    const host = document.createElement('div')
    document.body.appendChild(host)
    const app = createApp(AgentSettingsSection, { clients: clients('generic-acp', []) })
    app.mount(host)
    mounted.push(app)
    await untilDom(() =>
      document.querySelector('[data-page="registry"]')?.getAttribute('aria-selected') === 'true',
    )
    expect(document.querySelector('[data-page="registry"]')?.getAttribute('aria-selected')).toBe('true')
    document.querySelector<HTMLButtonElement>('[data-page="runtime"]')?.click()
    await untilDom(() => document.querySelector('[data-test="runtime-no-engine"]') !== null)
    expect(document.querySelector('[data-test="runtime-no-engine"]')?.textContent).toContain(
      'No ACP engine is registered yet',
    )
    expect(document.querySelector('[data-test="runtime-unreadable"]')).toBeNull()
  })
})

describe('config authoring follows the adapter, not where the program came from', () => {
  it('opens the editor for a user-installed OpenCode engine', async () => {
    await mount('opencode')
    expect(el('agents-profile')?.textContent).toContain('opencode')
    expect(el('permission-editor-scope')).not.toBeNull()
    expect(el('permission-editor-unsupported')).toBeNull()
  })

  it('keeps the editor closed for an engine on another adapter', async () => {
    await mount('generic-acp')
    expect(el('permission-editor-unsupported')).not.toBeNull()
    expect(el('permission-editor-scope')).toBeNull()
  })
})
