/**
 * 92-07 (D-05, D-18, T-92-30): the pure parts of `pnpm capture:gog -- --lifecycle`. Synthetic inputs only.
 */
import { mkdirSync, mkdtempSync, rmSync, symlinkSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import { readFileSync } from 'fs'
import {
  assertInsideProfile,
  parseLifecycleArgs,
  pickOlderBuild,
  pickSaveLocation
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
      steps: [
        'info',
        'builds',
        'install',
        'update',
        'repair',
        'launch',
        'uninstall',
        'interrupted',
        'save-sync'
      ]
    })
  })

  it('refuses a missing title and an unknown step', () => {
    expect(parseLifecycleArgs(['--lifecycle'])).toHaveProperty('error')
    expect(
      parseLifecycleArgs(['--lifecycle', '--title', '1', '--steps', 'nope'])
    ).toHaveProperty('error')
  })
})

describe('pickOlderBuild', () => {
  const build = (
    id: string,
    published: string,
    extra: Record<string, unknown> = {}
  ) => ({
    build_id: id,
    os: 'osx',
    branch: null,
    public: true,
    date_published: published,
    ...extra
  })

  it('returns the newest public default-branch build after the current one', () => {
    expect(
      pickOlderBuild(
        [
          build('3', '2023-03-15T10:29:38+0000'),
          build('2', '2018-12-10T13:53:43+0000'),
          build('1', '2018-11-20T09:06:02+0000')
        ],
        'osx'
      )
    ).toBe('2')
  })

  it('skips private builds, other branches and other systems', () => {
    expect(
      pickOlderBuild(
        [
          build('5', '2023-03-15T00:00:00+0000'),
          build('4', '2022-01-01T00:00:00+0000', { public: false }),
          build('3', '2021-01-01T00:00:00+0000', { branch: 'beta' }),
          build('2', '2020-01-01T00:00:00+0000', { os: 'windows' }),
          build('1', '2019-01-01T00:00:00+0000')
        ],
        'osx'
      )
    ).toBe('1')
  })

  it('returns undefined when there is a single eligible build', () => {
    expect(
      pickOlderBuild([build('1', '2019-01-01T00:00:00+0000')], 'osx')
    ).toBe(undefined)
    expect(
      pickOlderBuild(
        [
          build('2', '2020-01-01T00:00:00+0000'),
          build('1', '2019-01-01T00:00:00+0000', { public: false })
        ],
        'osx'
      )
    ).toBe(undefined)
    expect(pickOlderBuild([], 'osx')).toBe(undefined)
  })
})

describe('pickSaveLocation', () => {
  const config = (
    mac: object,
    windows: object
  ): Parameters<typeof pickSaveLocation>[0] => ({
    content: {
      MacOS: { cloudStorage: mac },
      Windows: { cloudStorage: windows }
    }
  })
  const enabled = (name: string) => ({
    enabled: true,
    locations: [
      { name, location: '<?DOCUMENTS?>/a' },
      { name: 'second', location: 'b' }
    ]
  })

  it('maps osx to MacOS and windows to Windows', () => {
    const both = config(enabled('mac-saves'), enabled('win-saves'))
    expect(pickSaveLocation(both, 'osx')).toBe('mac-saves')
    expect(pickSaveLocation(both, 'windows')).toBe('win-saves')
  })

  it('gives undefined when cloud storage is disabled, empty or the system is unknown', () => {
    expect(
      pickSaveLocation(
        config({ enabled: false, locations: [{ name: 'x' }] }, {}),
        'osx'
      )
    ).toBe(undefined)
    expect(
      pickSaveLocation(config({ enabled: true, locations: [] }, {}), 'osx')
    ).toBe(undefined)
    expect(pickSaveLocation({}, 'osx')).toBe(undefined)
    expect(pickSaveLocation(config(enabled('a'), enabled('b')), 'linux')).toBe(
      undefined
    )
  })
})

describe('the lifecycle arm only removes inside the profile', () => {
  it('has one rmSync, in a helper that asserts the path first', () => {
    const source = readFileSync(
      join(__dirname, '..', 'captureGogTranscripts.ts'),
      'utf8'
    )
    expect(source.match(/\brmSync\(/g)).toHaveLength(1)
    const helper = source.slice(source.indexOf('function removeInsideProfile'))
    expect(helper.indexOf('assertInsideProfile(')).toBeGreaterThan(-1)
    expect(helper.indexOf('assertInsideProfile(')).toBeLessThan(
      helper.indexOf('rmSync(')
    )
  })
})
