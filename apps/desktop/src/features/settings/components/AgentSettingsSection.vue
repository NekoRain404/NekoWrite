<script setup lang="ts">

import { computed, ref, watch } from 'vue'
import { t } from '../../../i18n'
import {
  AGENT_SETTINGS_SECTIONS,
  AgentCatalogueBrowser,
  AgentConfigurationSettings,
  AgentPermissionSettings,
  AgentProviderSettings,
  AgentRegistrySettings,
  AgentRuntimeSettings,
  AgentSkillsSettings,
} from '../../agent-settings'
import { defaultEngineIdentity } from '../../agent-settings/services/agent-registry-policy'
import type {
  AgentRegistryEntry,
  AgentRegistryReadout,
  EngineIdentity,
} from '../../agent-settings/services/agent-registry-policy'
// Named by file rather than through the barrel: the catalogue's prefill is the *component's* own
// vocabulary (`index.ts` exports the sections' components and their label types, and a fifth type
// there would be a name with one caller). The specifier is the component the type belongs to.
import type { CataloguePrefill } from '../../agent-settings/components/AgentCatalogueBrowser.vue'
import type { AgentSettingsClients } from '../../../app/agent-settings-composition'
import type { AgentPageId } from '../types'
import { useAgentPanel } from '../composables/use-agent-panel'
import { resetContentScroll } from '../composables/content-scroll'
import AgentSettingsNavigation from './AgentSettingsNavigation.vue'

const props = withDefaults(defineProps<{
  clients: AgentSettingsClients
  showNavigation?: boolean
}>(), { showNavigation: true })
const active = defineModel<AgentPageId>('page', { default: 'runtime' })
/**
 * The pages this build can mount, for a navigation that lives outside this component.
 *
 * The dialog draws the agents tree in its own rail drawer. It cannot know which pages have a
 * client — that depends on the registry's answer — so this section, which does know, reports
 * the list and the drawer filters its rows with it. The section's own rail (`showNavigation`)
 * still exists for direct mounts and uses the same list.
 */
const emit = defineEmits<{ 'pages-changed': [pages: readonly AgentPageId[]] }>()

const { agentPanel, setAgentPanel } = useAgentPanel()

const identity = ref<EngineIdentity | null>(null)
/**
 * The registry's answer as the page last received it, kept whole for the summary at the top.
 *
 * `identity` is only the (engine, profile) pair the configuration pages are about, and it is `null`
 * in two states a summary must tell apart — nothing registered, and a registry that could not be
 * read. The readout itself is the difference, so the section keeps it rather than deriving a name
 * and a status from a pair that may not exist.
 */
const registryReadout = ref<AgentRegistryReadout | null>(null)
/**
 * Whether the registry has answered at all.
 *
 * `identity === null` means two different things before and after that moment — "still reading"
 * and "there is no default engine" — and the page lands differently for each. This flag is the
 * difference: the section does not redirect to the registry while it is still reading, and the
 * runtime page does not draw its empty-registry state until the answer says there is none.
 */
const registrySettled = ref(false)
/**
 * Whether the settled registry has no engine to describe.
 *
 * An unreadable registry is not this state: it leaves the runtime page to its own read, so a
 * failure to read the registry is never reported as "nothing is registered".
 */
const registryEmpty = ref(false)
/**
 * The adapter that owns config authoring, independent of where the program came from.
 *
 * This used to require `source !== 'external'`, which was a proxy for the bundled OpenCode the
 * build used to ship. With every engine user-installed, that proxy would have switched the
 * configuration writer off for the one adapter it exists for — so the gate is the adapter id, not
 * the provenance. OpenCode remains an optional adapter; a user's own `opencode` gets the editor.
 */
const verifiedOpenCode = ref(false)

