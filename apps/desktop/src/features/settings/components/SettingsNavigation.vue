<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import {
  BarChart3, Bell, Bot, Cat, ChevronDown, Download, FolderGit2, Info, Keyboard,
  Heart, MessageCircle, Palette, PawPrint, Puzzle, Settings2,
  SlidersHorizontal, Sparkles, Type, UserRound,
} from 'lucide-vue-next'
import { t } from '../../../i18n'
import {
  PET_SETTINGS_PAGES, PET_SETTINGS_SECTION, type PetSettingsPage,
} from '../../../platform/gateways/pet-contracts'
import type { SettingsSectionId } from '../types'

const activeSection = defineModel<SettingsSectionId>('activeSection', { required: true })
const petPage = defineModel<PetSettingsPage>('petPage', { required: true })
defineProps<{ petPagesEnabled?: boolean }>()

const SECTIONS = computed<Array<{ id: SettingsSectionId; label: string; icon: typeof Type }>>(() => [
  { id: 'usage', label: t('settings.section.usage'), icon: BarChart3 },
  { id: 'general', label: t('settings.section.general'), icon: SlidersHorizontal },
  { id: 'appearance', label: t('settings.section.appearance'), icon: Palette },
  { id: 'editor', label: t('settings.section.editor'), icon: Type },
  { id: 'shortcuts', label: t('settings.section.shortcuts'), icon: Keyboard },
  { id: 'export', label: t('settings.section.export'), icon: Download },
  { id: 'ai', label: t('settings.section.ai'), icon: Sparkles },
  { id: 'plugins', label: t('settings.section.plugins'), icon: Puzzle },
  { id: 'agents', label: t('settings.section.agents'), icon: Bot },
  { id: PET_SETTINGS_SECTION, label: t('settings.section.desktopPet'), icon: PawPrint },
  // About is last on purpose: it is the place a user goes to *after* the work,
  // and keeping it between the working sections made it read like one more
  // thing to configure.
  { id: 'about', label: t('settings.section.about'), icon: Info },
])

const PET_ICONS: Record<PetSettingsPage, typeof Type> = {
  general: Settings2,
  character: Cat,
  bubble: MessageCircle,
  notification: Bell,
  care: Heart,
  project: FolderGit2,
  advanced: UserRound,
}
const PET_PAGES = computed(() => PET_SETTINGS_PAGES.map((id) => ({
  id, label: t(`settings.pet.page.${id}`), icon: PET_ICONS[id],
})))

function isExpandable(id: SettingsSectionId): boolean {
  return id === PET_SETTINGS_SECTION
}

// The agents tree has its own grouped navigation inside the section (`AgentSettingsSection`
// with `showNavigation`), so the dialog's rail carries one row for it rather than seven. The
// pet's pages are the only second level the dialog's rail still reveals.
const petExpanded = ref(activeSection.value === PET_SETTINGS_SECTION)

function isExpanded(id: SettingsSectionId): boolean {
  return id === PET_SETTINGS_SECTION && petExpanded.value
}

function openSection(id: SettingsSectionId): void {
  if (!isExpandable(id)) {
    activeSection.value = id
    return
  }
  const wasActive = activeSection.value === id
  activeSection.value = id
  petExpanded.value = wasActive ? !petExpanded.value : true
}

function openPetPage(page: PetSettingsPage): void {
  activeSection.value = PET_SETTINGS_SECTION
  petExpanded.value = true
  petPage.value = page
}

// A setting-location request can arrive from another window while this dialog
// is already open. Keep both trees independent, but reveal the requested tree
// so its selected child page is reachable and announced.
watch(activeSection, (section) => {
  if (section === PET_SETTINGS_SECTION) petExpanded.value = true
})

</script>

