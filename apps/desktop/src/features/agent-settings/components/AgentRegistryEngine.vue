<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import SelectMenu from '../../../components/SelectMenu.vue'
import { fillTemplate, planEngineSwitch, type AgentRegistryReadout, type RegistryRefusal } from '../services/agent-registry-policy'
import type { AgentRegistryLabels } from './agent-registry-labels'

const props = defineProps<{
  readout: AgentRegistryReadout | null
  profileId: string
  sessionAgentId: string | null
  canStartSession: boolean
  labels: AgentRegistryLabels
  refusalText: (refusal: RegistryRefusal | null) => string
}>()
const emit = defineEmits<{ 'new-session': [agentId: string] }>()
const selectedEngine = ref('')
const selectable = computed(() => props.readout?.entries.filter((entry) => entry.enabled) ?? [])
const hasEntries = computed(() => (props.readout?.entries.length ?? 0) > 0)
const engineOptions = computed(() => selectable.value.map((entry) => ({ value: entry.agentId, label: entry.displayName || entry.agentId })))
const nameOf = (agentId: string): string =>
  props.readout?.entries.find((entry) => entry.agentId === agentId)?.displayName || agentId
watch([selectable, () => props.sessionAgentId, () => props.readout?.defaultAgentId], () => {
  // The session's engine wins when there is one. Otherwise the registry's default is preferred; an
  // empty default is not an error — the first enabled registration is the answer, which is what a
  // registry with one engine always meant and what a user who has just registered one expects.
  const preferred = props.sessionAgentId || props.readout?.defaultAgentId || ''
  if (selectable.value.some((entry) => entry.agentId === selectedEngine.value)) return
  selectedEngine.value = selectable.value.some((entry) => entry.agentId === preferred)
    ? preferred : (selectable.value[0]?.agentId ?? '')
}, { immediate: true })
const enginePlan = computed(() => props.readout === null || selectedEngine.value === '' ? null :
  planEngineSwitch({ sessionAgentId: props.sessionAgentId, agentId: selectedEngine.value,
    profileId: props.profileId, readout: props.readout }))
const engineText = computed(() => {
  if (enginePlan.value === null) return ''
  if (enginePlan.value.kind === 'refused') return props.refusalText(enginePlan.value.refusal)
  const engine = nameOf(enginePlan.value.agentId)
  return enginePlan.value.kind === 'keep-session'
    ? fillTemplate(props.labels.engine.keeps, { engine }) : fillTemplate(props.labels.engine.creates, { engine })
})
</script>
<template>
  <div class="registry-engine">
    <span class="settings-label">{{ labels.engine.title }}</span>
    <span
      v-if="sessionAgentId !== null"
      class="settings-note registry-engine-current"
      data-test="registry-engine-current"
    >
      {{ fillTemplate(labels.engine.current, { engine: nameOf(sessionAgentId) }) }}
    </span>
    <!-- No session is a true statement only when there is an engine to open one on. With none
         registered, the page says the thing the user can act on instead of describing a session
         that could not exist. -->
    <span
      v-else-if="selectable.length === 0"
      class="settings-note is-warn"
      data-test="registry-engine-unregistered"
    >
      {{ hasEntries ? labels.engine.noEnabled : labels.engine.unregistered }}
    </span>
    <span
      v-else
      class="settings-note registry-engine-current"
      data-test="registry-engine-current"
    >
      {{ labels.engine.none }}
    </span>
    <span
      v-if="!canStartSession"
      class="settings-note"
      data-test="registry-engine-elsewhere"
    >{{ labels.engine.elsewhere }}</span>
    <template v-else-if="selectable.length > 0">
      <label class="settings-field">
        <span>{{ labels.engine.choose }}</span>
        <SelectMenu
          :model-value="selectedEngine"
          :options="engineOptions"
          class="registry-input"
          data-test="registry-engine-select"
          @update:model-value="selectedEngine = String($event)"
        />
      </label>
      <span class="settings-note registry-engine-plan">{{ engineText }}</span>
      <button
        v-if="enginePlan?.kind === 'new-session'"
        type="button"
        class="registry-button"
        data-test="registry-new-session"
        @click="emit('new-session', selectedEngine)"
      >
        {{ fillTemplate(labels.engine.start, { engine: nameOf(selectedEngine) }) }}
      </button>
    </template>
  </div>
</template>
<style scoped src="./agent-registry-settings.css"></style>
