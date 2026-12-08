/**
 * Pins the Phase 95 Steam bridge oracle harness (95-02): the properties every golden family
 * relies on. An unscripted Rust channel must fail by name, a `steamfiles_*` read must be answered from
 * the seeded fake HOME and never recorded, a case must never share a path with another, time must not
 * move unless the case moves it, compare mode must fail on a one-character change (a hand edit of a
 * golden or a change in the TypeScript), and a retired case whose golden is missing must fail.
 */
import { readFileSync, rmSync, writeFileSync } from 'fs'
import { join, sep } from 'path'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import {
  GATE_TAGS,
  GOLDEN_ROOT,
  PINNED_NOW_MS,
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  normalisePaths,
  recordDelta,
  recordStep,
  retiredCases,
  seedFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden
} from '../harness'

const sleep = (ms: number): Promise<void> =>
  new Promise((resolve) => setTimeout(resolve, ms))

const ACF = [
  '"AppState"',
  '{',
  '\t"appid"\t\t"440"',
  '\t"installdir"\t\t"Team Fortress 2"',
  '\t"StateFlags"\t\t"4"',
  '}',
  ''
].join('\n')

describe('steam bridge oracle harness', () => {
  it('rejects an unscripted Rust channel by name, and records the attempt', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      await expect(
        p.requestRustInvoke('steamcm_unscripted_channel' as never, [] as never)
      ).rejects.toThrow('unscripted rust channel: steamcm_unscripted_channel')
      expect(p.takeRecorded().rust).toEqual([
        {
          channel: 'steamcm_unscripted_channel',
          args: [],
          reject: 'unscripted rust channel: steamcm_unscripted_channel'
        }
      ])
    })
  })

  it('answers a scripted channel with the scripted reply and records both', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      p.scriptRust('steambridge_place', (args: unknown[]) => ({ echoed: args }))
      await expect(
        p.requestRustInvoke('steambridge_place' as never, [{ a: 1 }] as never)
      ).resolves.toEqual({ echoed: [{ a: 1 }] })
      expect(p.takeRecorded().rust).toEqual([
        {
          channel: 'steambridge_place',
          args: [{ a: 1 }],
          reply: { echoed: [{ a: 1 }] }
        }
      ])
    })
  })

  it('answers a steamfiles_* read from the seeded fake HOME and never records it in rust', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      seedFiles(p, {
        'Library/Application Support/Steam/steamapps/appmanifest_440.acf': ACF
      })
      const path = join(
        p.home,
        'Library',
        'Application Support',
        'Steam',
        'steamapps',
        'appmanifest_440.acf'
      )
      const reply = (await p.requestRustInvoke(
        'steamfiles_read_acf' as never,
        [{ path }] as never
      )) as { exists: boolean; record: { installdir: string } | null }
      expect(reply.exists).toBe(true)
      expect(reply.record?.installdir).toBe('Team Fortress 2')
      expect(p.steamfilesCalls).toEqual(['steamfiles_read_acf'])
      const step = recordStep(p, 'read', { path }, reply)
      expect(step.rust).toEqual([])
      expect(step.files).toEqual({ created: [], removed: [] })
    })
  })

  it('records a planted case on a fake HOME, writes it with its MANIFEST, compares green and fails on a tampered byte', async () => {
    const fake = createFakeHomeProfile({
      prefix: 'gamelib-steambridge-tracer-'
    })
    try {
      const root = join(fake.root, 'golden')
      const family = 'place'
      const caseId = 'place--planted'
      const recorded = await withSteamBridgeOracleProfile(async (p) => {
        const files = seedFiles(p, {
          'Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-1/cxbottle.conf':
            '[Bottle]\n'
        })
        p.scriptRust('steambridge_place', { placed: 2 })
        const reply = await p.requestRustInvoke(
          'steambridge_place' as never,
          [{ home: p.home }] as never
        )
        const step = recordStep(p, 'place', { home: p.home }, reply)
        step.tree = [{ path: 'steam_api.dll', size: 3 }]
        return goldenCase(p, {
          family,
          case: caseId,
          tag: 'fresh-install',
          seed: { files },
          steps: [step]
        })
      })
      // Nothing the case recorded names the profile that recorded it.
      expect(JSON.stringify(recorded)).not.toContain(fake.root)
      expect(recorded.steps[0]?.input).toEqual({ home: '<HOME>' })
      expect(recorded.steps[0]?.rust).toEqual([
        {
          channel: 'steambridge_place',
          args: [{ home: '<HOME>' }],
          reply: { placed: 2 }
        }
      ])
      // The tree member is written as written, after the contract's own keys.
      expect(recorded.steps[0]?.tree).toEqual([
        { path: 'steam_api.dll', size: 3 }
      ])

      writeOrCompareGolden(family, caseId, recorded, 'write', root)
      syncManifest(family, [caseId], 1, 'write', root)
      writeOrCompareGolden(family, caseId, recorded, 'compare', root)
      expect(
        JSON.parse(readFileSync(join(root, family, 'MANIFEST.json'), 'utf8'))
      ).toEqual({ count: 1, floor: 1 })
      expect(assertManifest(family, [caseId], 1, 'compare', root)).toEqual({
        count: 1,
        floor: 1
      })

      // One byte of the committed golden is flipped: the compare run fails.
      const file = join(root, family, `${caseId}.json`)
      writeFileSync(
        file,
        readFileSync(file, 'utf8').replace('"placed": 2', '"placed": 3')
      )
      expect(() =>
        writeOrCompareGolden(family, caseId, recorded, 'compare', root)
      ).toThrow()
    } finally {
      fake.dispose()
    }
  })

  it('reads the write switch from GAMELIB_WRITE_STEAMBRIDGE_GOLDEN only', () => {
    const before = process.env.GAMELIB_WRITE_STEAMBRIDGE_GOLDEN
    try {
      delete process.env.GAMELIB_WRITE_STEAMBRIDGE_GOLDEN
      expect(steamBridgeGoldenMode()).toBe('compare')
      process.env.GAMELIB_WRITE_STEAMBRIDGE_GOLDEN = '0'
      expect(steamBridgeGoldenMode()).toBe('compare')
      process.env.GAMELIB_WRITE_STEAMBRIDGE_GOLDEN = '1'
      expect(steamBridgeGoldenMode()).toBe('write')
    } finally {
      if (before === undefined)
        delete process.env.GAMELIB_WRITE_STEAMBRIDGE_GOLDEN
      else process.env.GAMELIB_WRITE_STEAMBRIDGE_GOLDEN = before
    }
  })

  it('points the golden root at the steambridge crate fixtures', () => {
    expect(GOLDEN_ROOT.split(sep).slice(-6)).toEqual([
      'src-tauri',
      'crates',
      'gamelib-steambridge',
      'tests',
      'fixtures',
      'golden'
    ])
  })

  it('never shares a path between two profiles', async () => {
    const roots: string[] = []
    const dataDirs: string[] = []
    for (let i = 0; i < 2; i++) {
      await withSteamBridgeOracleProfile((p) => {
        roots.push(p.home)
        dataDirs.push(p.userData)
        // The seed lands inside the profile and nowhere else.
        seedFiles(p, { 'Steam/steamapps/x.txt': 'x' })
        expect(p.userData.startsWith(p.home)).toBe(true)
        expect(() => seedFiles(p, { '../escape.txt': 'x' })).toThrow(
          /not a path inside the profile/
        )
      })
    }
    expect(roots[0]).not.toBe(roots[1])
    expect(dataDirs[0]).not.toBe(dataDirs[1])
  })

  it('does not move the clock or the date unless the case moves them', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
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
    await withSteamBridgeOracleProfile((p) => {
      expect(p.platform).toBe('darwin')
      expect(environment.isMac).toBe(true)
    })
    await withSteamBridgeOracleProfile(
      (p) => {
        expect(p.platform).toBe('win32')
        expect(environment.isMac).toBe(false)
        expect(environment.isWindows).toBe(true)
      },
      { platform: 'win32' }
    )
    expect(environment.isMac).toBe(hostMac)
  })

  it('closes a step in the contract key order with every recorder, the file diff and the time', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      seedFiles(p, { 'Steam/old.txt': 'old' })
      p.sendFrontendMessage('pushMessageToFrontend', { a: 1 })
      p.events.emit('steam:installed', { appId: '440' })
      await p.openExternal('steam://rungameid/440')
      p.scriptSpawn({ code: 0 })
      await expect(p.runHelper(['helper', 'verify'], 5000)).resolves.toEqual({
        code: 0
      })
      await expect(p.runHelper(['helper', 'again'])).rejects.toThrow(
        'unscripted helper run: helper again'
      )
      writeFileSync(join(p.home, 'Steam', 'new.txt'), 'new')
      rmSync(join(p.home, 'Steam', 'old.txt'))
      p.advance(5)
      const step = recordStep(p, 'run', { a: `${p.home}/x` }, 'ok')
      expect(Object.keys(step)).toEqual([
        'op',
        'input',
        'result',
        'rust',
        'emits',
        'bus',
        'opens',
        'spawns',
        'files',
        'atMs'
      ])
      expect(step.input).toEqual({ a: '<HOME>/x' })
      expect(step.emits).toEqual([
        { channel: 'pushMessageToFrontend', args: [{ a: 1 }] }
      ])
      expect(step.bus).toEqual([
        { event: 'steam:installed', payload: { appId: '440' } }
      ])
      expect(step.opens).toEqual(['steam://rungameid/440'])
      expect(step.spawns).toEqual([
        { argv: ['helper', 'verify'], timeoutMs: 5000, reply: { code: 0 } },
        {
          argv: ['helper', 'again'],
          timeoutMs: null,
          reply: { reject: 'unscripted helper run: helper again' }
        }
      ])
      expect(step.files).toEqual({
        created: ['<HOME>/Steam/new.txt'],
        removed: ['<HOME>/Steam/old.txt']
      })
      expect(step.atMs).toBe(5)
      // Nothing is left to leak into the next step.
      const next = recordStep(p, 'next', null, null)
      expect([
        next.rust,
        next.emits,
        next.bus,
        next.opens,
        next.spawns
      ]).toEqual([[], [], [], [], []])
      expect(next.files).toEqual({ created: [], removed: [] })
    })
  })

  it('builds a case in the contract key order and refuses an unknown tag', async () => {
    await withSteamBridgeOracleProfile((p) => {
      const c = goldenCase(p, {
        family: 'f',
        case: 'f--a',
        tag: 'fresh-install',
        seed: { files: { 'a.txt': '<HOME>/a' } },
        steps: []
      })
      expect(Object.keys(c)).toEqual([
        'family',
        'case',
        'tag',
        'platform',
        'seed',
        'steps'
      ])
      expect(Object.keys(c.seed)).toEqual([
        'config',
        'library',
        'stores',
        'files'
      ])
      expect(c.seed).toEqual({
        config: null,
        library: null,
        stores: {},
        files: { 'a.txt': '<HOME>/a' }
      })
      expect(() =>
        goldenCase(p, {
          family: 'f',
          case: 'f--b',
          tag: 'bogus' as never,
          steps: []
        })
      ).toThrow(/unknown tag/)
    })
    expect(GATE_TAGS).toContain('ceg-dead-end')
  })

  it('replaces the profile root with <HOME> and nothing else', async () => {
    await withSteamBridgeOracleProfile((p) => {
      const out = normalisePaths(
        { a: `${p.home}/x/y`, b: '/fake/steam' },
        p.home
      )
      expect(out).toEqual({ a: '<HOME>/x/y', b: '/fake/steam' })
    })
  })

  it('also replaces the root spelled with backslashes, as a Wine path is (Z:\\<root>\\x)', async () => {
    await withSteamBridgeOracleProfile((p) => {
      const win = `Z:${p.home.replace(/\//g, '\\')}\\engine\\x.msi`
      const out = normalisePaths({ cmd: ['msiexec', '/i', win] }, p.home)
      expect(out).toEqual({ cmd: ['msiexec', '/i', 'Z:<HOME>\\engine\\x.msi'] })
    })
  })

  describe('goldens on disk', () => {
    let fake: ReturnType<typeof createFakeHomeProfile>
    let root: string
    beforeEach(() => {
      fake = createFakeHomeProfile({ prefix: 'gamelib-steambridge-harness-' })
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
      const value = { steps: [{ op: 'select', result: ['7', '45', '123'] }] }
      writeOrCompareGolden('f', 'case-a', value, 'write', root)
      const file = join(root, 'f', 'case-a.json')
      writeFileSync(file, readFileSync(file, 'utf8').replace('"45"', '"46"'))
      expect(() =>
        writeOrCompareGolden('f', 'case-a', value, 'compare', root)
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
