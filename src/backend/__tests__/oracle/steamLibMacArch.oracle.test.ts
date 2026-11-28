/**
 * The Mac arch oracle (89-06, D-04, D-17, D-25, D-28): the Steam library's Mach-O arch verdict, the
 * check that asks for it, the reports it files and the known-fix seed, recorded from the real
 * TypeScript before any Rust owner code exists. The Rust owner takes the verdict over (89-08, 89-11);
 * the Mac arch badge and the i386 recovery prompt are the Mac-Steam gate items most likely to trace
 * back to this group, so each case localises one behaviour (D-14).
 *
 * The code under test is the real one:
 *   - `macArchCheckNeeded`            the gate Rust asks through the `installed` ack (`macArchCheck`):
 *                                     native source, macOS, not verified, not already a Mach-O `32`,
 *   - `applyMacArchVerdict`           what the `macArchVerdict` state event does: the `steam_metadata`
 *                                     write (the fabricated base when no entry exists), the library
 *                                     entry's `mac_arch`, the push, the known-fix reports, the i386
 *                                     recovery prompt,
 *   - `verifyMacArchGroundTruth`      the TS-driven check (the focus backstop): gate, scripted
 *                                     `steampoll_mac_arch_verdict`, apply,
 *   - `seedMacArchFromKnownFix`       the curated known-fix seed, its retraction and its guards,
 *   - `markForcedWindowsViaBottle`    a TS read-modify-write of the same `steam_metadata` entry.
 *
 * D-04/D-28 and RESEARCH Pitfall 6: `steam_metadata` has two writers once the owner is Rust, so a case
 * orders a verdict write before a TS read-modify-write (the verdict keys survive), and a second case
 * orders a TS read BEFORE the verdict and its write after (the verdict keys are lost): both are
 * recorded as the TS behaves, so the Rust owner's dot-path writes are held to the first and the
 * hazard of the second is on record.
 *
 * What is scripted: `steampoll_mac_arch_verdict` (a verdict, `null` for inconclusive, or left
 * unscripted so it rejects by name), `knownfix_report_detected` (the report never leaves the test:
 * T-89-07), and the dialog the i386 recovery raises (recorded as `dialog:showMessageBox` and declined).
 * The known-fix directories sit inside the fake HOME, and Apple silicon is injected as the platform is.
 *
 * `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-20 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { mkdirSync, writeFileSync } from 'fs'
import { join } from 'path'
import type { SteamGameInfo } from 'common/types/steam'
import {
  RUST_KNOWNFIX_REPORT_DETECTED,
  RUST_STEAMPOLL_MAC_ARCH_VERDICT
} from 'common/types/sidecarTransport'
import * as environment from 'backend/constants/environment'
import type { ManagerDeps } from 'backend/services/types'
import type { SteamMetadataCacheEntry } from 'backend/storeManagers/steam/stores'
import {
  applyMacArchVerdict,
  macArchCheckNeeded,
  verifyMacArchGroundTruth
} from 'backend/storeManagers/steam/library/macArch'
import type { AcfSource } from 'backend/storeManagers/steam/library/installRoot'
import { seedMacArchFromKnownFix } from 'backend/storeManagers/steam/macArchKnownFix'
import { markForcedWindowsViaBottle } from 'backend/storeManagers/steam/gameSessionState'
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import {
  GATE_TAGS,
  PINNED_NOW_MS,
  assertManifest,
  expectEmptyCasesToFail,
  normalisePaths,
  plain,
  recordFiles,
  seedSteamLibraryState,
  snapshotSteamLibFiles,
  steamLibGoldenMode,
  syncManifest,
  withSteamLibOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type OraclePlatform,
  type SteamLibOracleProfile,
  type SteamLibSeed
} from 'backend/testUtils/steamLibOracle/harness'

const SLICE = 'mac_arch'
const MODE = steamLibGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const MAC_ARCH_FLOOR = 31

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

const APP = '1000'
const INSTALL_PATH = '/fake/steam/steamapps/common/TestGame'

type Op =
  | { op: 'macArchCheckNeeded'; source: AcfSource }
  | { op: 'applyMacArchVerdict'; verdict: '32' | '64' }
  | { op: 'verifyMacArchGroundTruth'; source: AcfSource }
  | { op: 'seedMacArchFromKnownFix' }
  /** A TS read-modify-write of the entry after the verdict: `markForcedWindowsViaBottle`. */
  | { op: 'tsMetadataRmw' }
  /** A TS site that read the entry BEFORE the verdict and writes `{...existing, X}` after it. */
  | { op: 'tsMetadataRmwReadBeforeVerdict'; verdict: '32' | '64' }