<template>
  <aside
    class="dialog-nav"
    role="tablist"
    :aria-label="t('settings.dialogTitle')"
  >
    <div
      v-for="s in SECTIONS"
      :key="s.id"
      class="nav-group"
    >
      <button
        type="button"
        class="nav-row"
        role="tab"
        :data-section="s.id"
        :class="{ active: activeSection === s.id, 'nav-row-major': s.id === 'agents' }"
        :aria-current="activeSection === s.id ? 'page' : undefined"
        :aria-selected="activeSection === s.id"
        :aria-expanded="isExpandable(s.id) ? isExpanded(s.id) : undefined"
        @click="openSection(s.id)"
      >
        <component
          :is="s.icon"
          class="nav-row-icon"
          :size="16"
          :stroke-width="1.8"
        />
        <span>{{ s.label }}</span>
        <ChevronDown
          v-if="isExpandable(s.id)"
          class="nav-chevron"
          :class="{ open: isExpanded(s.id) }"
          :size="14"
        />
      </button>

      <Transition name="subnav">
        <div
          v-if="s.id === PET_SETTINGS_SECTION && isExpanded(s.id) && petPagesEnabled"
          class="settings-subnav pet-settings__rail"
          role="tablist"
          :aria-label="t('settings.section.desktopPet')"
        >
          <button
            v-for="page in PET_PAGES"
            :key="page.id"
            type="button"
            role="tab"
            class="settings-subnav-row pet-settings__tab"
            :class="{ active: activeSection === PET_SETTINGS_SECTION && petPage === page.id }"
            :aria-selected="activeSection === PET_SETTINGS_SECTION && petPage === page.id"
            :data-page="page.id"
            @click="openPetPage(page.id)"
          >
            <component
              :is="page.icon"
              :size="13"
              :stroke-width="1.8"
            />
            <span>{{ page.label }}</span>
          </button>
        </div>
      </Transition>
    </div>
  </aside>
</template>

<style scoped>
.dialog-nav {
  display: flex;
  flex: none;
  flex-direction: column;
  gap: 1px;
  width: 218px;
  padding: 14px 10px 18px;
  overflow-y: auto;
  border-right: 1px solid color-mix(in srgb, var(--app-border) 60%, transparent);
  background: color-mix(in srgb, var(--app-panel) 42%, transparent);
  user-select: none;
}
.nav-group { display: grid; gap: 2px; }
.nav-row {
  display: grid;
  grid-template-columns: 16px minmax(0, 1fr) 14px;
  align-items: center;
  gap: 8px;
  width: 100%;
  min-height: 36px;
  padding: 0 10px;
  border: 0;
  border-radius: var(--app-radius-md);
  background: transparent;
  color: color-mix(in srgb, var(--app-text) 72%, var(--app-muted));
  font: 500 12px var(--app-font);
  letter-spacing: -.01em;
  text-align: left;
  cursor: pointer;
  transition: background var(--app-motion-fast) var(--app-ease), color var(--app-motion-fast) var(--app-ease);
}
.nav-row:hover { color: var(--app-text); background: color-mix(in srgb, var(--app-panel) 62%, transparent); }
.nav-row-major { margin-top: 10px; }
.nav-row:focus-visible, .settings-subnav-row:focus-visible { outline: 2px solid var(--app-accent); outline-offset: 1px; }
.nav-row.active {
  padding-left: 8px;
  border-left: 2px solid var(--app-accent);
  background: color-mix(in srgb, var(--app-accent-soft) 58%, transparent);
  color: var(--app-text);
  font-weight: 600;
}
.nav-row-icon { color: color-mix(in srgb, var(--app-accent) 82%, var(--app-text)); }
.nav-chevron { opacity: .58; transition: transform var(--app-motion-fast) var(--app-ease); }
.nav-chevron.open { transform: rotate(180deg); }
.settings-subnav {
  display: grid;
  gap: 2px;
  margin: 2px 4px 8px 18px;
  padding: 3px 0 3px 10px;
  border-left: 1px solid color-mix(in srgb, var(--app-accent) 35%, var(--app-border));
}
.settings-subnav-row {
  display: grid;
  grid-template-columns: 13px minmax(0, 1fr);
  align-items: center;
  gap: 7px;
  min-height: 29px;
  padding: 0 8px;
  overflow: hidden;
  border: 0;
  border-radius: var(--app-radius-sm);
  background: transparent;
  color: var(--app-muted);
  font: 500 11px var(--app-font);
  text-align: left;
  cursor: pointer;
}
.settings-subnav-row span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.settings-subnav-row:hover { color: var(--app-text); background: color-mix(in srgb, var(--app-elevated) 54%, transparent); }
.settings-subnav-row.active { color: var(--app-text); background: color-mix(in srgb, var(--app-accent-soft) 72%, transparent); font-weight: 650; }
.subnav-enter-active, .subnav-leave-active { transition: opacity var(--app-motion-fast) var(--app-ease), transform var(--app-motion-fast) var(--app-ease); }
.subnav-enter-from, .subnav-leave-to { opacity: 0; transform: translateY(-4px); }
@media (max-width: 760px) {
  .dialog-nav { width: 184px; padding: 10px 8px; }
}
</style>
