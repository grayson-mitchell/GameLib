/**
 * Pins the Phase 89 Steam library oracle harness (89-01): the properties every golden family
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
  recordFiles,
  retiredCases,
  seedSteamLibraryState,
  snapshotSteamLibFiles,
  syncManifest,
  withSteamLibOracleProfile,
  writeOrCompareGolden
} from '../harness'

const sleep = (ms: number): Promise<void> =>
  new Promise((resolve) => setTimeout(resolve, ms))

describe('steam library oracle harness', () => {
  it('rejects an unscripted Rust channel by name, and records the attempt', async () => {
    await withSteamLibOracleProfile(async (p) => {
      await expect(
        p.deps.requestRustInvoke(
          'steampoll_unscripted_channel' as never,
          [] as never
        )
      ).rejects.toThrow('unscripted rust channel: steampoll_unscripted_channel')
      expect(p.takeRecorded().rust).toEqual([
        {
          channel: 'steampoll_unscripted_channel',
          args: [],
          reply: { unscripted: true }
        }
      ])
    })
  })

  it('answers a scripted channel with the scripted reply and records both', async () => {
    await withSteamLibOracleProfile(async (p) => {
      p.scriptRust('steampoll_status', (args: unknown[]) => ({ echoed: args }))
      await expect(
        p.deps.requestRustInvoke(
          'steampoll_status' as never,
          [{ a: 1 }] as never
        )
      ).resolves.toEqual({ echoed: [{ a: 1 }] })
      expect(p.takeRecorded().rust).toEqual([
        {
          channel: 'steampoll_status',
          args: [{ a: 1 }],
          reply: { echoed: [{ a: 1 }] }
        }
      ])
    })
  })

  it('never shares a path between two profiles', async () => {
    const roots: string[] = []
    const dataDirs: string[] = []
    for (let i = 0; i < 2; i++) {
      await withSteamLibOracleProfile((p) => {
        roots.push(p.home)
        dataDirs.push(p.userData)
        // The seed lands inside the profile and nowhere else.
        seedSteamLibraryState(p.deps, { library: [] })
        expect(p.userData.startsWith(p.home)).toBe(true)
        expect(snapshotSteamLibFiles(p.userData).steam_library).not.toBeNull()
      })
    }
    expect(roots[0]).not.toBe(roots[1])
    expect(dataDirs[0]).not.toBe(dataDirs[1])
  })

  it('does not move the clock or the date unless the case moves them', async () => {
    await withSteamLibOracleProfile(async (p) => {
      expect(p.clock.now()).toBe(PINNED_NOW_MS)
      expect(Date.now()).toBe(PINNED_NOW_MS)
      await sleep(25)
      expect(p.clock.now()).toBe(PINNED_NOW_MS)
      expect(Date.now()).toBe(PINNED_NOW_MS)
      p.clock.advance(1000)
      expect(p.clock.now()).toBe(PINNED_NOW_MS + 1000)
    })
    // The date is real again once the profile is gone.
    expect(Date.now()).not.toBe(PINNED_NOW_MS)
  })

  it('injects the platform, macOS by default, and restores it', async () => {
    const environment = await import('backend/constants/environment')
    const hostMac = environment.isMac
    await withSteamLibOracleProfile((p) => {
      expect(p).toBeDefined()
      expect(environment.isMac).toBe(true)
    })
    await withSteamLibOracleProfile(
      () => {
        expect(environment.isMac).toBe(false)
        expect(environment.isLinux).toBe(true)
      },
      { platform: 'linux' }
    )
    expect(environment.isMac).toBe(hostMac)
  })

  it('records the exact bytes of the store files a seed writes', async () => {
    await withSteamLibOracleProfile((p) => {
      seedSteamLibraryState(p.deps, {
        library: [],
        syncedAt: PINNED_NOW_MS
      })
      const text = snapshotSteamLibFiles(p.userData)
      expect(text.steam_metadata).toBeNull()
      // The shell's conf layout: tab-indented, with the version envelope.
      expect(text.steam_sync).toMatch(/^\{\n\t"syncedAt": /)
      const recorded = recordFiles(p.userData)
      expect(recorded.files.steam_metadata).toBeNull()
      expect(recorded.fileSha256.steam_sync).toMatch(/^[0-9a-f]{64}$/)
    })
  })

  it('digests a store file with the profile root rewritten to <HOME>, so the digest does not move per run', async () => {
    const digests: (string | null)[] = []
    for (let i = 0; i < 2; i++) {
      await withSteamLibOracleProfile((p) => {
        seedSteamLibraryState(p.deps, {
          library: [
            {
              runner: 'steam',
              app_name: '1',
              title: 'T',
              art_cover: '',
              art_square: '',
              is_installed: true,
              install: { install_path: join(p.home, 'steamapps', 'common') },
              canRunOffline: false
            }
          ]
        })
        const recorded = recordFiles(p.userData, p.home)
        expect(JSON.stringify(recorded.files)).toContain('<HOME>/steamapps')
        expect(JSON.stringify(recorded.files)).not.toContain(p.home)
        digests.push(recorded.fileSha256.steam_library)
      })
    }
    expect(digests[0]).toMatch(/^[0-9a-f]{64}$/)
    expect(digests[1]).toBe(digests[0])
  })

  it('replaces the profile root with <HOME> and nothing else', async () => {
    await withSteamLibOracleProfile((p) => {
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
      fake = createFakeHomeProfile({ prefix: 'gamelib-steamlib-harness-' })
      root = join(fake.root, 'golden')
    })
    afterEach(() => fake.dispose())

    it('fails compare mode on a one-character change in the value', () => {
      writeOrCompareGolden('s', 'case-a', { text: 'abc' }, 'write', root)
      writeOrCompareGolden('s', 'case-a', { text: 'abc' }, 'compare', root)
      expect(() =>
        writeOrCompareGolden('s', 'case-a', { text: 'abd' }, 'compare', root)
      ).toThrow()
    })

    it('fails compare mode on a hand edit of the committed file', () => {
      writeOrCompareGolden('s', 'case-a', { text: 'abc' }, 'write', root)
      const file = join(root, 's', 'case-a.json')
      writeFileSync(file, readFileSync(file, 'utf8').replace('abc', 'abd'))
      expect(() =>
        writeOrCompareGolden('s', 'case-a', { text: 'abc' }, 'compare', root)
      ).toThrow()
    })

    it('fails compare mode when the golden is missing', () => {
      expect(() =>
        writeOrCompareGolden('s', 'case-b', {}, 'compare', root)
      ).toThrow(/golden is missing/)
    })

    it('refuses a case id that is not one plain name, or is reserved', () => {
      expect(() =>
        writeOrCompareGolden('s', '../escape', {}, 'write', root)
      ).toThrow(/not a plain name/)
      expect(() =>
        writeOrCompareGolden('s', 'MANIFEST', {}, 'write', root)
      ).toThrow(/reserved/)
    })

    it('holds the manifest to the case list, the floor and the folder', () => {
      for (const id of ['one', 'two']) {
        writeOrCompareGolden('s', id, { id }, 'write', root)
      }
      syncManifest('s', ['one', 'two'], 2, 'write', root)
      expect(assertManifest('s', ['one', 'two'], 2, 'compare', root)).toEqual({
        count: 2,
        floor: 2
      })
      // A case list that dropped a case no longer agrees with the manifest.
      expect(() => assertManifest('s', ['one'], 1, 'compare', root)).toThrow()
      // The floor the test carries cannot be lowered by editing the JSON alone.
      expect(() =>
        assertManifest('s', ['one', 'two'], 3, 'compare', root)
      ).toThrow()
      // A golden no case produces fails the folder check.
      writeOrCompareGolden('s', 'stray', {}, 'write', root)
      expect(() =>
        assertManifest('s', ['one', 'two'], 2, 'compare', root)
      ).toThrow()
      // A rewrite never lowers the committed floor and removes the stray golden.
      syncManifest('s', ['one', 'two'], 1, 'write', root)
      expect(assertManifest('s', ['one', 'two'], 2, 'compare', root)).toEqual({
        count: 2,
        floor: 2
      })
    })

    it('fails the floor guard on an empty case list', () => {
      expectEmptyCasesToFail('s', 1)
    })

    it('keeps the golden of a retired case and fails when it is gone', () => {
      writeOrCompareGolden('s', 'old', { id: 'old' }, 'write', root)
      expect(retiredCases('s', ['old'], 'compare', root).has('old')).toBe(true)
      expect(() => retiredCases('s', ['gone'], 'compare', root)).toThrow(
        /must keep its golden file/
      )
    })

    it('records a delta with a reason, sorted, and refuses an empty reason', () => {
      recordDelta('s', 'b', 'Rust sorts', root)
      recordDelta('s', 'a', 'Rust trims', root)
      expect(
        Object.keys(
          JSON.parse(readFileSync(join(root, 's', 'deltas.json'), 'utf8'))
        )
      ).toEqual(['a', 'b'])
      expect(() => recordDelta('s', 'c', '  ', root)).toThrow(/needs a reason/)
    })
  })
})
