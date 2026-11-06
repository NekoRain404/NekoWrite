/**
 * The agents tree's pages: order, label and icon, in one place.
 *
 * Two rails draw these rows — the dialog's drawer (`SettingsNavigation.vue`) and the section's
 * own grouped rail, which direct mounts still use — and a second copy of seven labels is seven
 * places for the row and the page to start saying different words. The labels are literal `t()`
 * calls inside a switch rather than a record built from an id: the i18n guard reads literal keys,
 * so a rename reaches this file instead of printing an id where a sentence belongs.
 */
import { Activity, Cable, FileCog, Globe, Server, ShieldCheck, Wand2 } from 'lucide-vue-next'
import { t } from '../../../i18n'
import type { AgentPageId } from '../types'

/**
 * The pages that are mountable before the registry has answered.
 *
 * The other four are pages about one engine/profile pair, and the pair does not exist until the
 * registry read returns. The drawer starts from these three and widens when the section reports
 * its answer, which is the same rule the section's own rail applies.
 */
export const AGENT_PAGE_ALWAYS_AVAILABLE: readonly AgentPageId[] = [
  'runtime',
  'registry',
  'catalogue',
]

export function agentPageLabel(page: AgentPageId): string {
  switch (page) {
    case 'runtime': return t('agent.settings.runtime.section.title')
    case 'registry': return t('agent.registry.section.title')
    case 'catalogue': return t('agent.catalogue.section.title')
    case 'provider': return t('agent.settings.provider.section.title')
    case 'configuration': return t('agent.settings.config.section.title')
    case 'skills': return t('agent.settings.skills.section.title')
    case 'permission': return t('agent.settings.permission.section.title')
  }
}

export const AGENT_PAGE_ICONS: Record<AgentPageId, typeof Activity> = {
  runtime: Activity,
  registry: Server,
  catalogue: Globe,
  provider: Cable,
  configuration: FileCog,
  skills: Wand2,
  permission: ShieldCheck,
}
