/**
 * The shared harness for the settings-section browser specs.
 *
 * It mounts one section in the page the dev server already serves, with a fake
 * client assembled inside the page (a function cannot cross `evaluate`, and the
 * fake has to rewrite its own state so "the next read reflects the change" is
 * true on the page). The assertions live in `agent-settings.spec.ts` and
 * `agent-settings-pages.spec.ts`; this module is only how they get a section on
 * screen.
 */
import { expect, type Page } from '@playwright/test'

// Type-only, and that is the point: `vue-tsc` runs over `e2e/**` in this project, so annotating
// each fake with the section's own client port is the one place these components are checked
// against a caller. The imports are erased at run time — a page has no import map — but every
// method, argument and return shape below has to match what the component declares.
import type {
  AgentRuntimeClient,
  AgentRuntimeReadout,
} from '/src/features/agent-settings/components/AgentRuntimeSettings.vue'
import type { AgentProviderClient } from '/src/features/agent-settings/components/AgentProviderSettings.vue'
import type {
  AgentProfileReadout,
  ProfileUpdate,
} from '/src/features/agent-settings/services/agent-settings-policy.ts'
import type {
  AgentSkillsClient,
  SkillEntryView,
  SkillPreviewView,
  SkillRefusal,
  SkillScopeView,
} from '/src/features/agent-settings/components/AgentSkillsSettings.vue'
import type {
  AgentCommandsClient,
  AgentCommandsReadout,
} from '/src/features/agent-settings/components/AgentCommandsSettings.vue'
import type {
  AgentMcpClient,
  AgentMcpReadout,
} from '/src/features/agent-settings/components/AgentMcpSettings.vue'
import type {
  AgentPermissionClient,
  GrantsReadout,
  PermissionReadout,
} from '/src/features/agent-settings/services/agent-permission-ipc'

export const SECTIONS = {
  runtime: { url: '/src/features/agent-settings/components/AgentRuntimeSettings.vue', host: 'e2e-runtime' },
  provider: { url: '/src/features/agent-settings/components/AgentProviderSettings.vue', host: 'e2e-provider' },
  skills: { url: '/src/features/agent-settings/components/AgentSkillsSettings.vue', host: 'e2e-skills' },
  commands: { url: '/src/features/agent-settings/components/AgentCommandsSettings.vue', host: 'e2e-commands' },
  mcp: { url: '/src/features/agent-settings/components/AgentMcpSettings.vue', host: 'e2e-mcp' },
  permission: { url: '/src/features/agent-settings/components/AgentPermissionSettings.vue', host: 'e2e-permission' },
} as const

export type SectionName = keyof typeof SECTIONS

/** What the page's fake backend records, so a test can ask what the page actually did. */
export interface Harness {
  calls: { method: string; args: unknown[] }[]
  unmount(): void
}

declare global {
  interface Window {
    __agentSettings?: Harness
  }
}

/**
 * Put one section on screen with a fake backend built inside the page.
 *
 * The payloads are passed as plain data and the client is assembled in the browser, because a
 * function cannot cross the `evaluate` boundary — and because the fake has to *mutate* its own state
 * when the page changes something, which is what makes "the next read reflects it" true here as it
 * is with the real backend.
 */
