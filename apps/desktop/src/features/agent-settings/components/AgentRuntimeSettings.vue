<script lang="ts">
/**
 * The compatibility surface for this section's copy: the shape and the builder that reads the
 * catalogue now live in `agent-runtime-labels.ts`, and the type is re-exported here.
 *
 * The re-export is not decoration. The specifier callers already name is *this file* —
 * `features/agent-settings/index.ts` exports `AgentRuntimeLabels` from
 * `./components/AgentRuntimeSettings.vue` — and an SFC's named type exports are what such a specifier
 * resolves against. A split keeps the old path working; moving the definition is a change to where
 * the copy lives, while moving the name a caller imports would be a change to the caller.
 */
export type { AgentRuntimeLabels } from './agent-runtime-labels'
</script>

<script setup lang="ts">
/**
 * The runtime section — §3.1.4, and §3.4.6's list of limitations.
 *
 * ## What this page is allowed to draw, and where that changed
 *
 * §3.1.4 asks for 「当前版本、来源、实际路径、协议状态、更新状态」 and forbids the one substitution that reads
 * as a lie — 「不把"进程就绪"显示为"模型可用"」. The first version of this page declared eleven fields and
 * six of them had an answer; the other five were drawn empty, and every one of those was a field
 * asserting a fact the backend had never stated. Two of them were worse than empty: `protocol` drew
 * `{version: null, negotiated: false}` — 「Not negotiated in this runtime」 — while the rail beside the
 * dialog could be running a negotiated session, and `authorization` offered three arms, none of
 * which any ACP field carries.
 *
 * So the shape follows the answer, the way the composer's config row follows what a session
 * reports: **the registry's facts are always drawn, the handshake's facts are drawn when there is a
 * handshake, and when there is not, the backend's own sentence says why.** That is §3.2's
 * 「页面应被告知」 taken literally — this page composes no reason of its own, including the reason
 * there is nothing to show.
 *
 * ## The two lines that carry the design
 *
 *  - **A running process is not an available model.** {@link AgentRuntimeLabels.notAModel} is drawn
 *    whenever the process is up, and it needs no data at all: it is the sentence §3.1.4 asks for.
 *    The engine's own P0 report is the finding from the other side — a session opens with no
 *    credentials, and the failure only arrives at the first prompt. Which is also why no
 *    "authorization state" is drawn here: nothing in this app can be in one.
 *  - **Unverified is not "unsupported".** {@link CapabilityStanding} has three arms because
 *    `adapters::Capability` has three, and T3a's comment is the reason: the third state exists so
 *    that "we have not measured this engine" cannot be mistaken for either of the other two. A page
 *    that folded `unverified` into `not-advertised` would tell a user an engine cannot do something
 *    nobody has established.
 *
 * ## The capability report has two halves, and they are two claims
 *
 * `declared` is what this build has on file about the engine version it was measured against.
 * `finding` is what *this* runtime reported — the handshake's answer, or that nothing has been
 * negotiated. They answer different questions, and §3.4 rules that the first is a start-time hint
 * and never the answer: an engine in front of the user is what the page is about.
 *
 * So the finding is drawn for every row, and the file is drawn as its own sentence **on the rows
 * where the two disagree** ({@link declarationNote}). That is where the file carries something the
 * finding does not — the version this build measured is not the one running, or the feature is one
 * no session has answered for — and it is also why the field is on the wire at all: a page that
 * showed only the finding would be hiding that the pinned version was measured to differ. On the
 * rows where both halves agree there is one answer, and a second line under it would be noise.
 *
 * ## What this page does not do
 *
 * There is nothing to press. Every fact arrives from the backend and none of it is this page's to
 * change: starting and stopping the runtime is the panel's, and replacing a version is T14's. The
 * one list that is *about* actions — the engine's advertised authentication methods — is drawn as
 * the engine's own report with the sentence saying this app does not act on it, because a page in
 * this tree may not draw a control whose press does nothing (§7.2), and a list of ways to log in on
 * a page that cannot log in is that defect in a quieter form.
 */
