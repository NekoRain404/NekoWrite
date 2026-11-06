/**
 * E3, continued — the runtime report, the skills pages and the permission
 * prompt, in a real browser. The mounting harness and its fixtures live in
 * `support/agent-settings-harness.ts`; this file is only what each page must
 * show once it is on screen.
 */
import { expect, test } from '@playwright/test'
import { SECTIONS, calls, calledMethods, open, row } from './support/agent-settings-harness'

test.describe('what the runtime has actually been measured to do', () => {
  test('keeps "running" and "a model will answer" apart', async ({ page }) => {
    // The fixture is in the **page's** vocabulary, not the wire's — `open` hands it straight to the
    // client as an `AgentRuntimeReadout`, so the port's narrowing never runs and a fixture written
    // in the wire's shape fails in a way that looks like a missing element: `capabilities[].standing`
    // comes out `undefined`, and Vue omits an attribute whose binding is undefined, so the rows draw
    // and the `[data-standing]` locator finds none of them.
    //
    // The three fields that did move are the page's own, and each moved for a reason worth keeping
    // straight: `version` is `reportedVersion` (the registration's answer, which this host may not
    // have), `update.policy` is `updatePolicy`, and the flat `protocol` is a two-armed `handshake`
    // — because the protocol version is a fact of the handshake, and the handshake is per
    // incarnation, so a page that drew it unconditionally was drawing it when there was none.
    // `authorization` is gone: no ACP field carries an authorization state and this host never calls
    // `authenticate`, so it could only have asserted a fact nothing had stated. What replaced it is
    // the engine's own advertised `authMethods`, inside the handshake, drawn as a report.
    await open(page, 'runtime', {
      agentId: 'opencode',
      displayName: 'OpenCode',
      source: 'external',
      program: '/opt/nekowite/opencode',
      reportedVersion: '1.18.29',
      adapterId: 'opencode',
      process: 'ready',
      updatePolicy: 'reported-only',
      handshake: {
        status: 'read',
        protocolVersion: 1,
        agentName: 'OpenCode',
        agentVersion: '1.18.29',
        authMethods: [{ id: 'login', name: 'Log in' }],
      },
      // `host` is the page's third subject and it is **required** — `agent-runtime-ipc.ts:186` makes a
      // row without it a *rejection of the whole readout*, not a row whose member is missing, so a
      // fixture that omits it leaves the page with nothing to draw and every later locator fails with
      // "not found". That is the same trap the paragraph above describes from the other side, and it
      // caught this file on 2026-09-18 when the member was added: the fixture was right when it was
      // written and the page moved. The three values below are `capabilities.rs`'s `host_offer` for
      // these three features, read out of it rather than invented — a fixture that guessed would
      // assert a claim about the shipped command surface that is not true of it.
      capabilities: [
        { feature: 'slash-commands', declared: 'not-advertised', standing: 'advertised', detail: null, host: { status: 'control' } },
        { feature: 'audio-attachments', declared: 'not-advertised', standing: 'not-advertised', detail: 'not advertised by this engine', host: { status: 'nothing' } },
        { feature: 'session-config-options', declared: 'advertised', standing: 'unverified', detail: 'no session has been opened in this run', host: { status: 'command', command: 'agent_set_config_option' } },
      ],
    })

    await expect(row(page, '[data-test="runtime-program"]')).toContainText('/opt/nekowite/opencode')
    await expect(row(page, '[data-test="runtime-version"]')).toContainText('1.18.29')
    // §3.1.4: 进程就绪 is not 模型可用, and the page says it next to the states it could be confused with.
    await expect(row(page, '[data-test="runtime-process"]')).toContainText('Running')
    await expect(row(page, '[data-test="runtime-not-a-model"]')).toContainText('not a model')
    await expect(row(page, '[data-test="runtime-source"]')).toContainText('Your own installation')
    // §3.4.6: 未实测 is a third answer, not a synonym for "does not support it".
    const standings = await page.locator(`#${SECTIONS.runtime.host} [data-standing]`).allInnerTexts()
    expect(new Set(standings.map((line) => line.trim())).size).toBe(3)
    // The report's other half, on the rows where it disagrees with the finding: two of the three
    // fixture rows are disagreements and `audio-attachments` is not — so the count is the
    // comparison reaching the screen rather than the field rendering under every row.
    const host = `#${SECTIONS.runtime.host}`
    await expect(page.locator(`${host} [data-declaration]`)).toHaveCount(2)
    await expect(
      page.locator(`${host} [data-test="runtime-capability-session-config-options"] [data-declaration]`),
    ).toContainText('on file as advertising this feature')
    await expect(
      page.locator(`${host} [data-test="runtime-capability-audio-attachments"] [data-declaration]`),
    ).toHaveCount(0)
  })
})

