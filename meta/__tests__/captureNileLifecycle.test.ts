/**
 * 92.2-06 (D-05, D-18, T-92.2-13, T-92.2-14): the pure parts of `pnpm capture:nile -- --lifecycle`. Synthetic inputs
 * only: nothing here spawns nile or touches a real config.
 */
import { spawn, spawnSync } from 'child_process'
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { createFakeHomeProfile } from '../../src/backend/testUtils/fakeHomeProfile'
import { join } from 'path'
import {
  LIFECYCLE_STEPS,
  assertArgvInsideProfile,
  assertInsideProfile,
  diskSpaceRefusal,
  disposeLiveProfiles,
  liveProfile,
  liveProfileCount,
  parseCaptureTitle,
  parseLifecycleArgs,
  profilePids,
  reapProfileProcesses,
  runRecorded,
  writeOrRollBack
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

  it('accepts a named read-only executable outside the profile, and only that path', () => {
    const wine = join(parent, 'CrossOver', 'bin', 'wine')
    expect(() =>
      assertArgvInsideProfile(
        ['launch', '--wine', wine, '--wine-prefix', join(root, 'bottle')],
        root,
        [wine]
      )
    ).not.toThrow()
    expect(() =>
      assertArgvInsideProfile(
        ['launch', '--wine', wine, '--wine-prefix', join(parent, 'Bottles')],
        root,
        [wine]
      )
    ).toThrow('outside-profile')
    expect(() =>
      assertArgvInsideProfile(['launch', '--wine', wine], root)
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
  it('names the seven lifecycle steps in the order they run', () => {
    expect([...LIFECYCLE_STEPS]).toEqual([
      'install',
      'interrupted',
      'verify',
      'update',
      'import',
      'launch',
      'uninstall'
    ])
  })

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

// The two process suites below need these tools; a machine without them (Windows, a minimal container) reports skipped.
const hasProcessTools =
  process.platform !== 'win32' &&
  ['pgrep', 'ps', 'lsof', 'python3'].every(
    (tool) => spawnSync('/bin/sh', ['-c', `command -v ${tool}`]).status === 0
  )
const describeWithProcessTools = hasProcessTools ? describe : describe.skip

describeWithProcessTools(
  "reapProfileProcesses (the launch step's cleanup, scoped to the scratch profile)",
  () => {
    const alive = (pid: number): boolean => {
      try {
        process.kill(pid, 0)
        return true
      } catch {
        return false
      }
    }

    // Spawns two stand-ins, then scans with ps -E, pgrep -f and lsof and reaps with a 3 s grace: about 1.4 s alone, but
    // jest's default 5 s was exceeded under the full suite's parallel load (wave 6 gate, 2026-12-16).
    it('finds and ends a reparented process of the profile by environment and cwd, and leaves a bystander alone', async () => {
      const profile = createFakeHomeProfile({ prefix: 'nile-reap-test-' })
      const root = profile.root
      // A stand-in for the game: its own session (so a group signal to the runner never reaches it), HOME and cwd inside
      // the profile.
      const game = spawn('sleep', ['300'], {
        cwd: root,
        env: profile.childEnv(),
        detached: true,
        stdio: 'ignore'
      })
      // A bystander: the same binary, neither HOME nor cwd in the profile. The real environment is the point: this is the
      // process outside the profile that the reaper must leave alone, and `sleep` reads and writes nothing in it.
      const bystander = spawn('sleep', ['300'], {
        detached: true,
        stdio: 'ignore'
      })
      game.unref()
      bystander.unref()
      try {
        const gamePid = game.pid as number
        const bystanderPid = bystander.pid as number
        expect(profilePids(root)).toContain(gamePid)
        expect(profilePids(root)).not.toContain(bystanderPid)
        const reaped = await reapProfileProcesses(root, 3000)
        expect(reaped).toBeGreaterThanOrEqual(1)
        for (let waited = 0; waited < 2000 && alive(gamePid); waited += 100) {
          await new Promise((done) => setTimeout(done, 100))
        }
        expect(alive(gamePid)).toBe(false)
        expect(alive(bystanderPid)).toBe(true)
      } finally {
        for (const child of [game, bystander]) {
          try {
            process.kill(child.pid as number, 'SIGKILL')
          } catch {
            // Gone already.
          }
        }
        profile.dispose()
      }
    }, 30_000)
  }
)

describeWithProcessTools(
  'runRecorded in game mode (the launch step never waits for a game that holds its pipes)',
  () => {
    it('ends at the cap, records nothing after it, and reaps the escaped process by the profile', async () => {
      const profile = createFakeHomeProfile({ prefix: 'nile-game-test-' })
      try {
        // `sh` starts a child in a NEW session (as wine's servers and the game do: out of the run's process group,
        // holding its stdout and stderr) and keeps running itself. A `close`-based run would wait 300 s for it.
        const started = Date.now()
        const run = await runRecorded(
          [
            '-c',
            "echo before; python3 -c \"import subprocess; subprocess.Popen(['sleep', '300'], start_new_session=True)\"; sleep 300"
          ],
          profile.childEnv({ PATH: process.env.PATH ?? '' }),
          profile.root,
          { bin: '/bin/sh', timeoutMs: 1500, game: true }
        )
        expect(Date.now() - started).toBeLessThan(20_000)
        expect(run.chunks.map((chunk) => chunk.text).join('')).toBe('before\n')
        expect(profilePids(profile.root).length).toBeGreaterThanOrEqual(1)
        await reapProfileProcesses(profile.root, 3000)
        expect(profilePids(profile.root)).toEqual([])
      } finally {
        await reapProfileProcesses(profile.root, 1000)
        profile.dispose()
      }
    }, 40_000)
  }
)

describe('live profiles (WR-24: a SIGINT or SIGTERM disposes them, as the finally it skips would)', () => {
  it('registers a profile, unregisters it on its own dispose, and the signal path removes the rest with their copies', () => {
    const before = liveProfileCount()
    const kept = liveProfile('gamelib-nile-live-test-')
    const disposedEarly = liveProfile('gamelib-nile-live-test-')
    writeFileSync(join(kept.root, 'user.json'), '{"tokens": "<copy>"}')
    expect(liveProfileCount()).toBe(before + 2)

    disposedEarly.dispose()
    expect(liveProfileCount()).toBe(before + 1)
    expect(existsSync(disposedEarly.root)).toBe(false)

    disposeLiveProfiles()
    expect(liveProfileCount()).toBe(0)
    expect(existsSync(kept.root)).toBe(false)
  })
})

describe('writeOrRollBack (WR-25: a refused rescan leaves the tree as it was)', () => {
  let parent: string

  beforeEach(() => {
    parent = mkdtempSync(join(tmpdir(), 'nile-rollback-test-'))
  })

  afterEach(() => {
    rmSync(parent, { recursive: true, force: true })
  })

  it('removes a new case, restores an overwritten one and the manifest, and rethrows', () => {
    const fresh = join(parent, 'new-case')
    const old = join(parent, 'old-case')
    const manifest = join(parent, 'MANIFEST.json')
    mkdirSync(join(old, 'sub'), { recursive: true })
    writeFileSync(join(old, 'sub', 'chunks.json'), 'old chunks')
    writeFileSync(manifest, '{"count":1,"floor":1}')

    expect(() =>
      writeOrRollBack(
        [fresh, old, manifest],
        () => {
          mkdirSync(fresh)
          writeFileSync(join(fresh, 'meta.json'), 'leaky')
          writeFileSync(join(old, 'sub', 'chunks.json'), 'leaky')
          writeFileSync(join(old, 'extra.json'), 'leaky')
          writeFileSync(manifest, '{"count":2,"floor":2}')
        },
        () => {
          throw new Error('still holds an identity')
        }
      )
    ).toThrow('still holds an identity')

    expect(existsSync(fresh)).toBe(false)
    expect(existsSync(join(old, 'extra.json'))).toBe(false)
    expect(readFileSync(join(old, 'sub', 'chunks.json'), 'utf8')).toBe(
      'old chunks'
    )
    expect(readFileSync(manifest, 'utf8')).toBe('{"count":1,"floor":1}')
  })

  it('keeps what was written when the check passes', () => {
    const fresh = join(parent, 'new-case')
    writeOrRollBack(
      [fresh],
      () => {
        mkdirSync(fresh)
        writeFileSync(join(fresh, 'meta.json'), 'clean')
      },
      () => undefined
    )
    expect(readFileSync(join(fresh, 'meta.json'), 'utf8')).toBe('clean')
  })
})
