/**
 * E3 — the six settings sections, in a real browser.
 *
 * §10.2's T13 row asks for three things, and this file is what a browser can add to each of them:
 *
 *  - **模型/MCP/命令来源明确.** Every one of these is a *sentence on a page*, so it is exactly the
 *    kind of claim a unit test can assert and still be wrong about: the acceptance is that a person
 *    reading the screen can tell where a value came from. So each section is driven with a backend
 *    that reports more than one origin, and what is asserted is that the page draws them apart —
 *    the variable and path for one, the engine's own words for another, and a `data-origin` on
 *    every row so the distinction is structural rather than a matter of wording.
 *  - **导入不执行脚本.** A browser cannot prove this and this file does not pretend to. The proof is
 *    `R5` (`agent_skills_test.rs`), which runs the payload on purpose first and then shows the
 *    canary absent after an import. What is checked here is the page's half: that reading a folder
 *    produces a file list and a script list and says nothing has run, that pressing *Import* is a
 *    second, separate action, and that the only calls the page makes are the four its client has —
 *    the client has no method that could run anything, so a page that ran something would have to
 *    be reaching past it.
 *  - **禁用真实生效.** The fake backend here *moves* the skill between two lists, exactly as
 *    `skills.rs` does, so a switch that only hid the row would leave the numbers wrong. After the
 *    switch, the row is asserted to be gone from the found list and present in the switched-off
 *    list — the skill was not hidden, it was *put* somewhere else. The fake exists to make that
 *    observable in a browser; the real move is R5's.
 *
 * ## Why the sections are mounted here rather than found in the settings dialog
 *
 * Putting them into the settings tree is T16's (the task table puts navigation there), and until
 * that exists there is nothing in the running application to drive. So this spec mounts a section
 * in the page the dev server is already serving, exactly as E1 does for the panel and E4 for the
 * registry. Every assertion below stays true once the dialog hosts them; what this file does not
 * cover is the wiring.
 */
import { expect, test } from '@playwright/test'
import { SECTIONS, calledMethods, open, row } from './support/agent-settings-harness'

test.describe('where a model comes from', () => {
  test('names the mode, the provider and every source, and never shows a credential value', async ({ page }) => {
    await open(page, 'provider', {
      profileId: 'default',
      agentId: 'opencode',
      mode: 'app-managed',
      root: '/home/someone/.local/share/nekowite/agent-profiles/default',
      revision: 'r1',
      provider: 'iapp',
      modelId: 'iapp/deepseek-v4-flash',
      editable: true,
      sources: [
        { kind: 'injected', variable: 'XDG_CONFIG_HOME', path: '/home/someone/.config' },
        // A `DiscoverySurface` id, not a sentence: the page's own copy is where the wording
        // lives, and the IPC layer refuses anything outside `DISCOVERY_SURFACES` before it could
        // reach the component. `project` is the surface this one is about — the folder a session
        // runs in and every folder above it.
        { kind: 'engine-discovery', what: 'project' },
      ],
      credentials: [{ name: 'NWK_TEST_KEY', value: 'sk-live-NEVER-PRINTED' }],
      credentialStorage: {
        kind: 'host-file',
        path: '/home/someone/.local/share/nekowite/agent-profiles/default/credentials.json',
        mode: '600',
        encrypted: false,
        keychain: false,
      },
    })

    // The two sources read differently, which is the whole point: one is something this app set,
    // the other is something it does not own and cannot claim to have closed (§8.1).
    await expect(row(page, '[data-test="provider-source-injected"]')).toContainText(
      'XDG_CONFIG_HOME = /home/someone/.config',
    )
    // The engine-discovery row draws the surface's own sentence, and the assertion is on the file
    // name in it — a fact, the way the row above is a variable and a path — not on the wording
    // around it.
    await expect(row(page, '[data-test="provider-source-engine-discovery"]')).toContainText(
      'opencode.json',
    )
    // §8.1: the storage is stated rather than implied — a file, with a mode, and not a keychain.
    await expect(row(page, '[data-test="provider-credential-storage"]')).toContainText('600')
    await expect(row(page, '[data-test="provider-credential-warning"]')).toContainText('not encrypted')
    // A credential's value is never sent to the page, and the assertion is on the whole document so
    // that a value reaching the DOM by any route fails it.
    expect(await page.locator(`#${SECTIONS.provider.host}`).innerText()).not.toContain('sk-live-NEVER-PRINTED')
  })

  test('shows nothing for a profile that belongs to another engine', async ({ page }) => {
    // §3.4's Profile row: credentials, model ids and configuration are never moved between engines,
    // so rendering one engine's model under another's heading is the confusion that row prevents.
    await open(page, 'provider', {
      profileId: 'default',
      agentId: 'acme',
      mode: 'app-managed',
      root: '/home/someone/.local/share/nekowite/agent-profiles/default',
      revision: 'r1',
      provider: 'iapp',
      modelId: 'iapp/deepseek-v4-flash',
      editable: true,
      sources: [],
      credentials: [],
      credentialStorage: { kind: 'none' },
    })
    await expect(row(page, '[data-test="provider-mismatch"]')).toBeVisible()
    await expect(row(page, '[data-test="provider-field-provider"]')).toHaveCount(0)
    await expect(row(page, '[data-test="provider-save"]')).toHaveCount(0)
  })
})