export async function open(page: Page, section: SectionName, payload: unknown): Promise<void> {
  // The app's default locale is Chinese and these sections carry their own English copy today; the
  // pin is here so a later move into the catalogue does not change what is asserted. Everything
  // asserted below is a fact — a variable, a path, a file name — rather than a translation of one.
  await page.addInitScript(() => {
    localStorage.setItem('nekowite.locale', 'en')
  })
  await page.goto('/')
  await page.evaluate(
    async ({ section: name, url, hostId, data }) => {
      const source = await (await fetch('/src/main.ts')).text()
      const vueUrl = source.match(/["']([^"']*\/deps\/vue\.js[^"']*)["']/)?.[1]
      if (vueUrl === undefined) throw new Error('the dev server serves no vue dependency')
      const vue = (await import(/* @vite-ignore */ vueUrl)) as typeof import('vue')
      const component = (await import(/* @vite-ignore */ url)) as { default: unknown }

      window.__agentSettings?.unmount()

      const state: Harness = { calls: [], unmount: () => undefined }
      const record = (method: string, ...args: unknown[]): void => {
        state.calls.push({ method, args })
      }
      // The state the fake reads from, and *rewrites* when the page changes something — which is
      // what makes the next `read` reflect the change, as the real backend's does. `skills` and
      // `disabled` are the two lists a switch moves an entry between.
      const initial = data as Record<string, unknown>
      const skills = [...((initial.skills ?? []) as SkillEntryView[])]
      const disabled = [...((initial.disabled ?? []) as SkillEntryView[])]
      // The directories the engine's rules name, as `agent_skills_read` answers them for an
      // app-managed profile: the profile's own, and the two another tool owns — which this launch's
      // `OPENCODE_DISABLE_EXTERNAL_SKILLS` stops the engine reading. A payload may override the
      // list, which is what the tests about per-scope empty states and about a profile with nowhere
      // to import into do.
      const scopes = (initial.scopes ?? [
        {
          id: 'engine-global',
          label: 'This app’s profile, read by the engine',
          root: '/home/someone/profile/XDG_CONFIG_HOME/skills',
          suppressedBy: null,
        },
        {
          id: 'claude-code',
          label: 'Another tool’s directory (.claude)',
          root: '/home/someone/profile/HOME/.claude/skills',
          suppressedBy: 'OPENCODE_DISABLE_EXTERNAL_SKILLS',
        },
        {
          id: 'agents-directory',
          label: 'Another tool’s directory (.agents)',
          root: '/home/someone/profile/HOME/.agents/skills',
          suppressedBy: 'OPENCODE_DISABLE_EXTERNAL_SKILLS',
        },
      ]) as SkillScopeView[]
      const importScope = (initial.importScope === undefined ? 'engine-global' : initial.importScope) as string | null

      // One client per section, each annotated with the port that section declares. The annotation
      // is what makes this file evidence rather than a description: a component whose `read` grew a
      // parameter, or whose readout lost a field, fails to compile here.
      const readOnce = <T>(answer: T) => async (): Promise<T> => {
        record('read')
        return answer
      }
      const clients = {
        runtime: { read: readOnce(initial as unknown as AgentRuntimeReadout) } satisfies AgentRuntimeClient,
        provider: {
          read: readOnce(initial as unknown as AgentProfileReadout),
          write: async (write) => {
            record('write', write)
            // Annotated rather than inferred: the applied arm is one of three, and a bare literal
            // would be widened to `string` without something to check it against.
            const applied: ProfileUpdate = { status: 'applied', fields: write.fields }
            return applied
          },
        } satisfies AgentProviderClient,
        commands: { read: readOnce(initial as unknown as AgentCommandsReadout) } satisfies AgentCommandsClient,
        mcp: { read: readOnce(initial as unknown as AgentMcpReadout) } satisfies AgentMcpClient,
        permission: {
          read: readOnce(initial as unknown as PermissionReadout),
          // The grant half, driven from the same payload so one object describes the whole page.
          // The list is *rewritten* on revoke, which is what makes "the next read reflects the
          // engine" true here as it is with the real backend — and the arm is the payload's, so a
          // test can put the page in `unsupported` or `not-running` without a second switch.
          grants: async () => (initial.grants ?? { kind: 'not-running' }) as GrantsReadout,
          revoke: async (grantId) => {
            record('revoke', grantId)
            const answer = (initial.grants ?? { kind: 'not-running' }) as GrantsReadout
            if (answer.kind !== 'listed') return answer
            return { kind: 'listed', grants: answer.grants.filter((grant) => grant.id !== grantId) }
          },
        } satisfies AgentPermissionClient,
        skills: {
          read: async () => {
            record('read')
            return { scopes, importScope, skills: [...skills], disabled: [...disabled] }
          },
          preview: async (source) => {
            record('preview', source)
            // A payload with no preview answers as a refusal, which is a shape the page renders:
            // `'kind' in answer` has to be handed an object, never nothing.
            return (initial.preview ?? { kind: 'missing', path: source }) as SkillPreviewView | SkillRefusal
          },
          import: async (source, replace) => {
            record('import', source, replace)
            // A refused name is refused once. The second, explicit action is the one that replaces,
            // which is what the backend does with `Overwrite::Replace`.
            if (initial.importRefusal === undefined) return null
            return (replace ? (initial.replaceResult ?? null) : initial.importRefusal) as SkillRefusal | null
          },
          setEnabled: async (skillName, scope, enabled) => {
            record('setEnabled', skillName, scope, enabled)
            if (initial.setEnabledRefusal !== undefined) return initial.setEnabledRefusal as SkillRefusal
            // The move `skills.rs` performs, so a page that only hid the row would leave the two
            // lists disagreeing with what is on screen.
            const moving = skills.find((entry) => entry.name === skillName)
            if (moving === undefined) return null
            skills.splice(skills.indexOf(moving), 1)
            const stored: SkillEntryView = {
              ...moving,
              surface: { kind: 'disabled' },
              directory: `/store/disabled/${skillName}-0`,
            }
            disabled.push(stored)
            return null
          },
        } satisfies AgentSkillsClient,
      }

      const host = document.createElement('div')
      host.id = hostId
      host.style.cssText =
        'position: fixed; top: 0; left: 0; width: 540px; max-height: 100vh; overflow: auto; z-index: 60;'
      document.body.append(host)
      // The identity is the provider section's business; the others take only their client, and
      // handing them props they do not declare would put them in the DOM as attributes.
      const app = vue.createApp(
        component.default as never,
        name === 'provider'
          ? { client: clients[name], agentId: 'opencode', profileId: 'default' }
          : { client: clients[name] },
      )
      app.mount(host)
      state.unmount = () => app.unmount()
      window.__agentSettings = state
    },
    { section, url: SECTIONS[section].url, hostId: SECTIONS[section].host, data: payload },
  )
  await expect(page.locator(`#${SECTIONS[section].host} .settings-section`)).toBeAttached()
}

export const calls = (page: Page) => page.evaluate(() => window.__agentSettings?.calls ?? [])

/** Only the calls the client actually has. Anything else would be a page reaching past its port. */
export async function calledMethods(page: Page): Promise<string[]> {
  return (await calls(page)).map((call) => call.method)
}

export const row = (page: Page, selector: string) => page.locator(selector)
