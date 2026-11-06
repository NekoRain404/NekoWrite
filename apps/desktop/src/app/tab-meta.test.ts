/**
 * The titlebar's display projection: what a tab contributes to the bar.
 *
 * These are pure helpers over a path and a vault, so the cases can name both
 * separators and the empty/untitled shapes without mounting the shell.
 */
import { describe, expect, it } from 'vitest'
import { activeTabSubtitle, activeTabTitle, directorySegments } from './tab-meta'
import { t } from '../i18n'

describe('activeTabTitle', () => {
  it('uses the file name for a tab with a path', () => {
    expect(activeTabTitle({ path: '/vault/notes/alpha.md' })).toBe('alpha.md')
  })

  it('uses a backslash-separated file name unchanged by the separator', () => {
    expect(activeTabTitle({ path: 'C:\\vault\\notes\\alpha.md' })).toBe('alpha.md')
  })

  it('labels a tab with no path as untitled', () => {
    expect(activeTabTitle({ path: null })).toBe(t('tabs.untitled'))
  })

  it('falls back to the app title with no tab at all', () => {
    expect(activeTabTitle(null)).toBe(t('app.defaultTitle'))
  })
})

describe('activeTabSubtitle', () => {
  it('reports the directory relative to the vault', () => {
    expect(activeTabSubtitle({ path: '/vault/sub/deep/alpha.md' }, '/vault')).toBe('sub/deep')
  })

  it('reports an empty string at the vault root', () => {
    expect(activeTabSubtitle({ path: '/vault/alpha.md' }, '/vault')).toBe('')
  })

  it('handles a Windows-spelled path and vault', () => {
    expect(activeTabSubtitle({ path: 'C:\\vault\\sub\\alpha.md' }, 'C:\\vault')).toBe('sub')
  })

  it('keeps the full path when no vault is known', () => {
    // Without a vault there is no prefix to subtract; the caller still gets a
    // non-empty location rather than a silently dropped directory.
    expect(activeTabSubtitle({ path: '/vault/sub/alpha.md' }, null)).toBe(
      '/vault/sub/alpha.md',
    )
  })

  it('has no directory for an untitled tab', () => {
    expect(activeTabSubtitle({ path: null }, '/vault')).toBe('')
  })
})

describe('directorySegments', () => {
  it('splits a vault-relative directory into its folders', () => {
    expect(directorySegments('sub/deep')).toEqual(['sub', 'deep'])
  })

  it('drops the empty segments around a root or a doubled separator', () => {
    expect(directorySegments('')).toEqual([])
    expect(directorySegments('/sub//deep/')).toEqual(['sub', 'deep'])
  })

  it('treats backslashes as separators too', () => {
    expect(directorySegments('sub\\deep\\')).toEqual(['sub', 'deep'])
  })
})
