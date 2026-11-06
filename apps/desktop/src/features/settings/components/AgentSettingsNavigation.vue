<script setup lang="ts">
/**
 * The agent settings tree's rail: one row per page this build can show, in the order a user needs
 * them rather than the order the tree declares.
 *
 * A file of its own for the reason `SettingsNavigation.vue` is a file of its own — the icons and the
 * labels are the rail's, and the container that switches between the pages stays free of them. It
 * is a second-level rail, under the dialog's own: the dialog's rail switches *sections*, and this
 * one switches the pages inside the agents section.
 *
 * **The groups follow the work, not the implementation.** A user arrives asking three questions in
 * order: what is running, which engines exist, and how is the current one configured. The rail is
 * therefore grouped as status → engines → configuration → permissions, and within a group the rows
 * run in the order a new user reads them: the registry before the catalogue, and the provider
 * before the engine's own document. Four columns of ten-character labels was the previous shape,
 * and at the product's 860px minimum it turned every row into an ellipsis. Two columns of vertical
 * lists keep the words whole; a narrow dialog falls back to a single column.
 *
 * **Every label is the page's own.** Each of the seven components already draws a `section.title` at
 * the top of itself, and each default is a literal `t()` call in that component's own labels file.
 * A rail that wrote its own wording would be a second name for one page, and the two would drift the
 * first time either was edited — resolving the page's own key is what makes the row and the heading
 * the same words. The calls below are literal rather than built from the id, because a key the
 * source constructs cannot be seen missing from the catalogue by the i18n guard: a rename would
 * reach the rail as an id printed where a sentence belongs.
 *
 * **The order and the membership are the caller's.** It renders `pages`, filtered into the groups,
 * and a page this build has no client for is not in that list at all: §5.2 forbids a control that
 * leads nowhere, and those sections are *stated* as sentences by the container rather than drawn as
 * rows here. The filter is applied to the groups themselves rather than with `v-show`, so an
 * unavailable page has no button in the tree at all.
 */
import { computed } from 'vue'
import { Activity, Cable, FileCog, Globe, Server, ShieldCheck, Wand2 } from 'lucide-vue-next'
import { t } from '../../../i18n'
import type { AgentPageId } from '../types'

const props = defineProps<{ pages: readonly AgentPageId[]; active: AgentPageId }>()
const emit = defineEmits<{ (e: 'update:active', page: AgentPageId): void }>()

/** The page's own heading, so the row and the page cannot say two different things. */
const LABELS: Record<AgentPageId, string> = {
  runtime: t('agent.settings.runtime.section.title'),
  provider: t('agent.settings.provider.section.title'),
  configuration: t('agent.settings.config.section.title'),
  skills: t('agent.settings.skills.section.title'),
  permission: t('agent.settings.permission.section.title'),
  registry: t('agent.registry.section.title'),
  catalogue: t('agent.catalogue.section.title'),
}

type GroupId = 'status' | 'engines' | 'configuration' | 'permission'
interface PageGroup {
  id: GroupId
  pages: readonly AgentPageId[]
}

/**
 * The groups in reading order, and the page order inside each.
 *
 * `runtime` is alone because it answers a different question from every other page: what this app
 * starts, not what one engine's profile contains. `registry` and `catalogue` both answer "which
 * engines are there", one for installed programs and one for installable ones. The three
 * configuration pages share the current engine/profile pair, and permission is the page that
 * changes what that engine may do rather than what it looks like.
 */
const GROUPS: readonly PageGroup[] = [
  { id: 'status', pages: ['runtime'] },
  { id: 'engines', pages: ['registry', 'catalogue'] },
  { id: 'configuration', pages: ['provider', 'configuration', 'skills'] },
  { id: 'permission', pages: ['permission'] },
]
const GROUP_LABELS: Record<GroupId, string> = {
  status: t('agent.settings.agents.groups.operation'),
  engines: t('agent.settings.agents.groups.registration'),
  configuration: t('agent.settings.agents.groups.integration'),
  permission: t('agent.settings.agents.groups.governance'),
}

/** One icon per page, by what the page is about rather than by which engine it configures. */
const ICONS: Record<AgentPageId, typeof Activity> = {
  runtime: Activity,
  provider: Cable,
  configuration: FileCog,
  skills: Wand2,
  permission: ShieldCheck,
  registry: Server,
  catalogue: Globe,
}