import { computed, onMounted, ref, watch } from 'vue'

import { runtimeLabels, type AgentRuntimeLabels } from './agent-runtime-labels'

/** What one measured capability's line says. The three arms are the backend's, not a summary. */
export type CapabilityStanding = 'advertised' | 'not-advertised' | 'unverified'

/**
 * What this build has on file about the engine version it was measured against.
 *
 * The same three words as {@link CapabilityStanding} and a separate type on purpose. The wire
 * spells both halves with one vocabulary — `adapters::Capability` and `capabilities::Finding` were
 * given the same arms deliberately — but they are claims about two different things: one about the
 * version this build was measured against, the other about the engine this runtime is talking to.
 * One type for both would make the page's comparison of them a comparison of a value with itself,
 * which is exactly the collapse the report exists to prevent.
 */
export type DeclaredCapability = 'advertised' | 'not-advertised' | 'unverified'

/** One feature, its three claims, and what has been measured about it. */
export interface RuntimeCapabilityRow {
  /** The backend's own name for the feature. Data, shown as written. */
  feature: string
  /**
   * What this build has on file. A start-time hint rather than the answer, drawn only where it
   * disagrees with {@link RuntimeCapabilityRow.standing} — see {@link declarationNote}.
   */
  declared: DeclaredCapability
  /** What this runtime reported. */
  standing: CapabilityStanding
  /** The engine's or the runtime's own words, when there are any. */
  detail: string | null
  /**
   * What this app does about the feature — the wire's third subject, arm for arm.
   *
   * Neither of the two above is a statement about the program the reader is holding, and that gap
   * is what this member closes: `standing: 'advertised'` on `session-fork` is true of the engine
   * and reads as 「you can fork」, which nothing in this build can. Drawn only where that reading
   * would be wrong — see {@link hostNote}.
   */
  host: RuntimeCapabilityOffer
}

/**
 * What this app offers for one feature — `capabilities::HostOffer`, arm for arm.
 *
 * Three arms rather than a boolean, because "this app can do it" is worth saying *how*, and the two
 * ways are not the same: a `command` is a call the window makes, a `control` is an affordance the
 * agent panel draws from this same report. What the page does with them is narrower than what the
 * wire carries — only `nothing` draws a sentence — and the distinction is kept anyway, because the
 * arm a reader checks (`command`) is the one that has to name something.
 */
export type RuntimeCapabilityOffer =
  | { readonly status: 'command'; readonly command: string }
  | { readonly status: 'control' }
  | { readonly status: 'nothing' }

/**
 * One authentication method the engine advertised.
 *
 * Data, rendered as written. `id` is what the protocol calls it — the value `authenticate` would
 * take — and `name` is what the engine calls it for a reader; both are the engine's, and this app
 * has no call that would use either.
 */
export interface RuntimeAuthMethod {
  id: string
  name: string
}

/**
 * Which of the two states this host is in when nothing has been negotiated.
 *
 * Two ids, and the page renders one sentence per id from its own catalogue — the same split
 * `RegistryRefusal` makes between the backend's `kind` and the sentence a user reads. What the
 * *host* owns is the classification: these are two states of its own lifecycle, and the page could
 * not tell them apart if it tried, because a running engine before its first session reads `ready`
 * exactly like one that has negotiated.
 */
export type RuntimeHandshakeAbsent = 'no-engine' | 'not-yet'

/**
 * What the handshake said, or why there is none — the backend's union, arm for arm.
 *
 * A tagged union rather than an optional group, so "nothing has been negotiated" cannot be
 * confused with "the fields were missing": the second is a shape this window refuses to read, and
 * the first is a state with a reason attached.
 */