function updateIdentity(readout: AgentRegistryReadout | null): void {
  registryReadout.value = readout
  identity.value = readout === null ? null : defaultEngineIdentity(readout)
  registrySettled.value = true
  registryEmpty.value = readout !== null && (readout.entries.length === 0 || readout.defaultAgentId === '')
  const entry = readout?.entries.find(entry => entry.agentId === identity.value?.agentId)
  verifiedOpenCode.value = entry?.adapterId === 'opencode'
}
// A different profile must not retain the previous page's pending reads or editable draft.
const identityKey = computed(() => identity.value === null ? '' : JSON.stringify(identity.value))

/**
 * The default engine's registration, when the registry named one.
 *
 * This is read off `defaultAgentId` rather than off {@link identity}: a registry can name a default
 * engine before it names the profile that belongs to it, and the summary is about the engine. The
 * configuration pages still wait for the pair; the header does not need to.
 */
const defaultEngine = computed<AgentRegistryEntry | null>(() => {
  const readout = registryReadout.value
  if (readout === null || readout.defaultAgentId === '') return null
  return readout.entries.find(entry => entry.agentId === readout.defaultAgentId) ?? null
})

/** Which of the four summary states the section is in. */
const registryView = computed<'loading' | 'empty' | 'ready' | 'unreadable'>(() => {
  if (!registrySettled.value) return 'loading'
  if (registryEmpty.value) return 'empty'
  return defaultEngine.value === null ? 'unreadable' : 'ready'
})

const engineRunning = computed(() =>
  registryReadout.value !== null
  && defaultEngine.value !== null
  && registryReadout.value.runningAgentIds.includes(defaultEngine.value.agentId),
)

/** The process state, in the same two words the runtime page uses. */
const engineStatus = computed(() =>
  engineRunning.value
    ? t('agent.settings.runtime.process.ready')
    : t('agent.settings.runtime.process.stopped'),
)

/**
 * A tone for the status, not a second sentence.
 *
 * A registration the backend reports as unlaunchable is not the same "not running" as one that is
 * simply stopped, and the summary has room for one colour rather than for the registry page's
 * five-sentence explanation. The row that explains each program state is one click away.
 */
const engineStatusTone = computed<'running' | 'stopped' | 'unavailable'>(() => {
  const entry = defaultEngine.value
  if (entry !== null && (!entry.enabled || entry.programState !== 'launchable')) return 'unavailable'
  return engineRunning.value ? 'running' : 'stopped'
})

function openRegistry(): void {
  active.value = 'registry'
}

const showing = computed(() =>
  identity.value === null
    ? t('agent.settings.agents.profile.unknown')
    : t('agent.settings.agents.profile.showing', {
        agent: identity.value.agentId,
        profile: identity.value.profileId,
      }),
)

const permissionClient = computed(() =>
  identity.value === null
    ? null
    : props.clients.permission(identity.value.agentId, identity.value.profileId),
)

const configClient = computed(() =>
  identity.value === null
    ? null
    : props.clients.config(identity.value.agentId, identity.value.profileId),
)

const skillsClient = computed(() =>
  identity.value === null
    ? null
    : props.clients.skills(identity.value.agentId, identity.value.profileId),
)

const authoringClient = computed(() =>
  identity.value === null
    ? null
    : props.clients.providerAuthoring(identity.value.agentId, identity.value.profileId),
)

const credentialClient = computed(() =>
  identity.value === null
    ? null
    : props.clients.credentials(identity.value.agentId, identity.value.profileId),
)

const cataloguePrefill = ref<CataloguePrefill | null>(null)

function onCatalogueUse(entry: CataloguePrefill): void {
  cataloguePrefill.value = entry
  active.value = landing('registry')
}

const providerPage = computed(() =>
  identity.value === null || credentialClient.value === null
    ? null
    : {
        client: props.clients.provider,
        credentialClient: credentialClient.value,
        agentId: identity.value.agentId,
        profileId: identity.value.profileId,
      },
)
const configurationPage = computed(() =>
  configClient.value === null || authoringClient.value === null
    ? null
    : { client: configClient.value, authoring: authoringClient.value },
)
const skillsPage = computed(() =>
  skillsClient.value === null ? null : { client: skillsClient.value },
)
const permissionPage = computed(() =>
  permissionClient.value === null ? null : { client: permissionClient.value },
)