/** Groups with their unavailable rows removed; an empty group is not drawn at all. */
const groups = computed(() =>
  GROUPS.map((group) => ({
    ...group,
    pages: group.pages.filter((page) => props.pages.includes(page)),
  })).filter((group) => group.pages.length > 0),
)
</script>

<template>
  <nav
    class="agents-rail"
    role="tablist"
    :aria-label="t('agent.settings.agents.pages')"
  >
    <div
      v-for="group in groups"
      :key="group.id"
      class="agents-group"
      :data-group="group.id"
    >
      <span class="agents-group-label">{{ GROUP_LABELS[group.id] }}</span>
      <div class="agents-group-tabs">
        <button
          v-for="page in group.pages"
          :key="page"
          type="button"
          role="tab"
          class="agents-tab"
          :class="{ active: page === active }"
          :aria-selected="page === active"
          :data-page="page"
          @click="emit('update:active', page)"
        >
          <component
            :is="ICONS[page]"
            :size="14"
            :stroke-width="1.8"
            class="agents-tab-icon"
          />
          <span class="agents-tab-label">{{ LABELS[page] }}</span>
        </button>
      </div>
    </div>
  </nav>
</template>

<style scoped>
/* Two columns, each cell one whole group. The old shape put all four groups in one row of four
   equal columns; at the 860px dialog minimum that left about 140px per column and every label
   ended in an ellipsis. Here a cell is at least half the rail, and the labels wrap instead of
   being clipped. The rail is only drawn when `showNavigation` is true — the dialog's own rail
   carries the page list in the real settings window — but it has to hold up on its own too. */
.agents-rail {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  align-items: start;
  gap: 12px 14px;
  margin-top: 2px;
  padding: 10px;
  border: 1px solid color-mix(in srgb, var(--app-border) 78%, transparent);
  border-radius: var(--app-radius-md);
  background: color-mix(in srgb, var(--app-panel) 42%, transparent);
  user-select: none;
}
.agents-group {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.agents-group-label {
  display: block;
  padding: 0 8px;
  color: var(--app-muted);
  font-size: 10px;
  font-weight: 600;
  letter-spacing: .06em;
  line-height: 1.5;
  text-transform: uppercase;
}
.agents-group-tabs {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.agents-tab {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  min-width: 0;
  min-height: 32px;
  padding: 6px 9px;
  border: 1px solid transparent;
  border-radius: var(--app-radius-sm);
  background: transparent;
  color: color-mix(in srgb, var(--app-text) 72%, var(--app-muted));
  font-family: var(--app-font);
  font-size: 11px;
  font-weight: 500;
  letter-spacing: -0.01em;
  line-height: 1.35;
  text-align: left;
  cursor: pointer;
  transition: background var(--app-motion-fast) var(--app-ease),
              color var(--app-motion-fast) var(--app-ease),
              border-color var(--app-motion-fast) var(--app-ease);
}
.agents-tab-icon {
  flex: none;
  color: color-mix(in srgb, var(--app-accent) 70%, var(--app-muted));
}
.agents-tab-label {
  min-width: 0;
  white-space: normal;
  overflow-wrap: break-word;
}
.agents-tab:hover {
  color: var(--app-text);
  background: color-mix(in srgb, var(--app-panel) 62%, transparent);
}
.agents-tab:focus-visible {
  outline: 2px solid var(--app-accent);
  outline-offset: 1px;
}
.agents-tab.active {
  border-color: color-mix(in srgb, var(--app-accent) 52%, var(--app-border));
  background: color-mix(in srgb, var(--app-accent-soft) 68%, var(--app-elevated));
  color: var(--app-text);
  font-weight: 600;
}
.agents-tab.active .agents-tab-icon { color: var(--app-accent); }

/* One column when the rail itself has no room for two lists. The 720px breakpoint is measured
   on the viewport, which is the only width a scoped rule can see; the fixed two-column layout
   above already leaves each cell wider than the longest label at the dialog's own minimum. */
@media (max-width: 720px) {
  .agents-rail { grid-template-columns: 1fr; }
}
</style>
