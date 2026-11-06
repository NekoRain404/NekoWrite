import { beforeEach, describe, expect, it, vi } from 'vitest'

const invoke = vi.fn()
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }))

import { vaultGitClient } from './vault-git-client'

/**
 * The command is declared `#[tauri::command(rename_all = "snake_case")]`, so the
 * argument names are `vault_root` and `action` — not `vaultRoot`. Passing the
 * camelCase spelling made every Git sync action fail before it reached Git,
 * which read as "the sync panel does nothing".
 */
describe('vaultGitClient', () => {
  beforeEach(() => invoke.mockReset().mockResolvedValue({
    initialized: true,
    branch: 'main',
    origin: 'git@example:notes.git',
    changes: '',
  }))

  it('addresses vault_root, the name the command declares', async () => {
    await vaultGitClient.run('/vault', { kind: 'status' })
    expect(invoke).toHaveBeenCalledWith('vault_git', {
      vault_root: '/vault',
      action: { kind: 'status' },
    })
  })

  it('carries each action unchanged', async () => {
    await vaultGitClient.run('/vault', { kind: 'commit', message: 'note' })
    expect(invoke).toHaveBeenLastCalledWith('vault_git', {
      vault_root: '/vault',
      action: { kind: 'commit', message: 'note' },
    })
  })
})