interface MacArchCase {
  id: string
  /** The 90-CONTEXT D-12 gate item the case localises, or `none` (D-14). */
  tag: GateTag
  seed: SteamLibSeed
  platform?: OraclePlatform
  /** `isAppleSiliconMac`, default true. */
  appleSilicon?: boolean
  /** Write `<appId>-steam.json` with `macArch: "32"` into the profile's local known fixes. */
  knownFix32?: boolean
  /** The reply of `steampoll_mac_arch_verdict`: a verdict, `null` (inconclusive) or unscripted. */
  rustVerdict?: '32' | '64' | null | 'unscripted'
  /** `shareDetectedFixes`, the `enabled` flag of the known-fix report. */
  shareDetectedFixes?: boolean
  steps: Op[]
}

function owned(
  appId: string,
  overrides: Partial<SteamGameInfo> = {}
): SteamGameInfo {
  return {
    runner: 'steam',
    app_name: appId,
    title: `Test Game ${appId}`,
    art_cover: '',
    art_square: '',
    is_installed: false,
    install: {},
    canRunOffline: false,
    ...overrides
  }
}

/** An installed native Mac entry, as a library entry the verdict is propagated to. */
const installedMac = (
  appId: string,
  overrides: Partial<SteamGameInfo> = {}
): SteamGameInfo =>
  owned(appId, {
    is_installed: true,
    install: {
      install_path: INSTALL_PATH,
      install_size: '1 MiB',
      platform: 'Mac',
      version: '100'
    },
    ...overrides
  })

function meta(
  extra: Partial<SteamMetadataCacheEntry> = {}
): SteamMetadataCacheEntry {
  return { art_cover: '', art_square: '', extra: { reqs: [] }, ...extra }
}

function seedOf(
  library: SteamGameInfo[],
  metadata?: SteamMetadataCacheEntry
): SteamLibSeed {
  return {
    library,
    ...(metadata ? { metadata: { [APP]: metadata } } : {}),
    syncedAt: PINNED_NOW_MS - 60_000
  }
}

function caseOf(
  id: string,
  seed: SteamLibSeed,
  steps: Op[],
  extra: Partial<
    Pick<
      MacArchCase,
      | 'tag'
      | 'platform'
      | 'appleSilicon'
      | 'knownFix32'
      | 'rustVerdict'
      | 'shareDetectedFixes'
    >
  > = {}
): MacArchCase {
  return {
    id: `mac_arch--${id}`,
    tag: extra.tag ?? 'mac-steam-managed',
    seed,
    ...(extra.platform ? { platform: extra.platform } : {}),
    ...(extra.appleSilicon !== undefined
      ? { appleSilicon: extra.appleSilicon }
      : {}),
    ...(extra.knownFix32 ? { knownFix32: true } : {}),
    ...(extra.rustVerdict !== undefined
      ? { rustVerdict: extra.rustVerdict }
      : {}),
    ...(extra.shareDetectedFixes ? { shareDetectedFixes: true } : {}),
    steps
  }
}

const check = (source: AcfSource = 'native'): Op => ({
  op: 'macArchCheckNeeded',
  source
})
const verdict = (v: '32' | '64'): Op => ({
  op: 'applyMacArchVerdict',
  verdict: v
})
const verify = (source: AcfSource = 'native'): Op => ({
  op: 'verifyMacArchGroundTruth',
  source
})
const seedKnownFix: Op = { op: 'seedMacArchFromKnownFix' }

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