test.describe('importing a skill', () => {
  const READOUT = {
    skills: [
      {
        name: 'demo',
        description: 'A demo skill.',
        directory: '/home/someone/skills/demo',
        scope: 'engine-global',
        scopeLabel: 'This app’s profile',
        owner: 'managed',
        conflicts: [],
        surface: { kind: 'offered' },
        disable: { kind: 'per-skill' },
      },
    ],
    disabled: [],
    preview: {
      name: 'demo',
      description: 'A demo skill.',
      files: [
        { path: 'SKILL.md', bytes: 120 },
        { path: 'scripts/run.sh', bytes: 64 },
      ],
      scripts: [{ path: 'scripts/run.sh', bytes: 64 }],
      totalBytes: 184,
    },
  }

  test('reads a folder first, names its scripts, and imports only on a second action', async ({ page }) => {
    await open(page, 'skills', READOUT)
    await row(page, '[data-test="skills-source"]').fill('/home/someone/incoming/demo')
    // `skills-preview` names two different things: the *button* that reads the folder, and the
    // *panel* it draws the answer into. Each locator below therefore says which one it means.
    // The button is what gets clicked; the panel is what the assertions are about.
    await row(page, 'button[data-test="skills-preview"]').click()

    await expect(row(page, 'div[data-test="skills-preview"]')).toBeVisible()
    await expect(row(page, '[data-test="skills-scripts"]')).toContainText('scripts/run.sh')
    // The sentence the acceptance turns on. The proof is R5's canary; this is the page saying it,
    // and the call record below is the page not having done anything else.
    await expect(row(page, '[data-test="skills-nothing-run"]')).toContainText('has been run')
    expect(await calledMethods(page)).toEqual(['read', 'preview'])

    await row(page, '[data-test="skills-confirm"]').click()
    // The trailing `read` is the page re-reading after a change, which is what every client here
    // promises and what the sibling test below asserts of a switch-off (`read`, `setEnabled`,
    // `read`). The claim this sequence makes is unchanged: an import, and nothing that could run
    // anything.
    await expect
      .poll(() => calledMethods(page))
      .toEqual(['read', 'preview', 'import', 'read'])
    // `import` was sent the path and "do not replace"; there is no argument that could run a script.
    // Named rather than taken as the last call, because the re-read above comes after it.
    const sent = (await calls(page)).filter((call) => call.method === 'import').at(-1)
    expect(sent?.args).toEqual(['/home/someone/incoming/demo', false])
  })

  test('opens the replace path only after the name was refused', async ({ page }) => {
    // §8.2: 覆盖必须确认并保留可恢复副本. The confirmation is a second control that only exists once
    // the first attempt has failed, so replacing can never be the default path through the form.
    await open(page, 'skills', {
      ...READOUT,
      importRefusal: { kind: 'name-taken', name: 'demo', directory: '/home/someone/skills/demo' },
      replaceResult: null,
    })
    await row(page, '[data-test="skills-source"]').fill('/home/someone/incoming/demo')
    await row(page, 'button[data-test="skills-preview"]').click()
    await expect(row(page, '[data-test="skills-replace"]')).toHaveCount(0)

    await row(page, '[data-test="skills-confirm"]').click()
    await expect(row(page, '[data-test="skills-preview-refusal"]')).toContainText('already installed')
    await expect(row(page, '[data-test="skills-replace-warning"]')).toContainText('recoverable')
    await row(page, '[data-test="skills-replace"]').click()
    await expect
      .poll(async () => (await calls(page)).filter((call) => call.method === 'import').map((call) => call.args[1]))
      .toEqual([false, true])
  })
})

