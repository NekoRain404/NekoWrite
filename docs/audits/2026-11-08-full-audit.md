# Full audit, 2026-11-08

An end-to-end review of the 0.1.0-1 tree, run after the PDF export was moved
in-app. Eight read-only audits covered the export/PDF path, the note list and
its actions, settings and shortcuts, the editor, the ACP/AI runtime, the vault
and Git backend, i18n/a11y/startup cost, and the security boundaries. Findings
were reproduced before being fixed; the ones that were not fixed are listed at
the end with the reason.

The final gate on this HEAD: `verify` 6307 tests, `fmt`, `clippy` 109 (ceiling
110), the three source instruments, `scripts` 89 checks, harness 5, `build`,
Rust 1475 tests across 86 targets, Playwright 306 tests — all green.

## What changed

### PDF export and the note-card door

| Finding | Change | Evidence |
|---|---|---|
| Latin and CJK text both rendered blank in the PDF | Static font instances (Inter Latin, Noto Sans CJK TC subset) replace the variable WOFF2; `pdf-fonts.ts` splits each run by script; the CJK subset now covers GB2312 **and Big5**, so zh-Hant is no longer blank | `pdf-export.test.ts` / `pdf-html.test.ts` (17); Chromium and WebKit pixel checks; `note-menu-export-pdf.spec.ts` exports a traditional-only page and samples its canvas |
| The card menu still printed through the webview while Settings → Export used the in-app preview | The preview is mounted by the shell behind `stores/export-preview`, and the dialog reads the right-clicked note; the old print frame, embedded preview and their dead commands were removed | `AppDialogs.vue`, `use-pdf-preview-document.ts`, e2e above |
| A tab still holding its loading placeholder was exported as empty content | `NoteActionTab.loading` is skipped by `readTargetContent`; the file is read instead | `note-actions.test.ts` |
| The margin field showed an unclamped value while the PDF used the clamp; `Save` did not force `.pdf`/`.html`; a rejecting native dialog escaped as an unhandled rejection | Clamp at the setter, `forceExportExtension` on both paths, dialog calls inside the try | export tests |
| The e2e ink check counted transparent pixels as ink | Alpha is required, and the viewer exposes `data-status` | `note-menu-export-pdf.spec.ts` |

### Security

| Finding | Change | Evidence |
|---|---|---|
| MathLive's `\htmlClass`/`\htmlStyle`/`\cssId`/`\htmlData`/`\href` let a note write markup or an overlay into the editor; Callout children were rendered as live HTML | Commands are stripped before the view or math field sees them; Callout renders its MDX source as text | `atoms.test.ts`, `callout.test.ts` |
| The CSP had no `form-action`/`base-uri`; git ran repository-configured fsmonitor/credential/askpass programs | Both CSPs extended; `GIT_SAFETY_ARGS` overrides each program-bearing key | `vault_git.rs` test |
| `agent_config_document` could read `credentials.json`/`profile.json` by name | The IPC accepts only the engine's own configuration document (`.json` or `.jsonc`), in app-managed mode | `boundary.rs` |
| Skill import wrote into a directory the engine never scans, and a changed source could be imported without a matching preview | Scopes use `OPENCODE_CONFIG_DIR`; editing the source clears its preview | `agent_skills_ipc_test`, `AgentSkillsSettings` |
| Config creation bypassed the write lock; a stored API key could follow a half-matching endpoint pair to another host; a typed key was refused by the old key's binding | Creation uses `apply_claim`; every named endpoint must equal the one the key was saved for; the binding is skipped when a typed key is present | `agent_settings_ipc_test`, `ai_config_test` |

### Agent runtime

