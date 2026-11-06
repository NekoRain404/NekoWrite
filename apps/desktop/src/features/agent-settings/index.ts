/**
 * The agent settings tree's public API.
 *
 * §9 gives a feature one entry point, and §13.11 gives it one rule — a name is exported when a
 * second real caller exists, rather than in case one appears. The second caller here is T16's
 * `SettingsPanel.vue`, which mounts these sections in the settings dialog, and that is what this
 * file is for: it names the sections, the vocabulary they share, and nothing else. No store,
 * no service and no helper is exported, because nothing outside the tree calls one.
 *
 * The list has grown past the seven pages §10.2's T16 row enumerates, twice, and each addition is a
 * page the tree was missing rather than a page invented here: `configuration` is the engine's own
 * configuration document (`agent_config_document` / `agent_config_edit`, which had no caller), and
 * `catalogue` is the catalogue browser that shipped behind no mount point at all. A section is in
 * this list when a component exists for it; whether it is *mounted* is `AgentSettingsSection.vue`'s
 * answer, and the two are deliberately not the same list.
 *
 * `AgentRegistrySettings` is exported beside the six rather than rebuilt: T13a delivered it and it
 * is done, and a page that an export line can reach does not need a second version of itself. Its
 * own entry points (`AgentRegistryClient`, `AgentRegistryLabels`, the policy functions) stay where
 * they are, in `components/AgentRegistrySettings.vue` and `services/agent-registry-policy.ts`,
 * because a caller that wants them can name those files directly.
 *
 * ## Where the copy lives, for now
 *
 * Every section takes an optional `labels` prop with an English default in its own file. The
 * catalogue (`src/i18n/namespaces/agent.ts`, where `agent.registry.*` lives) is **not** this task's
 * file, so the sentences were not moved into it. The shape is the one T13a's page already uses, so a
 * later move is mechanical: each default is a single function returning one flat record, and every
 * key in it is a literal in that function — which is what the i18n guard test needs to see. Until
 * then these pages are English-only, which is a real gap rather than a decision: it is reported.
 *
 * ## The one thing declared here rather than in a component
 *
 * {@link SettingOrigin} is the vocabulary for §8's acceptance clause on these pages — that a model,
 * an MCP server and a command each say *where they came from* rather than only what they are. Three
 * sections need it, and three copies of a union this small is three places for it to drift apart;
 * the components import it as a type, so the import is erased and this barrel stays a barrel rather
 * than becoming a runtime dependency of the pages it lists.
 */

export { default as AgentRuntimeSettings } from './components/AgentRuntimeSettings.vue'
export { default as AgentProviderSettings } from './components/AgentProviderSettings.vue'
export { default as AgentConfigurationSettings } from './components/AgentConfigurationSettings.vue'
export { default as AgentCatalogueBrowser } from './components/AgentCatalogueBrowser.vue'
export { default as AgentSkillsSettings } from './components/AgentSkillsSettings.vue'
export { default as AgentCommandsSettings } from './components/AgentCommandsSettings.vue'
export { default as AgentMcpSettings } from './components/AgentMcpSettings.vue'
export { default as AgentPermissionSettings } from './components/AgentPermissionSettings.vue'
export { default as AgentRegistrySettings } from './components/AgentRegistrySettings.vue'

export type { AgentRuntimeLabels } from './components/AgentRuntimeSettings.vue'
export type { AgentProviderLabels } from './components/agent-provider-labels'
export type { AgentSkillsLabels } from './components/AgentSkillsSettings.vue'
export type { AgentCommandsLabels } from './components/AgentCommandsSettings.vue'
export type { AgentMcpLabels } from './components/AgentMcpSettings.vue'
export type { AgentPermissionLabels } from './components/AgentPermissionSettings.vue'

/**
 * Where one value on these pages comes from.
 *
 * The three arms are the three answers that are actually different, and each one exists because
 * leaving it out produces a specific mistake:
 *
 *  - **`host`** — this app injected a root or wrote a document, and it can say which one. An
 *    environment variable is named when there is one, because §8.1 requires 「列出实际生效源」 and a
 *    path alone does not say what put it there.
 *  - **`engine`** — the engine found it by its own rules, in a place this app does not own and does
 *    not claim to have closed. §8.1 names the failure this prevents: `OPENCODE_CONFIG_DIR` is not a
 *    complete isolation switch, so a page that rendered only injected paths would be describing a
 *    world with nothing else in it.
 *  - **`session`** — the engine published it while a session was running (§4.1's command list), so it
 *    is true of *that* session and stops being true when the session changes.
 */
export type SettingOrigin =
  | { kind: 'host'; variable: string | null; path: string }
  | { kind: 'engine'; what: string }
  | { kind: 'session'; what: string }

/**
 * One section of the tree, in the order a navigation should offer it.
 *
 * A list rather than seven imports at the call site, because the order and the identity of the
 * pages are one fact and T16's navigation would otherwise keep its own copy of it. This file
 * declares *what exists*; T16 decides what is shown, and whether a page with nothing behind it is
 * hidden.
 *
 * **An entry is its id, and nothing else, and that is a decision rather than an unfinished
 * shape.** Two fields used to sit beside it — `mounts`, the component's own export name, and
 * `needsRuntime`, whether the section could do anything with no engine running — and nothing read
 * either of them. The first was a second spelling of the export names twenty lines above it that
 * nothing checked, kept "so a navigation can bind it without a second lookup table" by a
 * navigation that was never built.
 *
 * The second was worse than unused, because it was a *claim*, and the pages it claimed about are
 * the ones that refuse it. `permission`, marked `true`, draws the backend's own 「no engine is
 * running」 as a state of its own rather than being hidden (`AgentPermissionGrants.vue`'s
 * `notRunning`, asserted in `SettingsPanel.agents.pages.test.ts`); `skills`, marked `false` and so
 * agreeing with the note the entry carried, is the arm that shows why agreement is not enough —
 * the note already says a navigation that hid it while the rail is off "would be hiding the page
 * in the state it is built for", which is the argument against that navigation existing at all.
 * A field whose yes and whose no both lead away from the thing it was written for is a field with
 * no reader, and §13.11's rule for this file's *exports* — a name is exported when a second real
 * caller exists, rather than in case one appears — is the same rule applied to a field.
 * `index.test.ts` is where that stays true.
 */
export interface AgentSettingsSection {
  id: string
}

export const AGENT_SETTINGS_SECTIONS: readonly AgentSettingsSection[] = [
  { id: 'runtime' },
  // Engine management before per-engine configuration: the first question a
  // user with nothing configured asks is "what will run?", and the registry is
  // where that is answered. The catalogue is the discovery half of the same
  // question.
  { id: 'registry' },
  { id: 'catalogue' },
  { id: 'provider' },
  // The engine's own configuration document. Beside `provider` because §8.1
  // puts provider credentials, model ids and configuration files in one row:
  // they are all per engine, and the two pages are about the same pair.
  { id: 'configuration' },
  // §8.2's page reads and changes directories, so it does everything it does
  // with no engine running at all.
  { id: 'skills' },
  { id: 'permission' },
  // The two pages this build has no client for. They stay in the declaration
  // so the gaps sentence can name them; the rail filters them out.
  { id: 'commands' },
  { id: 'mcp' },
]