export type RuntimeHandshakeState =
  | {
      status: 'read'
      /** The version the engine answered `initialize` with. */
      protocolVersion: number
      /** `agentInfo.name`, when the engine sent one. Optional on the wire. */
      agentName: string | null
      agentVersion: string | null
      authMethods: RuntimeAuthMethod[]
    }
  | { status: 'not-read'; reason: RuntimeHandshakeAbsent }

/**
 * The runtime as the settings page reads it.
 *
 * Every member here is one the backend answered with, and the ones nothing can answer are **absent**
 * rather than present-and-empty. The old readout declared four of those and drew them all: an
 * `authorization` state (no ACP field carries one, and this host never calls `authenticate`), a
 * `protocol` group that was `null` until a session existed (the handshake is per incarnation and
 * nothing read it), two process arms no read can be taken in, and an "update available" flag
 * (`update.rs` owns the gate a candidate must pass and not the network question of which release to
 * ask about). Each is now either answered here or said in the backend's own words — see
 * `commands/agent_runtime.rs` for the four decisions.
 */
export interface AgentRuntimeReadout {
  agentId: string
  displayName: string
  /** The one provenance this build has: a program the user installed. */
  source: 'external'
  /** The absolute path the process was or would be started from. */
  program: string
  /** What the program reported about itself. `null` until something asked it. */
  reportedVersion: string | null
  adapterId: string
  /** `stopped` or `ready` — the two this host can report. */
  process: 'stopped' | 'ready'
  /** Who may replace the program. Not "an update exists"; with no bundled engine this is always
   *  the report-only answer. */
  updatePolicy: 'reported-only'
  handshake: RuntimeHandshakeState
  /** One row per feature, or empty when `handshake` is `not-read` — which says why. */
  capabilities: RuntimeCapabilityRow[]
}

/** The backend, chosen at the composition site. */
export interface AgentRuntimeClient {
  read(): Promise<AgentRuntimeReadout>
}

const props = defineProps<{
  client: AgentRuntimeClient
  labels?: AgentRuntimeLabels
  /**
   * What the settings section knows about the registry, as one of three states.
   *
   * Absent (a direct mount) reads the runtime immediately, as before. `loading` waits for the
   * registry; `ready` reads; `empty` is the empty-registry / no-default-engine state. The backend's
   * runtime read *rejects* in that last state — it refuses to answer about a default that does not
   * exist — and drawing that rejection as "could not read, retry" would send the user to retry a
   * call that cannot succeed until they register a program. The page draws the actionable state
   * instead. A string union rather than a boolean because an absent Vue boolean prop casts to
   * `false`, which would make "not asked yet" indistinguishable from "there is no engine".
   */
  engineState?: 'loading' | 'empty' | 'ready'
}>()
const emit = defineEmits<{ 'open-registry': [] }>()

const labels = computed<AgentRuntimeLabels>(() => props.labels ?? runtimeLabels())

/**
 * One capability's sentence. A function rather than an inline ternary in the template, so the three
 * arms are three arms here and a fourth standing added to the backend fails to typecheck at
 * {@link CapabilityStanding} rather than falling into whichever branch happened to be last.
 */
function standingText(standing: CapabilityStanding): string {
  switch (standing) {
    case 'advertised':
      return labels.value.capabilities.advertised
    case 'not-advertised':
      return labels.value.capabilities.notAdvertised
    case 'unverified':
      return labels.value.capabilities.unverified
  }
}

/**
 * The file's claim, drawn only where it says something the finding does not.
 *
 * `null` means the two halves agree, and agreeing is the common case: on the engine this build was
 * measured against, the declaration and the handshake line up for every feature the handshake
 * answers. The rows that do not agree are the ones carrying information the page would otherwise
 * hide — the file was measured on a version this process is not, or nothing has been measured here
 * at all — and drawing the file under *every* row would make a page about this engine half a page
 * about a catalogue entry, which is the reading `declared` is a hint against.
 *
 * The two arms are compared as two types rather than as one vocabulary, and the guard that keeps
 * that honest is the labels index below: a fourth arm added to either union is `TS7053` at
 * `declaredClaim[row.declared]` / `findingClaim[row.standing]` (measured by adding one), rather than
 * a row that draws whichever branch happened to be last.
 */