const mountable = computed<Record<AgentPageId, boolean>>(() => ({
  // No pair and no gate: its subject is the engine this app starts rather than one profile.
  runtime: true,
  // The registry *is* what answers the pair, so it cannot be behind the pair's own gate.
  registry: true,
  // About no profile either: what the public registry publishes.
  catalogue: true,
  provider: providerPage.value !== null,
  configuration: configurationPage.value !== null,
  skills: skillsPage.value !== null,
  permission: permissionPage.value !== null,
}))

const available = computed<AgentPageId[]>(() =>
  AGENT_SETTINGS_SECTIONS.map((section) => section.id)
    .filter((id): id is AgentPageId => Object.hasOwn(mountable.value, id))
    .filter((id) => mountable.value[id]),
)
watch(available, (pages) => emit('pages-changed', pages), { immediate: true })

function landing(id: AgentPageId): AgentPageId {
  // No default engine is a state the registry page fixes; landing on the runtime page would show
  // a read the backend refuses to answer. This is the page a user with nothing configured needs.
  if (identity.value === null && mountable.value.registry) return 'registry'
  if (mountable.value[id] && available.value.includes(id)) return id
  return available.value[0] ?? 'registry'
}
// The registry's answer is what decides the landing page, and the immediate run is deliberately
// held until it arrives: redirecting to the registry during the first read would move the page
// under a user who already has an engine.
watch([mountable, registrySettled], () => {
  if (!registrySettled.value) return
  active.value = landing(active.value)
}, { immediate: true })

const root = ref<HTMLElement | null>(null)
watch(active, () => { resetContentScroll(root.value) })

const SENTENCES: Readonly<Record<string, string>> = {
  commands: t('agent.settings.agents.gaps.commands'),
  mcp: t('agent.settings.agents.gaps.mcp'),
}

const gaps = computed(() => [
  ...AGENT_SETTINGS_SECTIONS.filter((section) => !Object.hasOwn(mountable.value, section.id)).map(
    (section) => SENTENCES[section.id] ?? t('agent.settings.agents.gaps.other'),
  ),
])
</script>