test.describe('switching a skill off', () => {
  const ENTRY = {
    name: 'noisy',
    description: 'A skill.',
    directory: '/home/someone/profile/skills/noisy',
    scope: 'engine-global',
    scopeLabel: 'This app’s profile',
    owner: 'managed',
    conflicts: [],
    surface: { kind: 'offered' },
    // The scope's own fact, and not a decoration: `SkillEntryView.suppressedBy` is required, and
    // the page reads it to choose between "the engine skips this directory when {variable} is
    // set" and "this launch sets it". A fixture that leaves it out is not the shape a backend
    // hands over, and the page then takes the second sentence with nothing to put in it —
    // drawing a literal `{variable}` to the reader.
    suppressedBy: null,
    disable: { kind: 'per-skill' },
  }

  test('moves the skill out of what the engine finds, rather than hiding the row', async ({ page }) => {
    await open(page, 'skills', { skills: [ENTRY], disabled: [], preview: null })
    await expect(row(page, '[data-test="skill-row-noisy"]')).toBeVisible()

    await row(page, '[data-test="skill-disable-noisy"]').click()

    // The row is *gone from the found list* and *present in the switched-off list*: it was moved,
    // not hidden. A page that only hid it would fail the second assertion.
    await expect(row(page, '[data-test="skill-row-noisy"]')).toHaveCount(0)
    await expect(row(page, '[data-test="skill-off-noisy"]')).toBeVisible()
    await expect(row(page, '[data-test="skill-off-noisy"] [data-surface="disabled"]')).toContainText(
      'outside every directory',
    )
    // And the switch that put it there is not drawn on the switched-off row's own terms: the way
    // back is a separate control, so "off" is not a state a second click on the same button undoes.
    await expect(row(page, '[data-test="skill-enable-noisy"]')).toBeVisible()
    expect((await calls(page)).map((call) => call.method)).toEqual(['read', 'setEnabled', 'read'])
  })

  test('draws no control where the backend says there is no switch', async ({ page }) => {
    // §8.2: 不能仅隐藏 UI 项目而声称已禁用. Two of the three arms have nothing this app can throw,
    // so they draw the reason and no control — which is what there is to assert about them.
    await open(page, 'skills', {
      skills: [
        {
          ...ENTRY,
          name: 'borrowed',
          scope: 'claude-code',
          owner: 'foreign',
          disable: { kind: 'engine-switch', variable: 'OPENCODE_DISABLE_CLAUDE_CODE_SKILLS' },
        },
        {
          // The third arm of `DisableMechanism`: a directory whose contents nothing this host does
          // can switch off. It is a path the *engine's configuration* declares, which is what a
          // second engine's adapter could hand over and what this page's own backend does not
          // return today — the settings page's scope list has neither that arm nor a project's,
          // because a project needs a folder this dialog does not have. The page's arm is asserted
          // here all the same: it is what stands wherever a directory with no switch turns up.
          ...ENTRY,
          name: 'declared-one',
          scope: 'declared-0',
          owner: 'foreign',
          scopeLabel: 'Declared in the engine’s configuration',
          disable: { kind: 'none' },
        },
      ],
      disabled: [],
      preview: null,
    })

    await expect(row(page, '[data-test="skill-disable-borrowed"]')).toHaveCount(0)
    await expect(row(page, '[data-test="skill-disable-declared-one"]')).toHaveCount(0)
    const notes = page.locator('[data-test="skill-no-switch"]')
    await expect(notes.nth(0)).toContainText('OPENCODE_DISABLE_CLAUDE_CODE_SKILLS')
    await expect(notes.nth(1)).toContainText('would only hide the row')
    // Nothing was sent, because there was nothing to send.
    expect(await calledMethods(page)).toEqual(['read'])
  })

  test('reports a duplicate name as a conflict and names no winner', async ({ page }) => {
    await open(page, 'skills', {
      skills: [
        { ...ENTRY, conflicts: ['/home/someone/notes/.opencode/skills/noisy'] },
      ],
      disabled: [],
      preview: null,
    })
    const conflict = row(page, '[data-test="skill-conflict"]')
    await expect(conflict).toContainText('/home/someone/notes/.opencode/skills/noisy')
    // What was observed of the pinned engine is not a precedence, so the page nominates no winner
    // and gives the one next move that is true either way: remove one of them.
    await expect(conflict).toContainText('remove one')
  })
})