function declarationNote(row: RuntimeCapabilityRow): string | null {
  if (row.declared === row.standing) return null
  return labels.value.capabilities.declaredDisagrees({
    declared: labels.value.capabilities.declaredClaim[row.declared],
    finding: labels.value.capabilities.findingClaim[row.standing],
  })
}

const readout = ref<AgentRuntimeReadout | null>(null)
const state = ref<'loading' | 'ready' | 'unreadable'>('loading')

/**
 * This app's own half, drawn only where the row would otherwise mislead — the rule
 * {@link declarationNote} follows, for the same reason.
 *
 * `null` on every row where the app can act, which is nine of the eleven. The two it is drawn on
 * are the case the member exists for: the engine reported the feature and nothing in this build can
 * ask it for the thing it just said it can do. Both conditions are required, and the pair is the
 * whole point — 「advertised」 alone is a fact about the engine and belongs to
 * {@link standingText}, while 「nothing here」 alone is the ordinary state of a feature the engine
 * said no to (`audio-attachments` today), where the finding is already the whole answer and a
 * second sentence would read as a qualification of it.
 *
 * Nothing is derived: `host` is the backend's, and this function chooses *where* to draw it, the
 * way `declarationNote` chooses where to draw the file's line.
 */
function hostNote(row: RuntimeCapabilityRow): string | null {
  if (row.standing !== 'advertised' || row.host.status !== 'nothing') return null
  return labels.value.capabilities.hostNothing
}

/**
 * The rows as drawn: each with the finding's own line, this app's line where it has one, and the
 * file's `note` where the two other halves disagree.
 *
 * `note` rather than `declared`, because it holds the *sentence* while `row.declared` holds the arm
 * — two names one letter apart, on one line of the template, is the kind of pair a reader would
 * take for the same value.
 */
const capabilityRows = computed<
  readonly { row: RuntimeCapabilityRow; note: string | null; host: string | null }[]
>(() =>
  (readout.value?.capabilities ?? []).map((row) => ({
    row,
    note: declarationNote(row),
    host: hostNote(row),
  })),
)

async function load(): Promise<void> {
  state.value = 'loading'
  try {
    readout.value = await props.client.read()
    state.value = 'ready'
  } catch {
    // A rejection is the call not completing, which is a different thing from a runtime that is
    // not up — that one arrives as data. Saying "not running" here would be a claim about the
    // engine made from a failed read of it.
    state.value = 'unreadable'
  }
}

onMounted(() => {
  if (props.engineState !== 'empty' && props.engineState !== 'loading') void load()
})
// The registry can arrive after this page mounted, and a registration made later is what turns
// this page from the actionable state into a runtime read.
watch(() => props.engineState, (value, previous) => {
  if (value === 'ready' && previous !== 'ready') void load()
})
</script>