<template>
  <section
    ref="root"
    class="settings-section"
    :aria-label="t('agent.settings.agents.section.title')"
  >
    <!-- One sentence for the whole tree. The per-page hints live on the pages themselves, and
         the switch's own explanation lives with the switch at the bottom. -->
    <p class="settings-note agents-lead">
      {{ t('agent.settings.agents.section.hint') }}
    </p>

    <!-- The state of the engine this app starts, before any page is chosen. -->
    <div
      class="agents-overview"
      aria-live="polite"
      data-test="agents-overview"
    >
      <div
        v-if="registryView === 'loading'"
        class="agents-engine-card is-muted"
        data-test="agents-engine-loading"
      >
        <span class="agents-engine-kicker">{{ t('agent.settings.runtime.facts.agent') }}</span>
        <span class="agents-engine-name">{{ t('agent.settings.runtime.loading') }}</span>
      </div>

      <!-- The actionable state. Nothing is registered, and the way out is the registry page,
           where the scan and the manual add form both live. -->
      <div
        v-else-if="registryView === 'empty'"
        class="agents-engine-card is-empty"
        data-test="agents-empty"
      >
        <div class="agents-engine-copy">
          <span class="agents-engine-kicker">{{ t('agent.settings.runtime.facts.agent') }}</span>
          <p class="agents-empty-title">
            {{ t('agent.registry.list.empty') }}
          </p>
          <p class="settings-note">
            {{ t('agent.registry.discovery.hint') }}
          </p>
        </div>
        <button
          type="button"
          class="agents-action"
          data-test="agents-empty-manage"
          @click="openRegistry"
        >
          {{ t('agent.settings.runtime.noEngine.action') }}
        </button>
      </div>

      <!-- A readable registry with a default engine. Name, provenance and process state are the
           three facts a user needs before deciding whether the pages below are about the engine
           they expect. -->
      <div
        v-else-if="registryView === 'ready' && defaultEngine"
        class="agents-engine-card"
        data-test="agents-engine-card"
      >
        <div class="agents-engine-copy">
          <span class="agents-engine-kicker">{{ t('agent.settings.runtime.facts.agent') }}</span>
          <span class="agents-engine-title">
            <strong data-test="agents-engine-name">{{ defaultEngine.displayName || defaultEngine.agentId }}</strong>
            <code>{{ defaultEngine.agentId }}</code>
          </span>
          <dl class="agents-engine-facts">
            <div class="agents-engine-fact">
              <dt>{{ t('agent.settings.runtime.facts.source') }}</dt>
              <dd data-test="agents-engine-source">
                {{ t('agent.settings.runtime.provenance.external') }}
              </dd>
            </div>
            <div class="agents-engine-fact">
              <dt>{{ t('agent.settings.runtime.process.label') }}</dt>
              <dd
                :data-state="engineStatusTone"
                data-test="agents-engine-status"
              >
                {{ engineStatus }}
              </dd>
            </div>
          </dl>
        </div>
        <button
          type="button"
          class="agents-action"
          data-test="agents-manage"
          @click="openRegistry"
        >
          {{ t('agent.registry.picker.manage') }}
        </button>
      </div>

      <!-- The registry answered, but not with an engine to describe. The registry page draws the
           backend's own failure; this card says why the summary is empty without inventing one. -->
      <div
        v-else
        class="agents-engine-card is-muted"
        data-test="agents-engine-unreadable"
      >
        <div class="agents-engine-copy">
          <span class="agents-engine-kicker">{{ t('agent.settings.runtime.facts.agent') }}</span>
          <p class="settings-note">
            {{ t('agent.settings.agents.profile.unknown') }}
          </p>
        </div>
        <button
          type="button"
          class="agents-action"
          data-test="agents-manage"
          @click="openRegistry"
        >
          {{ t('agent.settings.runtime.noEngine.action') }}
        </button>
      </div>
    </div>

    <AgentSettingsNavigation
      v-if="showNavigation"
      :pages="available"
      :active="active"
      @update:active="active = $event"
    />

    <!-- The pair the configuration pages are about. Empty before the registry names one; the
         summary above carries the reason in that state, so this line does not repeat it. -->
    <p
      class="agents-profile settings-note"
      data-test="agents-profile"
    >
      {{ identity === null ? '' : showing }}
    </p>


    <!-- The panel switch is a shell setting, not one of the engine's pages, so it is not in
         the rail. It sits ABOVE the pages rather than after them: at the product's minimum
         window (860x560) the summary and the rail already fill the dialog, and a switch placed
         below a full page would be off screen until the reader scrolled past it. -->
    <section
      class="agents-panel-group"
      data-test="agents-panel"
    >
      <label class="settings-field settings-toggle agents-panel-toggle">
        <span>{{ t('agent.settings.agents.panel.label') }}</span>
        <input
          :checked="agentPanel"
          data-agent-panel-switch
          type="checkbox"
          class="checkbox"
          @change="setAgentPanel(($event.target as HTMLInputElement).checked)"
        >
      </label>
      <p class="settings-note">
        {{ t('agent.settings.agents.panel.hint') }}
      </p>
    </section>

    <div
      class="agents-pages"
      data-test="agents-pages"
    >
      <AgentRuntimeSettings
        v-show="active === 'runtime'"
        :data-page="'runtime'"
        :client="props.clients.runtime"
        :engine-state="registrySettled ? (registryEmpty ? 'empty' : 'ready') : 'loading'"
        @open-registry="openRegistry"
      />
      <AgentRegistrySettings
        v-show="active === 'registry'"
        :data-page="'registry'"
        :client="props.clients.registry"
        :profile-id="identity?.profileId ?? ''"
        :can-start-session="false"
        :prefill="cataloguePrefill"
        @readout-changed="updateIdentity"
      />
      <AgentCatalogueBrowser
        v-show="active === 'catalogue'"
        :data-page="'catalogue'"
        :client="props.clients.catalogue"
        @use="onCatalogueUse"
      />
      <AgentProviderSettings
        v-if="providerPage"
        v-show="active === 'provider'"
        :key="`provider:${identityKey}`"
        :data-page="'provider'"
        :client="providerPage.client"
        :credential-client="providerPage.credentialClient"
        :agent-id="providerPage.agentId"
        :profile-id="providerPage.profileId"
      />
      <AgentConfigurationSettings
        v-if="configurationPage"
        v-show="active === 'configuration'"
        :key="`configuration:${identityKey}`"
        :data-page="'configuration'"
        :client="configurationPage.client"
        :authoring="configurationPage.authoring"
      />
      <AgentSkillsSettings
        v-if="skillsPage"
        v-show="active === 'skills'"
        :key="`skills:${identityKey}`"
        :data-page="'skills'"
        :client="skillsPage.client"
      />
      <AgentPermissionSettings
        v-if="permissionPage"
        v-show="active === 'permission'"
        :key="`permission:${identityKey}`"
        :data-page="'permission'"
        :client="permissionPage.client"
        :config-client="configClient ?? undefined"
        :verified-open-code="verifiedOpenCode"
      />
    </div>

    <div
      v-if="gaps.length"
      class="agents-gaps"
    >
      <span class="settings-label">{{ t('agent.settings.agents.gaps.title') }}</span>
      <p class="settings-note">
        {{ t('agent.settings.agents.gaps.intro') }}
      </p>

      <ul class="agent-gaps">
        <li
          v-for="(gap, index) in gaps"
          :key="index"
          class="agent-gap"
        >
          {{ gap }}
        </li>
      </ul>
    </div>
  </section>