function macArchCases(): MacArchCase[] {
  const lib = [installedMac(APP)]
  const NONE: GateTag = 'none'
  return [
    // -- macArchCheckNeeded: the six rows of the truth table, plus the unverified and bridge rows ----
    caseOf('check-non-native-source', seedOf(lib), [check('bottle')], {
      tag: NONE
    }),
    caseOf('check-bridge-source', seedOf(lib), [check('bridge')], {
      tag: NONE
    }),
    caseOf('check-not-macos', seedOf(lib), [check()], {
      tag: NONE,
      platform: 'linux'
    }),
    caseOf(
      'check-verified',
      seedOf(lib, meta({ mac_arch: '64', mac_arch_verified: true })),
      [check()]
    ),
    caseOf(
      'check-macho-32',
      seedOf(lib, meta({ mac_arch: '32', mac_arch_source: 'macho' })),
      [check()]
    ),
    // A curated known-fix `32` does not skip: the Mach-O check keeps the last word.
    caseOf(
      'check-known-fix-32',
      seedOf(lib, meta({ mac_arch: '32', mac_arch_source: 'known-fix' })),
      [check()]
    ),
    caseOf('check-none', seedOf(lib), [check()]),
    caseOf(
      'check-existing-unverified',
      seedOf(lib, meta({ mac_arch: '64', mac_arch_source: 'macho' })),
      [check()]
    ),

    // -- applyMacArchVerdict ----------------------------------------------------------------------
    caseOf('verdict-64-no-metadata', seedOf(lib), [verdict('64')]),
    // A `32` verdict: the paste-ready known-fix log line, the add report, and the i386 recovery
    // prompt (a recorded dialog, declined). The fabricated base and its key order are in the entry.
    caseOf('verdict-32-no-metadata', seedOf(lib), [verdict('32')]),
    caseOf(
      'verdict-64-existing',
      seedOf(lib, meta({ platformsCaptured: true })),
      [verdict('64')]
    ),
    caseOf(
      'verdict-32-existing',
      seedOf(lib, meta({ mac_arch: 'unknown', platformsCaptured: true })),
      [verdict('32')]
    ),
    caseOf(
      'verdict-32-share-detected-fixes-on',
      seedOf(lib, meta()),
      [verdict('32')],
      { shareDetectedFixes: true }
    ),
    // The Mach-O verdict contradicts a curated known-fix `32`: the remove report is filed.
    caseOf(
      'verdict-64-contradicts-known-fix-32',
      seedOf(lib, meta({ mac_arch: '32', mac_arch_source: 'known-fix' })),
      [verdict('64')],
      { shareDetectedFixes: true }
    ),
    // The Mach-O check agrees with the known fix: no remove report, only the add report.
    caseOf(
      'verdict-32-agrees-with-known-fix-32',
      seedOf(lib, meta({ mac_arch: '32', mac_arch_source: 'known-fix' })),
      [verdict('32')]
    ),
    // No library entry: the metadata is written, nothing is pushed or persisted to the library.
    caseOf('verdict-absent-library-entry', seedOf([]), [verdict('64')]),
    caseOf('verdict-32-absent-library-entry', seedOf([]), [verdict('32')]),

    // -- verifyMacArchGroundTruth: the TS-driven check (the focus backstop) ------------------------
    caseOf('verify-inconclusive', seedOf(lib), [verify()], {
      rustVerdict: null
    }),
    caseOf('verify-rust-rejects-leaves-unchanged', seedOf(lib), [verify()], {
      rustVerdict: 'unscripted'
    }),
    caseOf(
      'verify-skipped-when-verified',
      seedOf(lib, meta({ mac_arch: '64', mac_arch_verified: true })),
      [verify()],
      { rustVerdict: '32' }
    ),
    caseOf('verify-bottle-source-skipped', seedOf(lib), [verify('bottle')], {
      rustVerdict: '32'
    }),
    caseOf('verify-conclusive-64', seedOf(lib), [verify()], {
      rustVerdict: '64'
    }),
    caseOf('verify-conclusive-32', seedOf(lib), [verify()], {
      rustVerdict: '32'
    }),

    // -- seedMacArchFromKnownFix: the curated seed, its retraction and its guards ------------------
    caseOf(
      'seed-known-fix-existing',
      seedOf(lib, meta({ platformsCaptured: true })),
      [seedKnownFix],
      { knownFix32: true }
    ),
    caseOf('seed-known-fix-absent', seedOf(lib), [seedKnownFix], {
      knownFix32: true
    }),
    caseOf(
      'seed-known-fix-already-seeded-noop',
      seedOf(
        [installedMac(APP, { mac_arch: '32' })],
        meta({ mac_arch: '32', mac_arch_source: 'known-fix' })
      ),
      [seedKnownFix],
      { knownFix32: true }
    ),
    // The hint is gone: a seed that no longer applies is retracted and stops routing.
    caseOf(
      'seed-known-fix-retraction',
      seedOf(
        [installedMac(APP, { mac_arch: '32' })],
        meta({ mac_arch: '32', mac_arch_source: 'known-fix' })
      ),
      [seedKnownFix]
    ),
    // A verified Mach-O verdict wins over the hint: the seed only warns, and writes nothing.
    caseOf(
      'seed-known-fix-verified-no-write',
      seedOf(
        lib,
        meta({
          mac_arch: '64',
          mac_arch_source: 'macho',
          mac_arch_verified: true
        })
      ),
      [seedKnownFix],
      { knownFix32: true }
    ),
    caseOf('seed-known-fix-not-apple-silicon', seedOf(lib), [seedKnownFix], {
      tag: NONE,
      knownFix32: true,
      appleSilicon: false
    }),

    // -- the dual writer on steam_metadata (RESEARCH Pitfall 6) ------------------------------------
    // A verdict write, then a TS read-modify-write of the same entry: the verdict keys survive.
    caseOf(
      'verdict-then-ts-metadata-rmw',
      seedOf(lib, meta({ platformsCaptured: true })),
      [verdict('64'), { op: 'tsMetadataRmw' }]
    ),
    // A TS site that read the entry before the verdict and writes after it: the verdict keys are lost.
    caseOf(
      'ts-metadata-rmw-read-before-verdict-loses-verdict',
      seedOf(lib, meta({ platformsCaptured: true })),
      [{ op: 'tsMetadataRmwReadBeforeVerdict', verdict: '64' }]
    )
  ]
}

