/**
 * Pins the Phase 90 Steam services oracle harness (90-01): the properties every golden family
 * relies on. An unscripted Rust channel must fail by name, a case must never share a path with
 * another, time must not move unless the case moves it, and compare mode must fail on a one-character
 * change (a hand edit of a golden or a change in the TypeScript).
 */
import { readFileSync, writeFileSync } from 'fs'
import { join } from 'path'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import {
  PINNED_NOW_MS,
  assertManifest,
  expectEmptyCasesToFail,
  normalisePaths,
  recordDelta,
  recordStep,
  retiredCases,
  seedSteamConfig,
  snapshotSteamConfig,
  syncManifest,
  withSteamSvcOracleProfile,
  writeOrCompareGolden
} from '../harness'

const sleep = (ms: number): Promise<void> =>
  new Promise((resolve) => setTimeout(resolve, ms))

describe('steam services oracle harness', () => {
  it('rejects an unscripted Rust channel by name, and records the attempt', async () => {
    await withSteamSvcOracleProfile(async (p) => {
      await expect(
        p.requestRustInvoke('steamsvc_unscripted_channel' as never, [] as never)
      ).rejects.toThrow('unscripted rust channel: steamsvc_unscripted_channel')
      await expect(
        p.requestRustInvoke(
          'keyring_get' as never,
          ['steam-refresh-token'] as never
        )
      ).rejects.toThrow('unscripted rust channel: keyring_get')
      const taken = p.takeRecorded()
      expect(taken.rust).toEqual([
        {
          channel: 'steamsvc_unscripted_channel',
          args: [],
          reject: 'unscripted rust channel: steamsvc_unscripted_channel',
          leg: 'main'
        }
      ])
      expect(taken.keyring).toEqual([
        {
          op: 'get',
          slot: 'steam-refresh-token',
          atMs: 0,
          reject: 'unscripted rust channel: keyring_get'
        }
      ])
    })
  })

  it('answers a scripted channel with the scripted reply and records both', async () => {
    await withSteamSvcOracleProfile(async (p) => {
      p.scriptRust('steamsvc_status', (args: unknown[]) => ({ echoed: args }))
      await expect(
        p.requestRustInvoke('steamsvc_status' as never, [{ a: 1 }] as never)
      ).resolves.toEqual({ echoed: [{ a: 1 }] })
      expect(p.takeRecorded('backfill').rust).toEqual([
        {
          channel: 'steamsvc_status',
          args: [{ a: 1 }],
          reply: { echoed: [{ a: 1 }] },
          leg: 'backfill'
        }
      ])
    })
  })

  it('records a keyring call with its slot, value and the pinned-clock time', async () => {
    await withSteamSvcOracleProfile(async (p) => {
      p.scriptRust('keyring_set', null)
      p.scriptRust('keyring_get', () => {
        throw new Error('keyring:timeout')
      })
      await p.requestRustInvoke(
        'keyring_set' as never,
        ['fake-refresh-token-0001', 'steam-refresh-token'] as never
      )
      p.advance(250)
      await expect(
        p.requestRustInvoke(
          'keyring_get' as never,
          ['steam-refresh-token'] as never
        )
      ).rejects.toThrow('keyring:timeout')
      expect(p.takeRecorded().keyring).toEqual([
        {
          op: 'set',
          slot: 'steam-refresh-token',
          value: 'fake-refresh-token-0001',
          atMs: 0,
          reply: null
        },
        {
          op: 'get',
          slot: 'steam-refresh-token',
          atMs: 250,
          reject: 'keyring:timeout'
        }
      ])
    })
  })

  it('never shares a path between two profiles', async () => {
    const roots: string[] = []
    const dataDirs: string[] = []
    for (let i = 0; i < 2; i++) {
      await withSteamSvcOracleProfile((p) => {
        roots.push(p.home)
        dataDirs.push(p.userData)
        // The seed lands inside the profile and nowhere else.
        seedSteamConfig(p, { isLoggedIn: true })
        expect(p.userData.startsWith(p.home)).toBe(true)
        expect(snapshotSteamConfig(p.userData)).not.toBeNull()
      })
    }
    expect(roots[0]).not.toBe(roots[1])
    expect(dataDirs[0]).not.toBe(dataDirs[1])
  })

  it('does not move the clock or the date unless the case moves them', async () => {
    await withSteamSvcOracleProfile(async (p) => {
      expect(p.clock.now()).toBe(PINNED_NOW_MS)
      expect(Date.now()).toBe(PINNED_NOW_MS)
      await sleep(25)
      expect(p.clock.now()).toBe(PINNED_NOW_MS)
      expect(Date.now()).toBe(PINNED_NOW_MS)
      expect(p.atMs()).toBe(0)
      p.advance(1000)
      expect(p.clock.now()).toBe(PINNED_NOW_MS + 1000)
      expect(Date.now()).toBe(PINNED_NOW_MS + 1000)
      expect(p.atMs()).toBe(1000)
    })
    // The date is real again once the profile is gone.
    expect(Date.now()).not.toBe(PINNED_NOW_MS)
  })

  it('injects the platform, macOS by default, and restores it', async () => {
    const environment = await import('backend/constants/environment')
    const hostMac = environment.isMac
    await withSteamSvcOracleProfile((p) => {
      expect(p).toBeDefined()
      expect(environment.isMac).toBe(true)
    })
    await withSteamSvcOracleProfile(
      () => {
        expect(environment.isMac).toBe(false)
        expect(environment.isLinux).toBe(true)
      },
      { platform: 'linux' }
    )
    expect(environment.isMac).toBe(hostMac)
  })

  it('closes a step in the contract key order with the config view and the time', async () => {
    await withSteamSvcOracleProfile((p) => {
      seedSteamConfig(p, { isLoggedIn: true })
      p.recordOutcome('noteSignedOut', 'steam')
      p.advance(5)
      const step = recordStep(p, 'probe', { a: 1 }, 'unknown')
      expect(Object.keys(step)).toEqual([
        'op',
        'input',
        'result',
        'rust',
        'keyring',
        'emits',
        'outcomes',
        'config',
        'atMs'
      ])
      expect(step.outcomes).toEqual([
        { call: 'noteSignedOut', args: ['steam'] }
      ])
      expect(step.atMs).toBe(5)
      expect(JSON.stringify(step.config)).toContain('isLoggedIn')
      // Nothing is left to leak into the next step.
      expect(recordStep(p, 'next', null, null).outcomes).toEqual([])
    })
  })

  it('replaces the profile root with <HOME> and nothing else', async () => {
    await withSteamSvcOracleProfile((p) => {
      const out = normalisePaths(
        { a: `${p.home}/x/y`, b: '/fake/steam' },
        p.home
      )
      expect(out).toEqual({ a: '<HOME>/x/y', b: '/fake/steam' })
    })
  })

  describe('goldens on disk', () => {
    let fake: ReturnType<typeof createFakeHomeProfile>
    let root: string
    beforeEach(() => {
      fake = createFakeHomeProfile({ prefix: 'gamelib-steamsvc-harness-' })
      root = join(fake.root, 'golden')
    })
    afterEach(() => fake.dispose())

    it('fails compare mode on a one-character change in the value', () => {
      writeOrCompareGolden('f', 'case-a', { text: 'abc' }, 'write', root)
      writeOrCompareGolden('f', 'case-a', { text: 'abc' }, 'compare', root)
      expect(() =>
        writeOrCompareGolden('f', 'case-a', { text: 'abd' }, 'compare', root)
      ).toThrow()
    })

    it('fails compare mode on a one-character hand edit of a recorded step', () => {
      writeOrCompareGolden(
        'f',
        'case-a',
        { steps: [{ op: 'read', result: { status: 'absent' } }] },
        'write',
        root
      )
      const file = join(root, 'f', 'case-a.json')
      writeFileSync(
        file,
        readFileSync(file, 'utf8').replace('absent', 'absenT')
      )
      expect(() =>
        writeOrCompareGolden(
          'f',
          'case-a',
          { steps: [{ op: 'read', result: { status: 'absent' } }] },
          'compare',
          root
        )
      ).toThrow()
    })

    it('fails compare mode when the golden is missing', () => {
      expect(() =>
        writeOrCompareGolden('f', 'case-b', {}, 'compare', root)
      ).toThrow(/golden is missing/)
    })

    it('refuses a case id that is not one plain name, or is reserved', () => {
      expect(() =>
        writeOrCompareGolden('f', '../escape', {}, 'write', root)
      ).toThrow(/not a plain name/)
      expect(() =>
        writeOrCompareGolden('f', 'MANIFEST', {}, 'write', root)
      ).toThrow(/reserved/)
    })

    it('holds the manifest to the case list, the floor and the folder', () => {
      for (const id of ['one', 'two']) {
        writeOrCompareGolden('f', id, { id }, 'write', root)
      }
      syncManifest('f', ['one', 'two'], 2, 'write', root)
      expect(assertManifest('f', ['one', 'two'], 2, 'compare', root)).toEqual({
        count: 2,
        floor: 2
      })
      // A case list that dropped a case no longer agrees with the manifest.
      expect(() => assertManifest('f', ['one'], 1, 'compare', root)).toThrow()
      // The floor the test carries cannot be lowered by editing the JSON alone.
      expect(() =>
        assertManifest('f', ['one', 'two'], 3, 'compare', root)
      ).toThrow()
      // A golden no case produces fails the folder check.
      writeOrCompareGolden('f', 'stray', {}, 'write', root)
      expect(() =>
        assertManifest('f', ['one', 'two'], 2, 'compare', root)
      ).toThrow()
      // A rewrite never lowers the committed floor and removes the stray golden.
      syncManifest('f', ['one', 'two'], 1, 'write', root)
      expect(assertManifest('f', ['one', 'two'], 2, 'compare', root)).toEqual({
        count: 2,
        floor: 2
      })
    })

    it('fails the floor guard on an empty case list', () => {
      expectEmptyCasesToFail('f', 1)
    })

    it('keeps the golden of a retired case and fails when it is gone', () => {
      writeOrCompareGolden('f', 'old', { id: 'old' }, 'write', root)
      expect(retiredCases('f', ['old'], 'compare', root).has('old')).toBe(true)
      expect(() => retiredCases('f', ['gone'], 'compare', root)).toThrow(
        /must keep its golden file/
      )
    })

    it('records a delta with a reason, sorted, and refuses an empty reason', () => {
      recordDelta('f', 'b', 'Rust sorts', root)
      recordDelta('f', 'a', 'Rust trims', root)
      expect(
        Object.keys(
          JSON.parse(readFileSync(join(root, 'f', 'deltas.json'), 'utf8'))
        )
      ).toEqual(['a', 'b'])
      expect(() => recordDelta('f', 'c', '  ', root)).toThrow(/needs a reason/)
    })
  })
})