<template>
  <section class="settings-section runtime">
    <span class="settings-label">{{ labels.section.title }}</span>
    <span class="settings-note">{{ labels.section.hint }}</span>

    <template v-if="engineState === 'empty'">
      <span class="settings-note is-warn" data-test="runtime-no-engine">
        {{ labels.noEngine.message }}
      </span>
      <button type="button" class="runtime-button" data-test="runtime-open-registry" @click="emit('open-registry')">
        {{ labels.noEngine.action }}
      </button>
    </template>

    <span v-else-if="state === 'loading'" class="settings-note" data-test="runtime-loading">
      {{ labels.loading }}
    </span>
    <template v-else-if="state === 'unreadable'">
      <span class="settings-note is-error" data-test="runtime-unreadable">{{ labels.unreadable }}</span>
      <button type="button" class="runtime-button" data-test="runtime-retry" @click="load">
        {{ labels.retry }}
      </button>
    </template>

    <dl v-else-if="readout" class="runtime-facts">
      <dt>{{ labels.facts.agent }}</dt>
      <dd data-test="runtime-agent">
        {{ readout.displayName || readout.agentId }} <code>{{ readout.agentId }}</code>
      </dd>
      <dt>{{ labels.facts.source }}</dt>
      <dd data-test="runtime-source">{{ labels.provenance[readout.source] }}</dd>
      <dt>{{ labels.facts.program }}</dt>
      <dd class="runtime-path" data-test="runtime-program">{{ readout.program }}</dd>
      <dt>{{ labels.facts.version }}</dt>
      <dd data-test="runtime-version">
        {{ readout.reportedVersion ?? labels.facts.versionUnknown }}
      </dd>
      <dt>{{ labels.facts.adapter }}</dt>
      <dd data-test="runtime-adapter">{{ readout.adapterId }}</dd>
    </dl>

    <template v-if="state === 'ready' && readout">
      <span class="settings-note" data-test="runtime-process">
        {{ labels.process.label }}: {{ labels.process[readout.process] }}
      </span>
      <!-- Drawn whenever the process is up, and it needs no data: the sentence exists to stop the
           line above it being read as "a model will answer". §3.1.4's own clause. -->
      <span
        v-if="readout.process === 'ready'"
        class="settings-note is-warn"
        data-test="runtime-not-a-model"
      >
        {{ labels.notAModel }}
      </span>

      <!-- The handshake's half, drawn only when there is a handshake to draw. The `v-else` is the
           whole point of the rebuild: one sentence from the backend stands in for the protocol
           line *and* the capability list, because the two are read off the same negotiation, and a
           page that drew either of them empty would be stating a fact nothing established. -->
      <template v-if="readout.handshake.status === 'read'">
        <span class="settings-note" data-test="runtime-protocol">
          {{ labels.protocol.label }}: {{ labels.protocol.negotiated }} — {{ labels.protocol.version }}
          {{ readout.handshake.protocolVersion }}
        </span>

        <!-- The engine's own words about itself, when it sent any. ACP makes `agentInfo` optional,
             so its absence is not a gap to explain — it is simply nothing to draw. -->
        <span
          v-if="readout.handshake.agentName !== null"
          class="settings-note"
          data-test="runtime-engine-report"
        >
          {{ labels.engineReport.label }}: {{ readout.handshake.agentName }}
          {{ readout.handshake.agentVersion ?? '' }}
        </span>

        <!-- The engine's advertised authentication methods: reported, never offered. The note below
             the list is not a caveat — it is what keeps a list of ways to log in from reading as a
             login this app can perform. -->
        <div class="runtime-authorization">
          <span class="settings-label">{{ labels.authorization.label }}</span>
          <ul
            v-if="readout.handshake.authMethods.length > 0"
            class="runtime-rows"
            data-test="runtime-auth-methods"
          >
            <li
              v-for="method in readout.handshake.authMethods"
              :key="method.id"
              class="runtime-row"
            >
              <span class="runtime-feature">{{ method.name }}</span>
              <span class="settings-note runtime-detail"><code>{{ method.id }}</code></span>
            </li>
          </ul>
          <span v-else class="settings-note" data-test="runtime-auth-none">
            {{ labels.authorization.none }}
          </span>
          <span class="settings-note" data-test="runtime-auth-not-acted-on">
            {{ labels.authorization.reportedNotUsed }}
          </span>
        </div>

        <div class="runtime-capabilities">
          <span class="settings-label">{{ labels.capabilities.title }}</span>
          <span class="settings-note">{{ labels.capabilities.hint }}</span>
          <!-- A report with no rows says so. The heading above is the report's frame and stands
               either way; a list drawn empty under it does not, because "no row" would then read
               as an answer — and the answer it reads as is "this engine can do nothing", which
               nobody gave. -->
          <span
            v-if="capabilityRows.length === 0"
            class="settings-note is-warn"
            data-test="runtime-capabilities-empty"
          >
            {{ labels.capabilities.empty }}
          </span>
          <ul
            v-else
            class="runtime-rows"
          >
            <li
              v-for="entry in capabilityRows"
              :key="entry.row.feature"
              class="runtime-row"
              :data-test="`runtime-capability-${entry.row.feature}`"
            >
              <span class="runtime-feature">{{ entry.row.feature }}</span>
              <span
                class="settings-note"
                :class="{ 'is-warn': entry.row.standing !== 'advertised' }"
                :data-standing="entry.row.standing"
              >
                {{ standingText(entry.row.standing) }}
              </span>
              <span v-if="entry.row.detail" class="settings-note runtime-detail">{{ entry.row.detail }}</span>
              <!-- This app's own half, and drawn as what it is: not a fourth finding. It is only
                   here on the rows the engine reported and this build cannot act on — see
                   `hostNote` — so its presence is the disclosure that the standing above it is
                   about the engine rather than about anything the reader can reach. -->
              <span
                v-if="entry.host !== null"
                class="settings-note is-warn runtime-host"
                :data-host="entry.row.host.status"
              >
                {{ entry.host }}
              </span>
              <!-- The report's other half, and drawn as what it is: what this build has *on file*
                   rather than what this engine reported. It is only here on the rows where the two
                   disagree — see `declarationNote` — so its presence is itself the disclosure
                   that the pinned version was measured to differ. -->
              <span
                v-if="entry.note !== null"
                class="settings-note runtime-declared"
                :data-declaration="entry.row.declared"
              >
                {{ entry.note }}
              </span>
            </li>
          </ul>
        </div>
      </template>
      <span v-else class="settings-note" data-test="runtime-not-negotiated">
        {{ labels.notNegotiated[readout.handshake.reason] }}
      </span>

      <span class="settings-note" data-test="runtime-update">
        {{ labels.update.reportedOnly }}
      </span>
    </template>
  </section>