const CASES: MacArchCase[] = macArchCases()

// ---------------------------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------------------------

/**
 * The deps a case runs over: the profile's, with the known-fix directories inside the profile (so no
 * catalogue of the recording machine reaches a case).
 */
function depsFor(p: SteamLibOracleProfile): ManagerDeps {
  const fixes = join(p.home, 'fixes')
  return {
    ...p.deps,
    paths: {
      ...p.deps.paths,
      fixesPath: fixes,
      localFixesPath: join(fixes, 'local'),
      bundledFixesPath: join(fixes, 'bundled')
    }
  } as ManagerDeps
}

/** Lets fire-and-forget work (the report, the i386 prompt) run to its first await. */
async function settle(): Promise<void> {
  for (let i = 0; i < 5; i++) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

async function runMacArchCase(c: MacArchCase): Promise<unknown> {
  return withSteamLibOracleProfile(
    async (p: SteamLibOracleProfile) => {
      // The host is injected, as the platform is: a case never depends on the machine that records it.
      const appleSilicon = jest.replaceProperty(
        environment,
        'isAppleSiliconMac',
        c.appleSilicon !== false
      )
      try {
        const deps = depsFor(p)
        if (c.knownFix32) {
          const dir = join(p.home, 'fixes', 'local')
          mkdirSync(dir, { recursive: true })
          writeFileSync(join(dir, `${APP}-steam.json`), '{"macArch":"32"}')
        }
        p.scriptRust(RUST_KNOWNFIX_REPORT_DETECTED, null)
        if (c.rustVerdict !== 'unscripted') {
          p.scriptRust(RUST_STEAMPOLL_MAC_ARCH_VERDICT, c.rustVerdict ?? null)
        }

        seedSteamLibraryState(deps, c.seed)
        const live = steamLibraryTestHandle(deps.steamSession.libraryState)
        const { steamMetadataStore } = deps.stores.steam
        p.takeRecorded()

        const steps: unknown[] = []
        for (const op of c.steps) {
          let reply: unknown = null
          switch (op.op) {
            case 'macArchCheckNeeded':
              reply = macArchCheckNeeded(deps, APP, op.source)
              break
            case 'applyMacArchVerdict':
              await applyMacArchVerdict(deps, APP, op.verdict)
              break
            case 'verifyMacArchGroundTruth':
              await verifyMacArchGroundTruth(deps, APP, INSTALL_PATH, op.source)
              break
            case 'seedMacArchFromKnownFix':
              seedMacArchFromKnownFix(deps, APP)
              break
            case 'tsMetadataRmw':
              markForcedWindowsViaBottle(deps, APP)
              break
            case 'tsMetadataRmwReadBeforeVerdict': {
              const existing = steamMetadataStore.get(APP)
              await applyMacArchVerdict(deps, APP, op.verdict)
              steamMetadataStore.set(APP, {
                ...(existing as SteamMetadataCacheEntry),
                forcedWindowsViaBottle: true
              })
              break
            }
          }
          await settle()
          const { emits, rust, storeWrites } = p.takeRecorded()
          const entry = steamMetadataStore.get(APP)
          steps.push({
            input: op,
            reply: plain(reply),
            entryAfter: plain(live.get(APP)) ?? null,
            // The `steam_metadata` entry as text, so its key order is a fact of the golden.
            metadataEntryAfter:
              entry === undefined ? null : JSON.stringify(entry),
            metadataFileText: snapshotSteamLibFiles(p.userData).steam_metadata,
            emits,
            rust,
            storeWrites,
            ...recordFiles(p.userData, p.home)
          })
        }
        return normalisePaths(
          {
            tag: c.tag,
            seed: c.seed,
            appleSilicon: c.appleSilicon !== false,
            knownFix32: !!c.knownFix32,
            steps
          },
          p.home
        )
      } finally {
        appleSilicon.restore()
      }
    },
    {
      platform: c.platform,
      settings: { shareDetectedFixes: c.shareDetectedFixes }
    }
  )
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

interface RecordedStep {
  input: Op
  reply: unknown
  entryAfter: SteamGameInfo | null
  metadataEntryAfter: string | null
  metadataFileText: string | null
  emits: { channel: string; args: unknown[] }[]
  rust: { channel: string; args: unknown[]; reply: unknown }[]
  storeWrites: { store: string; op: string; key?: string }[]
  fileSha256: Record<string, string | null>
}

async function recordedOf(id: string): Promise<RecordedStep[]> {
  const c = CASES.find((x) => x.id === `mac_arch--${id}`)
  expect(c).toBeDefined()
  return ((await runMacArchCase(c as MacArchCase)) as { steps: RecordedStep[] })
    .steps
}

/** The keys of a recorded `steam_metadata` entry, in the order the text holds them. */
const keysOf = (step: RecordedStep): string[] =>
  Object.keys(JSON.parse(step.metadataEntryAfter ?? '{}') as object)

describe('steam mac arch oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    writeOrCompareGolden(SLICE, c.id, await runMacArchCase(c), MODE)
  })

  it('has a case list at or above the floor, one golden per case, and a manifest that agrees', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, MAC_ARCH_FLOOR, MODE)
    assertManifest(SLICE, ids, MAC_ARCH_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(SLICE, MAC_ARCH_FLOOR)
  })

  it('tags every case with a D-12 gate item or none', () => {
    for (const c of CASES) expect(GATE_TAGS).toContain(c.tag)
  })

  it('fabricates the base entry for a 64 verdict with no metadata, in a fixed key order, and pushes the library entry', async () => {
    const [step] = (await recordedOf('verdict-64-no-metadata')) as [
      RecordedStep
    ]
    expect(keysOf(step)).toEqual([
      'art_cover',
      'art_square',
      'extra',
      'mac_arch',
      'mac_arch_source',
      'mac_arch_verified'
    ])
    expect(JSON.parse(step.metadataEntryAfter ?? '{}')).toMatchObject({
      art_cover: '',
      art_square: '',
      extra: { reqs: [] },
      mac_arch: '64',
      mac_arch_source: 'macho',
      mac_arch_verified: true
    })
    expect(step.entryAfter?.mac_arch).toBe('64')
    expect(step.emits.map((e) => e.channel)).toEqual(['pushGameToLibrary'])
    expect(step.rust).toEqual([])
  })

  it('answers the check gate as the six-row truth table says', async () => {
    const reply = async (id: string) =>
      ((await recordedOf(id)) as [RecordedStep])[0].reply
    expect(await reply('check-non-native-source')).toBe(false)
    expect(await reply('check-bridge-source')).toBe(false)
    expect(await reply('check-not-macos')).toBe(false)
    expect(await reply('check-verified')).toBe(false)
    expect(await reply('check-macho-32')).toBe(false)
    expect(await reply('check-known-fix-32')).toBe(true)
    expect(await reply('check-none')).toBe(true)
    expect(await reply('check-existing-unverified')).toBe(true)
  })

  it('keeps the existing key order and appends the verdict keys that were absent', async () => {
    const [existing] = (await recordedOf('verdict-64-existing')) as [
      RecordedStep
    ]
    expect(keysOf(existing)).toEqual([
      'art_cover',
      'art_square',
      'extra',
      'platformsCaptured',
      'mac_arch',
      'mac_arch_source',
      'mac_arch_verified'
    ])
    // An entry that already carried mac_arch keeps that key where it was.
    const [seeded] = (await recordedOf('verdict-32-existing')) as [RecordedStep]
    expect(keysOf(seeded)).toEqual([
      'art_cover',
      'art_square',
      'extra',
      'mac_arch',
      'platformsCaptured',
      'mac_arch_source',
      'mac_arch_verified'
    ])
  })

  it('files the add report, the paste-ready log and the i386 prompt for a 32 verdict, and nothing for a 64', async () => {
    const reports = (s: RecordedStep) =>
      s.rust
        .filter((r) => r.channel === RUST_KNOWNFIX_REPORT_DETECTED)
        .map((r) => r.args[0])
    const dialogs = (s: RecordedStep) =>
      s.emits.filter((e) => e.channel === 'dialog:showMessageBox')
    const [off] = (await recordedOf('verdict-32-no-metadata')) as [RecordedStep]
    expect(reports(off)).toEqual([
      {
        appId: APP,
        key: 'macArch',
        op: 'add',
        detector: 'macho',
        enabled: false
      }
    ])
    expect(dialogs(off)).toHaveLength(1)
    expect(off.emits.map((e) => e.channel)).toEqual([
      'pushGameToLibrary',
      'dialog:showMessageBox'
    ])
    const [on] = (await recordedOf('verdict-32-share-detected-fixes-on')) as [
      RecordedStep
    ]
    expect(reports(on)).toEqual([expect.objectContaining({ enabled: true })])
    const [sixtyFour] = (await recordedOf('verdict-64-no-metadata')) as [
      RecordedStep
    ]
    expect(reports(sixtyFour)).toEqual([])
    expect(dialogs(sixtyFour)).toEqual([])
  })

  it('files the remove report when the Mach-O verdict contradicts a known-fix 32, and not when it agrees', async () => {
    const [contradicts] = (await recordedOf(
      'verdict-64-contradicts-known-fix-32'
    )) as [RecordedStep]
    expect(contradicts.rust.map((r) => r.args[0])).toEqual([
      {
        appId: APP,
        key: 'macArch',
        op: 'remove',
        detector: 'macho',
        enabled: true
      }
    ])
    const [agrees] = (await recordedOf(
      'verdict-32-agrees-with-known-fix-32'
    )) as [RecordedStep]
    expect(agrees.rust.map((r) => (r.args[0] as { op: string }).op)).toEqual([
      'add'
    ])
  })

  it('writes the metadata but pushes and persists no library entry when the library has none', async () => {
    const [step] = (await recordedOf('verdict-absent-library-entry')) as [
      RecordedStep
    ]
    expect(step.metadataEntryAfter).not.toBeNull()
    expect(step.entryAfter).toBeNull()
    expect(step.emits).toEqual([])
    expect(
      step.storeWrites.filter((w) => w.store === 'store_cache/steam_library')
    ).toEqual([])
  })

  it('leaves mac_arch alone when the Rust verdict is inconclusive or the call rejects', async () => {
    for (const id of [
      'verify-inconclusive',
      'verify-rust-rejects-leaves-unchanged'
    ]) {
      const [s] = (await recordedOf(id)) as [RecordedStep]
      expect([id, s.rust.map((r) => r.channel)]).toEqual([
        id,
        [RUST_STEAMPOLL_MAC_ARCH_VERDICT]
      ])
      expect([id, s.metadataEntryAfter]).toEqual([id, null])
      expect([id, s.storeWrites]).toEqual([id, []])
      expect([id, s.emits]).toEqual([id, []])
    }
    for (const id of [
      'verify-skipped-when-verified',
      'verify-bottle-source-skipped'
    ]) {
      const [s] = (await recordedOf(id)) as [RecordedStep]
      expect([id, s.rust]).toEqual([id, []])
    }
    const [conclusive] = (await recordedOf('verify-conclusive-64')) as [
      RecordedStep
    ]
    expect(conclusive.entryAfter?.mac_arch).toBe('64')
  })

  it('seeds, retracts and guards the known-fix hint', async () => {
    const [seeded] = (await recordedOf('seed-known-fix-absent')) as [
      RecordedStep
    ]
    expect(JSON.parse(seeded.metadataEntryAfter ?? '{}')).toMatchObject({
      mac_arch: '32',
      mac_arch_source: 'known-fix'
    })
    expect(JSON.parse(seeded.metadataEntryAfter ?? '{}')).not.toHaveProperty(
      'mac_arch_verified'
    )
    expect(seeded.entryAfter?.mac_arch).toBe('32')
    const [noop] = (await recordedOf('seed-known-fix-already-seeded-noop')) as [
      RecordedStep
    ]
    expect(noop.storeWrites).toEqual([])
    const [retracted] = (await recordedOf('seed-known-fix-retraction')) as [
      RecordedStep
    ]
    expect(retracted.entryAfter?.mac_arch).toBe('unknown')
    expect(keysOf(retracted)).not.toContain('mac_arch_source')
    for (const id of [
      'seed-known-fix-verified-no-write',
      'seed-known-fix-not-apple-silicon'
    ]) {
      const [s] = (await recordedOf(id)) as [RecordedStep]
      expect([id, s.storeWrites]).toEqual([id, []])
    }
  })

  it('keeps the verdict keys when a TS read-modify-write follows the verdict, and loses them when it read before', async () => {
    const [, rmw] = (await recordedOf('verdict-then-ts-metadata-rmw')) as [
      RecordedStep,
      RecordedStep
    ]
    expect(JSON.parse(rmw.metadataEntryAfter ?? '{}')).toMatchObject({
      mac_arch: '64',
      mac_arch_source: 'macho',
      mac_arch_verified: true,
      forcedWindowsViaBottle: true
    })
    expect(keysOf(rmw).slice(-2)).toEqual([
      'mac_arch_verified',
      'forcedWindowsViaBottle'
    ])
    const [stale] = (await recordedOf(
      'ts-metadata-rmw-read-before-verdict-loses-verdict'
    )) as [RecordedStep]
    expect(keysOf(stale)).not.toContain('mac_arch')
    expect(keysOf(stale)).toContain('forcedWindowsViaBottle')
    // The library entry still carries the verdict the metadata lost.
    expect(stale.entryAfter?.mac_arch).toBe('64')
  })
})