| Finding | Change | Evidence |
|---|---|---|
| App-managed profiles launched with the user's environment, so the permission rules written into the profile were never read | `launch_isolated` is used for app-managed profiles | `agent_registry_test` |
| A permission request landing between the two subscription snapshots was never shown, and the engine has no timeout | The snapshot's `permissions` are replayed, and count toward the replay window | `channel-lifecycle.test.ts` |
| The catalogue prefill was a bare `npx` without its package, so the form refused it and an absolute path would run `npx --acp` | Resolve the manager on PATH and put the package first | `agent_catalogue` tests |
| A self-exited engine left its tool/MCP children running; catalogue prefill kept a discovery adapter id it did not own | Signal the process group; clear `adapterId` on prefill | `acp_transport`, registry spec |
| ACP run usage never reached the token ledger | `run-finished` usage is recorded as provider `acp` | `agent-session.turn.test.ts` |

### Data, focus and editor

| Finding | Change | Evidence |
|---|---|---|
| The note list disappeared between 860 and 920 px with no way back | Removed the media query (the window minimum is 860) | e2e settings specs |
| Watcher arming failed into a console line only; Rebuild retried the subscription but not the watcher | The coordinator arms it, reports failure through `onFsWatch`, and re-arms from Rebuild | `vault-index.test.ts` |
| An incomplete directory walk pruned favorites/recents; a rename lost them | Pruning requires a complete walk; `migrateMovedPath` follows the move | `vault-index.test.ts`, `document-list.test.ts` |
| Focus could leave a dialog with Shift+Tab from its container; nested traps fought over Tab | The container counts as outside; only the top trap handles Tab | `use-focus-trap.test.ts` |
| A mode switch could drop the pane's pending keystrokes; split mirrors wiped the source undo stack | `switchMode` flushes the leaving pane; same-document mirrors keep history | `switch-mode.test.ts`, `SourcePane.test.ts` |
| Recording a shortcut closed settings on Esc; resetting a binding could create a duplicate; the editor's own chords could be taken | Recording claims the modal stack; reset removes the conflicting override; reserved editor chords are refused | shortcut/keybinding tests |
| The delete question lost focus; math/table dialogs ignored Escape | Focus moves to the confirm, Escape cancels; both dialogs close on Escape | `NoteListPanel.noteMenu.test.ts`, dialog tests |
| The model was one global key, so a provider switch sent the old model to the new endpoint; AI truncation reasons from Anthropic/Gemini were read as a finished answer; ghost completions were not counted | Per-provider model map with a first-model default; all dialect stop reasons; ghost usage recorded | settings/ai tests |

### i18n, startup and documentation

- `citation-js` (325 KB) left the startup graph; only the extension detector stays eager.
- The four translated overlays (zh-Hant, ja, ko, es) load on demand: the entry
  chunk fell from 1.48 MB to 1.24 MB (gzip 478 → 394 KB).
- Built-in template names follow the interface language; dates use the
  interface locale; zh-Hant was re-converted with OpenCC's Taiwan phrase table
  (資料夾/儲存/設定/預設/外掛).
- `docs/SECURITY.md`, `docs/test-plan.md` and `CHANGELOG.md` describe the in-app
  PDF path and the two frames that still ship.

## Left open, with reasons

- **ACP session modes** (`SessionModeState` / `CurrentModeUpdate`) are not
  surfaced: the view has `modeId` but no list of available modes and no
  `session/set_mode` command. This is a feature, not a regression; it needs a
  contract and a control.
- **CUPS' last hop** is still untestable here: the `lp` arguments and job-id
  parsing are tested, but no printer exists in the test environment.
- **Git operation timeout** can leave `.git/index.lock` after a SIGKILL.
  Removing a lock automatically risks deleting one held by another git process,
  so it is left for the user to clear.
- **Trash collision stamps** are `-<13 digits>`; a file whose own name ends in
  such a stamp can decode without it. Changing the format would break every
  entry written by this build, so it is deferred.
- **Skills import** takes a user-typed path. A compromised renderer could call
  the command for another directory; the skill validator still requires a
  proper `SKILL.md`, and binding it to a native folder picker is a UX change.
- **The startup entry chunk is 1.24 MB.** The locale split and citation split
  removed ~565 KB raw; what remains is the app's own code and the editor stack.