</template>

<style scoped>
/* `.settings-section`, `.settings-label`, `.settings-toggle`, `.settings-field`
   and `.checkbox` are restated here, as every section in this dialog restates
   them: a scoped block belongs to the component that renders the element. */
.settings-section {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.settings-label {
  margin-top: 6px;
  font-size: 10px;
  font-weight: 600;
  letter-spacing: 0.04em;
  color: var(--app-muted);
}
.settings-section .settings-label:first-child { margin-top: 0; }
.settings-field { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--app-text); }
.settings-toggle {
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.settings-toggle > span { color: var(--app-text); font-size: 12px; }
.checkbox {
  width: 16px;
  height: 16px;
  flex: none;
  accent-color: var(--app-accent);
  cursor: pointer;
}
.settings-note {
  margin: 0;
  font-size: 11px;
  line-height: 1.6;
  color: var(--app-muted);
}
.agents-lead {
  padding-bottom: 2px;
}
.agents-overview { display: flex; flex-direction: column; }
.agents-engine-card {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px 16px;
  padding: 12px 14px;
  border: 1px solid color-mix(in srgb, var(--app-border) 78%, transparent);
  border-radius: var(--app-radius-md);
  background: color-mix(in srgb, var(--app-panel) 46%, transparent);
}
.agents-engine-card.is-empty {
  border-color: color-mix(in srgb, var(--app-accent) 42%, var(--app-border));
  background: color-mix(in srgb, var(--app-accent-soft) 34%, var(--app-panel));
}
.agents-engine-card.is-muted {
  background: color-mix(in srgb, var(--app-panel) 30%, transparent);
}
.agents-engine-copy {
  display: flex;
  flex: 1 1 220px;
  flex-direction: column;
  gap: 5px;
  min-width: 0;
}
.agents-engine-kicker {
  color: var(--app-muted);
  font-size: 10px;
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
.agents-engine-name,
.agents-engine-title {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 6px;
  min-width: 0;
  font-size: 14px;
  line-height: 1.35;
  color: var(--app-text);
}
.agents-engine-title code {
  color: var(--app-muted);
  font-family: var(--app-mono-font);
  font-size: 10px;
}
.agents-empty-title {
  margin: 0;
  font-size: 13px;
  font-weight: 600;
  line-height: 1.45;
  color: var(--app-text);
}
.agents-engine-facts {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 20px;
  margin: 2px 0 0;
}
.agents-engine-fact {
  display: flex;
  align-items: baseline;
  gap: 5px;
  min-width: 0;
}
.agents-engine-fact dt {
  color: var(--app-muted);
  font-size: 10px;
}
.agents-engine-fact dd {
  margin: 0;
  font-size: 11px;
  color: var(--app-text);
}
.agents-engine-fact dd[data-state='running'] { color: var(--app-accent); }
.agents-engine-fact dd[data-state='unavailable'] {
  color: var(--app-warn);
}
.agents-action {
  flex: none;
  align-self: center;
  min-height: 30px;
  padding: 0 11px;
  border: 1px solid color-mix(in srgb, var(--app-accent) 46%, var(--app-border));
  border-radius: var(--app-radius-sm);
  background: color-mix(in srgb, var(--app-accent-soft) 58%, var(--app-elevated));
  color: var(--app-text);
  font-family: var(--app-font);
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
  transition: background var(--app-motion-fast) var(--app-ease),
              border-color var(--app-motion-fast) var(--app-ease);
}
.agents-action:hover {
  border-color: color-mix(in srgb, var(--app-accent) 72%, var(--app-border));
  background: color-mix(in srgb, var(--app-accent-soft) 82%, var(--app-elevated));
}
.agents-action:focus-visible {
  outline: 2px solid var(--app-accent);
  outline-offset: 1px;
}
.agents-profile {
  margin: -2px 2px 0;
  font-size: 10px;
}
/* The box the seven pages live in.
   It carries no divider rules of its own any more, and that is the consequence of one page being
   on screen at a time rather than a tidy-up: the old rule drew a line *before every page* because
   seven of them were stacked in one scroll and the lines were what told them apart. The rail above
   delimits the page now, and a rule that tried to draw only above the drawn page would have to ask
   which sibling is `display: none` — a question with no selector a reader could trust. Six of the
   seven pages here are `v-show`-hidden in any frame.

   **No swap transition, on purpose.** `<Transition>` takes one child, and the reason the pages are
   `v-show`-hidden rather than unmounted is that unmounting them loses each page's draft and breaks
   the catalogue's hand-off to the registry's add form (the page watches `prefill`, not on mount).
   So there is nothing here to cross-fade, and §7.3's 正文稳定 is served by the absence: the click is
   the user's own, the page is already in the DOM, and nothing moves the text for a curve nobody
   asked for. The level above — the dialog's own section swap — carries the arrival vocabulary. */
.agents-pages {
  display: flex;
  flex-direction: column;
  padding-top: 12px;
  border-top: 1px solid color-mix(in srgb, var(--app-border) 54%, transparent);
}
.agents-panel-group {
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding-top: 12px;
  border-top: 1px solid color-mix(in srgb, var(--app-border) 54%, transparent);
}
.agents-panel-toggle > span { font-weight: 600; }
.agents-gaps {
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding-top: 8px;
  border-top: 1px solid color-mix(in srgb, var(--app-border) 64%, transparent);
}
.agents-gaps .settings-label { color: var(--app-text); }
.agent-gaps {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin: 0;
  padding-left: 16px;
  font-size: 11px;
  line-height: 1.6;
  color: var(--app-muted);
}
.agent-gap::marker { color: var(--app-accent); }

@media (max-width: 520px) {
  .agents-engine-card { flex-direction: column; }
  .agents-action { align-self: flex-start; }
}
</style>