test.describe('what the skills page says instead of drawing a control', () => {
  test('gives every directory its own state, and never calls an unread one empty', async ({ page }) => {
    // One directory with a skill, one that is empty, and one this launch stopped the engine
    // reading. The three answers are different and each is drawn where it belongs: "no skills" is a
    // claim about contents, and a page that made it for a directory nothing is looking at would be
    // the flattering-direction claim §8.2 exists to prevent.
    await open(page, 'skills', {
      skills: [
        {
          name: 'demo',
          description: 'A demo skill.',
          directory: '/home/someone/profile/XDG_CONFIG_HOME/skills/demo',
          scope: 'engine-global',
          scopeLabel: 'This app’s profile',
          owner: 'managed',
          conflicts: [],
          surface: { kind: 'offered' },
          suppressedBy: null,
          disable: { kind: 'per-skill' },
        },
      ],
      disabled: [],
      // The default list has both compatible-tool directories suppressed, which is the launch
      // this app makes. `.agents` is turned back on here so that the three states are all on
      // screen at once: one directory with a skill, one the engine reads and finds nothing in, and
      // one it is not reading at all.
      scopes: [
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
          suppressedBy: null,
        },
      ],
    })

    await expect(row(page, '[data-test="skill-scope-engine-global"]')).toContainText(
      '/home/someone/profile/XDG_CONFIG_HOME/skills',
    )
    await expect(row(page, '[data-test="skill-row-demo"]')).toBeVisible()
    // A directory the engine reads and finds nothing in.
    await expect(row(page, '[data-test="skill-scope-empty-agents-directory"]')).toContainText(
      'no skills in this directory',
    )
    // And one it is not reading at all: the sentence is the scope's, and it names the switch —
    // never "no skills found", which would be a claim about a directory nobody looked at.
    await expect(row(page, '[data-test="skill-scope-unread-claude-code"]')).toContainText(
      'OPENCODE_DISABLE_EXTERNAL_SKILLS',
    )
    await expect(row(page, '[data-test="skill-scope-empty-claude-code"]')).toHaveCount(0)
  })

  test('states the project scope and the declared paths rather than drawing either', async ({ page }) => {
    // §5.2's 「不可用选项要说明原因」. Two directories this page cannot manage, both with the reason
    // the backend really has: a project needs a folder the dialog does not have, and `skills.paths`
    // lives in a document this page does not parse. Neither is drawn as a control, and there is no
    // `input`, `button` or `select` anywhere in the block that says so.
    await open(page, 'skills', { skills: [], disabled: [] })

    const project = row(page, '[data-test="skills-project-scope"]')
    await expect(project).toContainText('.opencode/skills')
    await expect(project).toContainText('which project')
    const declared = row(page, '[data-test="skills-declared-scope"]')
    await expect(declared).toContainText('skills.paths')
    const block = page.locator('[data-test="skills-unmanaged"]')
    expect(await block.locator('input, button, select, [role="switch"]').count()).toBe(0)
    expect(await calledMethods(page)).toEqual(['read'])
  })

  test('says why there is no import form when this profile has nowhere to install', async ({ page }) => {
    // A profile reusing the user's own installation: no directory in its scope list is this app's,
    // so the form would have exactly one outcome — a refusal. The sentence says what such a profile
    // would need instead.
    await open(page, 'skills', {
      skills: [],
      disabled: [],
      scopes: [
        {
          id: 'claude-code',
          label: 'Another tool’s directory (.claude)',
          root: '/home/someone/.claude/skills',
          suppressedBy: null,
        },
      ],
      importScope: null,
    })

    await expect(row(page, '[data-test="skills-no-import"]')).toContainText('nothing here to import into')
    await expect(row(page, '[data-test="skills-source"]')).toHaveCount(0)
    await expect(row(page, 'button[data-test="skills-preview"]')).toHaveCount(0)
  })
})

