/**
 * 92.2-06 (D-05, D-18, T-92.2-13, T-92.2-14): the pure parts of `pnpm capture:nile -- --lifecycle`. Synthetic inputs
 * only: nothing here spawns nile or touches a real config.
 */
import { mkdirSync, mkdtempSync, rmSync, symlinkSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import {
  LIFECYCLE_STEPS,
  assertArgvInsideProfile,
  assertInsideProfile,
  diskSpaceRefusal,
  parseCaptureTitle,
  parseLifecycleArgs
} from '../captureNileTranscripts'

const TITLE = { appName: 'amzn1.adg.product.synthetic-1', launch: false }

describe('assertInsideProfile', () => {
  let parent: string
  let root: string

  beforeEach(() => {
    parent = mkdtempSync(join(tmpdir(), 'nile-lifecycle-test-'))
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

  it('refuses a path of the real Games folder without naming it', () => {
    expect(() =>
      assertInsideProfile(join(parent, 'Games', 'GameLib', 'Some Title'), root)
    ).toThrow('outside-profile')
  })
})

describe('assertArgvInsideProfile (the refusal lifecycleRun makes before any spawn)', () => {
  let parent: string
  let root: string

  beforeEach(() => {
    parent = mkdtempSync(join(tmpdir(), 'nile-lifecycle-argv-'))
    root = join(parent, 'profile')
    mkdirSync(root)
  })

  afterEach(() => {
    rmSync(parent, { recursive: true, force: true })
  })

  it('accepts an argv whose absolute arguments sit inside the profile', () => {
    expect(() =>
      assertArgvInsideProfile(
        ['install', '--base-path', join(root, 'installs'), TITLE.appName],
        root
      )
    ).not.toThrow()
  })

  it('refuses an absolute path argument outside the profile', () => {
    expect(() =>
      assertArgvInsideProfile(
        ['install', '--base-path', join(parent, 'Games'), TITLE.appName],
        root
      )
    ).toThrow('outside-profile')
    expect(() =>
      assertArgvInsideProfile(['verify', '--path', '/etc', TITLE.appName], root)
    ).toThrow('outside-profile')
  })

  it('refuses a --flag=/outside spelling', () => {
    expect(() =>
      assertArgvInsideProfile(['--wine-prefix=/tmp-elsewhere/x'], root)
    ).toThrow('outside-profile')
  })
})

describe('parseCaptureTitle', () => {
  it('reads an app id and the launch flag', () => {
    expect(
      parseCaptureTitle(JSON.stringify({ appName: 'amzn1.a-b', launch: true }))
    ).toEqual({ appName: 'amzn1.a-b', launch: true })
  })

  it('refuses a missing or flag-shaped id and a missing launch flag', () => {
    expect(parseCaptureTitle('{}')).toHaveProperty('error')
    expect(parseCaptureTitle('not json')).toHaveProperty('error')
    expect(
      parseCaptureTitle(JSON.stringify({ appName: '--help', launch: true }))
    ).toHaveProperty('error')
    expect(
      parseCaptureTitle(JSON.stringify({ appName: 'amzn1.a', launch: 'yes' }))
    ).toHaveProperty('error')
  })
})

describe('parseLifecycleArgs', () => {
  it('defaults to every step', () => {
    expect(parseLifecycleArgs(['--lifecycle'], TITLE)).toEqual({
      title: TITLE,
      steps: [...LIFECYCLE_STEPS]
    })
  })

  it('accepts the literal -- that pnpm passes through', () => {
    expect(parseLifecycleArgs(['--', '--lifecycle'], TITLE)).toEqual({
      title: TITLE,
      steps: [...LIFECYCLE_STEPS]
    })
  })

  it('reads --steps in lifecycle order', () => {
    expect(
      parseLifecycleArgs(
        ['--lifecycle', '--steps', [...LIFECYCLE_STEPS].reverse().join(',')],
        TITLE
      )
    ).toEqual({ title: TITLE, steps: [...LIFECYCLE_STEPS] })
  })

  it('refuses an unknown step', () => {
    expect(
      parseLifecycleArgs(['--lifecycle', '--steps', 'nope'], TITLE)
    ).toHaveProperty('error')
  })

  it('refuses any flag that could name a title or an install folder', () => {
    for (const flag of ['--title', '--path', '--base-path', '--app-name']) {
      expect(
        parseLifecycleArgs(['--lifecycle', flag, 'amzn1.other'], TITLE)
      ).toHaveProperty('error')
    }
    expect(
      parseLifecycleArgs(['--lifecycle', '/Users/someone/Games'], TITLE)
    ).toHaveProperty('error')
  })
})

describe('diskSpaceRefusal', () => {
  const GIB = 2 ** 30

  it('accepts a base with at least twice the download size', () => {
    expect(diskSpaceRefusal(6 * GIB, 3 * GIB)).toBeUndefined()
  })

  it('refuses a base with less than twice the download size, naming sizes only', () => {
    const refused = diskSpaceRefusal(5 * GIB, 3 * GIB)
    expect(refused).toContain('less than twice')
    expect(refused).toContain('5.0 GiB')
  })

  it('refuses an info that names no size', () => {
    expect(diskSpaceRefusal(100 * GIB, undefined)).toContain('download_size')
    expect(diskSpaceRefusal(100 * GIB, 0)).toContain('download_size')
  })
})
