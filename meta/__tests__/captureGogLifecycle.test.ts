/**
 * 92-07 (D-05, D-18, T-92-30): the pure parts of `pnpm capture:gog -- --lifecycle`. Synthetic inputs only.
 */
import { mkdirSync, mkdtempSync, rmSync, symlinkSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import {
  assertInsideProfile,
  parseLifecycleArgs
} from '../captureGogTranscripts'

describe('assertInsideProfile', () => {
  let parent: string
  let root: string

  beforeEach(() => {
    parent = mkdtempSync(join(tmpdir(), 'gog-lifecycle-test-'))
    root = join(parent, 'profile')
    mkdirSync(root)
    mkdirSync(`${root}-x`)
  })

  afterEach(() => {
    rmSync(parent, { recursive: true, force: true })
  })

  it('accepts the root, a path under it, and one that does not exist yet', () => {
    mkdirSync(join(root, 'installs'))
    expect(() => assertInsideProfile(root, root)).not.toThrow()
    expect(() =>
      assertInsideProfile(join(root, 'installs'), root)
    ).not.toThrow()
    expect(() =>
      assertInsideProfile(join(root, 'installs', 'game', 'file'), root)
    ).not.toThrow()
  })

  it('refuses a prefix sibling with the fixed label', () => {
    expect(() => assertInsideProfile(`${root}-x`, root)).toThrow(
      'outside-profile'
    )
    expect(() => assertInsideProfile(join(`${root}-x`, 'a'), root)).toThrow(
      'outside-profile'
    )
  })

  it('refuses a .. escape with the fixed label', () => {
    expect(() =>
      assertInsideProfile(join(root, 'installs', '..', '..', 'elsewhere'), root)
    ).toThrow('outside-profile')
  })

  it('refuses a path that leaves the profile through a symlink', () => {
    symlinkSync(`${root}-x`, join(root, 'link'))
    expect(() => assertInsideProfile(join(root, 'link'), root)).toThrow(
      'outside-profile'
    )
    expect(() =>
      assertInsideProfile(join(root, 'link', 'deeper', 'file'), root)
    ).toThrow('outside-profile')
  })

  it('refuses a dangling symlink', () => {
    symlinkSync(join(parent, 'nowhere'), join(root, 'dangling'))
    expect(() => assertInsideProfile(join(root, 'dangling'), root)).toThrow(
      'outside-profile'
    )
  })
})

describe('parseLifecycleArgs', () => {
  it('reads the flags and defaults to every step', () => {
    expect(
      parseLifecycleArgs([
        '--lifecycle',
        '--title',
        '111',
        '--backup-title',
        '222',
        '--saves-title',
        'none',
        '--launch'
      ])
    ).toEqual({
      title: '111',
      backupTitle: '222',
      savesTitle: 'none',
      launch: true,
      steps: ['install']
    })
  })

  it('refuses a missing title and an unknown step', () => {
    expect(parseLifecycleArgs(['--lifecycle'])).toHaveProperty('error')
    expect(
      parseLifecycleArgs(['--lifecycle', '--title', '1', '--steps', 'nope'])
    ).toHaveProperty('error')
  })
})