test.describe('what a permission prompt can and cannot promise', () => {
  test('shows the engine’s own options and refuses to claim isolation', async ({ page }) => {
    // `written` is the state this app reaches for a profile it manages, and the only one that
    // draws rules — the other two are profiles where this app wrote nothing, and the page says so
    // rather than showing rules the engine was never given.
    await open(page, 'permission', {
      state: 'written',
      rules: [
        {
          tool: 'edit',
          action: 'ask',
          origin: { kind: 'host', variable: null, path: '/profiles/default/XDG_CONFIG_HOME/opencode/opencode.json' },
        },
        {
          tool: 'bash',
          action: 'ask',
          origin: { kind: 'host', variable: null, path: '/profiles/default/XDG_CONFIG_HOME/opencode/opencode.json' },
        },
      ],
      // Empty, and it is the honest value: the offered options arrive with a request, and this
      // page is read with no session running.
      optionKinds: [],
      limits: ['not-a-sandbox', 'no-isolation', 'stale-requests', 'no-silent-approval'],
      // An empty persistent store cannot establish absence of temporary ACP grants.
      grants: { kind: 'listed', grants: [] },
    })

    await expect(row(page, '[data-test="permission-state"]')).toContainText('not a report of the running process’s effective permissions')
    await expect(row(page, '[data-test="permission-rule-edit"]')).toContainText('ask')
    // §6.3: the options come from the engine, and this app adds none of its own.
    await expect(row(page, '[data-test="permission-no-invention"]')).toContainText('no option of its own')
    // §6.3's closing paragraph, on screen: an unbuilt sandbox must not be displayed as one.
    await expect(row(page, '[data-test="permission-limit-not-a-sandbox"]')).toContainText('not a sandbox')
    await expect(row(page, '[data-test="permission-limit-no-isolation"]')).toContainText('nothing here is isolated')
    // Only listed persistent rows can be revoked through this page.
    await expect(row(page, '[data-test="grants-empty"]')).toContainText('no saved permission rules')
    await expect(row(page, '[data-test="grants-empty"]')).toContainText('does not mean there are no active temporary grants')
    expect(await page.locator(`#${SECTIONS.permission.host} button`).count()).toBe(0)
  })

  test('never draws "cannot ask" as "you have granted nothing"', async ({ page }) => {
    // The two arms that are not a list. Either one rendered as an empty list would be this page
    // claiming consent it never established, which is the defect this surface exists to remove.
    await open(page, 'permission', {
      state: 'written',
      rules: [],
      optionKinds: [],
      limits: ['not-a-sandbox'],
      grants: { kind: 'unsupported' },
    })
    await expect(row(page, '[data-test="grants-unsupported"]')).toContainText('does not report the permissions')
    await expect(page.locator('[data-test="grants-empty"]')).toHaveCount(0)

    await open(page, 'permission', {
      state: 'written',
      rules: [],
      optionKinds: [],
      limits: ['not-a-sandbox'],
      grants: { kind: 'not-running' },
    })
    await expect(row(page, '[data-test="grants-not-running"]')).toContainText('No agent is running')
    await expect(page.locator('[data-test="grants-empty"]')).toHaveCount(0)
  })

  test('revokes one grant and shows what the engine holds afterwards', async ({ page }) => {
    await open(page, 'permission', {
      state: 'written',
      rules: [],
      optionKinds: [],
      limits: ['not-a-sandbox'],
      grants: {
        kind: 'listed',
        grants: [
          { id: 'psv_1', projectId: 'global', action: 'edit', resource: '*' },
          { id: 'psv_2', projectId: 'global', action: 'bash', resource: '*' },
        ],
      },
    })

    await expect(row(page, '[data-test="grant-psv_1"]')).toContainText('edit')
    await expect(row(page, '[data-test="grant-psv_1"]')).toContainText('global')
    await page.click('[data-test="grant-revoke-psv_1"]')

    // The list is the engine's own answer after the removal, not this page's edit of a copy.
    await expect(page.locator('[data-test="grant-psv_1"]')).toHaveCount(0)
    await expect(row(page, '[data-test="grant-psv_2"]')).toContainText('bash')
    const calls = await page.evaluate(() => window.__agentSettings?.calls ?? [])
    expect(calls.some((call) => call.method === 'revoke' && call.args[0] === 'psv_1')).toBe(true)
  })
})