</template>

<style scoped>
.settings-section { display: flex; flex-direction: column; gap: 8px; }
.settings-label { margin-top: 6px; font-size: 10px; font-weight: 600; letter-spacing: 0.04em; color: var(--app-muted); }
.settings-note { font-size: 11px; line-height: 1.5; color: var(--app-muted); }
.settings-note.is-warn { color: var(--app-warn); }
.settings-note.is-error { color: var(--app-danger); }
.runtime-facts { display: grid; grid-template-columns: auto 1fr; gap: 2px 10px; margin: 0; font-size: 12px; }
.runtime-facts dt { color: var(--app-muted); font-size: 11px; }
.runtime-facts dd { margin: 0; color: var(--app-text); }
.runtime-facts code { font-family: var(--app-mono-font); font-size: 11px; }
.runtime-path { font-family: var(--app-mono-font); font-size: 11px; overflow-wrap: anywhere; }
.runtime-authorization, .runtime-capabilities { display: flex; flex-direction: column; gap: 4px; padding-top: 8px; border-top: 1px solid var(--app-border); }
.runtime-rows { display: flex; flex-direction: column; gap: 4px; margin: 0; padding: 0; list-style: none; }
.runtime-row { display: flex; flex-direction: column; gap: 2px; padding: 6px 8px; border: 1px solid var(--app-border); border-radius: var(--app-radius-sm); background: var(--app-elevated); }
.runtime-feature { font-size: 12px; color: var(--app-text); }
.runtime-detail { overflow-wrap: anywhere; }
/* A second voice, not a reply: the rule is what keeps the file's line from reading as part of the
   sentence above it, which is the one thing it must never be mistaken for. */
.runtime-declared { padding-left: 8px; border-left: 2px solid var(--app-border); overflow-wrap: anywhere; }
.runtime-button { align-self: flex-start; font: inherit; font-size: 11px; padding: 4px 10px; border: 1px solid var(--app-border); border-radius: var(--app-radius-sm); background: var(--app-accent); color: var(--app-accent-contrast); cursor: pointer; }
</style>