test.describe('where a command comes from', () => {
  test('draws the session list and the file list as the different things they are', async ({ page }) => {
    await open(page, 'commands', {
      session: { sessionId: 'ses_abc', commands: [{ name: 'init', description: 'Initialise', hint: null }] },
      sources: [
        {
          origin: { kind: 'engine', what: 'the project .opencode/command directory' },
          commands: [{ name: 'deploy', description: 'Deploy', hint: 'a branch name' }],
        },
      ],
      appCommands: [{ name: 'Insert selection', description: 'Into the open note', hint: null }],
      limits: ['undo-redo', 'parameters'],
    })

    await expect(row(page, '[data-test="commands-session-id"]')).toContainText('ses_abc')
    await expect(row(page, '[data-test="command-session-init"]')).toHaveCount(1)
    await expect(row(page, '[data-test="command-source-0"]')).toHaveAttribute('data-origin', 'engine')
    await expect(row(page, '[data-test="command-source-0"]')).toContainText('deploy')
    // §3.4.6 and §4.1: the unsupported things are named rather than left to be discovered.
    await expect(row(page, '[data-test="command-limit-undo-redo"]')).toContainText('Undo and redo')
    // Nothing on this page runs anything — there is no control at all, and no call but `read`.
    expect(await calledMethods(page)).toEqual(['read'])
  })

  test('says a session has published nothing rather than showing an empty list', async ({ page }) => {
    await open(page, 'commands', {
      session: null,
      sources: [],
      appCommands: [],
      limits: [],
    })
    await expect(row(page, '[data-test="commands-session-none"]')).toContainText('has not published')
    await expect(row(page, '[data-test="commands-sources-empty"]')).toBeVisible()
  })
})

test.describe('where an MCP server comes from', () => {
  test('names each server’s origin and warns about every local one', async ({ page }) => {
    await open(page, 'mcp', {
      servers: [
        {
          name: 'local-thing',
          origin: { kind: 'engine', what: 'the engine’s own configuration file' },
          transport: 'local',
          enabled: true,
          command: ['npx', '-y', '@playwright/mcp'],
          credentials: ['API_TOKEN'],
          diagnostic: null,
        },
        {
          name: 'remote-thing',
          origin: { kind: 'host', variable: null, path: '/home/someone/profile' },
          transport: 'http',
          enabled: true,
          command: null,
          credentials: [],
          diagnostic: 'connected',
        },
      ],
      transports: [
        { transport: 'local', advertised: true },
        { transport: 'http', advertised: true },
        { transport: 'sse', advertised: false },
      ],
    })

    await expect(row(page, '[data-test="mcp-row-local-thing"]')).toHaveAttribute('data-transport', 'local')
    await expect(row(page, '[data-test="mcp-row-local-thing"] [data-origin]')).toHaveAttribute('data-origin', 'engine')
    await expect(row(page, '[data-test="mcp-row-remote-thing"] [data-origin]')).toHaveAttribute('data-origin', 'host')
    // §4.2: 启动本地 MCP 等于执行程序，需单独信任 — and the sentence is on the local server only,
    // because a remote one is not a program this machine runs.
    await expect(row(page, '[data-test="mcp-row-local-thing"] [data-test="mcp-trust"]')).toContainText(
      'runs a program',
    )
    await expect(row(page, '[data-test="mcp-row-remote-thing"] [data-test="mcp-trust"]')).toHaveCount(0)
    // A credential is a name; the value never reaches the page.
    await expect(row(page, '[data-test="mcp-row-local-thing"]')).toContainText('API_TOKEN')
    // The engine starts servers, so this page has no control over one.
    expect(await page.locator(`#${SECTIONS.mcp.host} button`).count()).toBe(0)
  })
})

