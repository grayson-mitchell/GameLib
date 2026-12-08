/**
 * The Steam bridge verdict oracle (Phase 95-06, D-14): the golden/verdict family the Rust
 * `gamelib-steambridge` `.bridge` sub-record owner is held to (Pitfall 5).
 *
 * Drives the real `bridgeVerdict.ts` over the real Steam metadata store (a real StoreRoot over the fake
 * HOME, with the disk sink that applies each frame to `<userData>/store_cache/steam_metadata.json`) and
 * records, after each step, the stored entry, its compact text, the store file's text and the store
 * writes (store, op, key) the step made, so the bytes are pinned as well as the answer:
 *  - the `.bridge` schema vectors, through `readBridgeVerdict` (the zod schema is not exported): what it
 *    keeps, what it drops (undeclared members, at every level), what it refuses (an explicit null, a bad
 *    enum, a wrong type, a missing required scan member, a launch-target string over 512 code points (zod 4 counts code points; the writer's own check counts UTF-16 units),
 *    a Mono count that is not a non-negative integer, an il2cpp reason other than the one literal) and
 *    the absent and wrong-kind inputs that read as "never scanned";
 *  - every writer in the family: the launch-target write (with and without a `.bridge` record, an
 *    identical target that writes nothing, a changed working dir, the refusals, a fabricated minimal
 *    entry), the scan verdict and its clear (the retained version pool and fingerprints), the prescreen,
 *    the user route, the DRM finding, the bridge mode, the notice and identity flags;
 *  - the dual-writer interleavings (Pitfall 5, the 89-06 case shape) on one entry that also holds
 *    `mac_arch`, `mac_arch_source` and a metacritic key. The Rust owner writes a sub-record of the
 *    entry (`set_metadata_subkey`); the harness applies that write to the store file as the owner's
 *    writer does. (a) the TS whole-entry write reads the entry before that write and the sub-record is
 *    lost; (b) the TS write runs first and the sub-record write after: both survive. The race is the real
 *    one: the real writer reads through the store, and the owner write lands between that read and the
 *    writer's `set`.
 *
 * The seed (`seed.stores.steam_metadata`) carries the entry the case starts from, so the Rust replay
 * seeds the same store. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists
 * here, never from Rust); the default run recomputes and compares byte for byte. Every case runs on a
 * fresh fake HOME.
 */
import { mkdirSync, readFileSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import {
  clearBridgeScanVerdict,
  markBridgeLimitedNoticeShown,
  readBridgeModeVerdict,
  readBridgeVerdict,
  setBridgeIdentityFallback,
  setBridgeLaunchTarget,
  setBridgeNoticeAcknowledged,
  setBridgeSteamApiPrescreen,
  setBridgeUserRoute,
  writeBridgeDrmVerdict,
  writeBridgeModeVerdict,
  writeBridgeScanVerdict
} from 'backend/storeManagers/steam/bridge/bridgeVerdict'
import { createSteamStores } from 'backend/storeManagers/steam/stores'
import type { SteamStoresDeps } from 'backend/storeManagers/steam/library/installRoot'
import { createStoreRegistry } from 'backend/stores/storeRegistry'
import type { StoreFrame } from 'backend/stores/storeFrames'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'

const FAMILY = 'verdict'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
const VERDICT_FLOOR = 27

/** A synthetic app id, never a real title. */
const APP = '1000000'

type Json = Record<string, unknown>

/** The entry every case starts from unless it says otherwise: the keys the other owners write sit beside `.bridge`. */
const BASE_ENTRY: Json = {
  art_cover: '',
  art_square: '',
  extra: { reqs: [] },
  platformsCaptured: true,
  mac_arch: '64',
  mac_arch_source: 'macho',
  metacritic_score: 88,
  metacriticCaptured: true
}

const FP = {
  'drive_c/Program Files (x86)/Steam/steamapps/common/SyntheticGame/steam_api64.dll':
    { size: 1234, sha1: 'a'.repeat(40) }
}

const FULL_SCAN: Json = {
  status: 'miss',
  arch: 'x64',
  missingSymbols: ['SteamAPI_Bogus'],
  interfaceVersions: { SteamUser: 'SteamUser023' },
  stubbedInterfaces: ['SteamController'],
  shimExportSetVersion: '3',
  scannedAt: '2026-11-29T12:00:00.000Z',
  drmWrapper: 'steamstub',
  managedScan: { kind: 'mono', assemblies: 2, unservedFamilyImports: 1 },
  originalFingerprints: FP
}

const CLEAN_SCAN: Json = {
  status: 'clean',
  arch: 'x86',
  missingSymbols: [],
  interfaceVersions: {},
  stubbedInterfaces: [],
  shimExportSetVersion: '3',
  scannedAt: '2026-11-29T12:00:00.000Z'
}

const FULL_BRIDGE: Json = {
  scan: FULL_SCAN,
  steamApi: 'both',
  userRoute: 'bridge',
  noticeAcknowledgedFor: 'coverage-miss',
  limitedNoticeShown: true,
  identityFallback: false,
  launchTarget: {
    executable: 'Binaries\\Win32\\Game.exe',
    installdir: 'SyntheticGame',
    workingdir: 'Binaries'
  },
  drm: 'ceg',
  mode: 'steamclient-layer',
  interfaceVersions: { SteamUser: 'SteamUser023' },
  originalFingerprints: FP
}

/** The sub-record the Rust owner writes (Pitfall 5): a verdict a Rust install would persist. */
const OWNER_BRIDGE: Json = {
  steamApi: 'x64',
  userRoute: 'bridge',
  scan: { ...CLEAN_SCAN, arch: 'x64' }
}

const TARGET = { executable: 'Game.exe', installdir: 'SyntheticGame' }

const ascii = (n: number): string => 'a'.repeat(n)
/** `n` astral characters: two UTF-16 units each. */
const astral = (n: number): string => '\u{1F600}'.repeat(n)

const without = (value: Json, key: string): Json => {
  const { [key]: _removed, ...rest } = value
  return rest
}

// ---------------------------------------------------------------------------------------------
// The case runner's context
// ---------------------------------------------------------------------------------------------

interface Ctx {
  p: SteamBridgeOracleProfile
  deps: SteamStoresDeps
  /** Records a step with the entry, the file and the store writes after it. */
  step(op: string, input: unknown, result?: unknown): void
  /** Overwrites the stored entry (a read vector's starting point) without recording the write. */
  reseed(entry: Json | null): void
  /** Reads `bridge` through `readBridgeVerdict` and records the parsed answer (`null` when refused). */
  read(name: string, bridge: unknown, appId?: string, alsoSeed?: boolean): void
  /** The Rust owner's sub-record write, applied to the store file as the owner's writer does. */
  ownerWrite(key: string, value: unknown): void
  /** Runs `fn` with `after` fired right after the first read `fn` makes through the store. */
  racing<T>(after: () => void, fn: () => T): T
}

interface VerdictCase {
  id: string
  /** The entry the case starts from: absent means `BASE_ENTRY`, `null` means no entry at all. */
  seed?: Json | null
  run(ctx: Ctx): Promise<void> | void
}

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

const CASES: VerdictCase[] = [
  // ----- the schema, through readBridgeVerdict -----------------------------------------------
  {
    id: 'verdict--read-full-record-round-trips',
    run: (c) => {
      c.read('every declared key, every level', FULL_BRIDGE)
      c.read('a clean scan with no optional member', {
        scan: CLEAN_SCAN
      })
      c.read('each enum member of steamApi, route and mode', {
        steamApi: 'none',
        userRoute: 'bottle',
        mode: 'tcp'
      })
      c.read('an il2cpp managed scan', {
        scan: {
          ...CLEAN_SCAN,
          managedScan: { kind: 'il2cpp', reason: 'il2cpp: not scanned' }
        }
      })
      c.read('an empty bridge record', {})
    }
  },
  {
    id: 'verdict--read-unknown-members-dropped',
    run: (c) => {
      // The non-strict zod objects strip undeclared keys on read (Pitfall 2), at every level.
      c.read('top level', { steamApi: 'x86', futureKey: 1 })
      c.read('inside scan', { scan: { ...CLEAN_SCAN, futureKey: true } })
      c.read('inside managedScan mono', {
        scan: {
          ...CLEAN_SCAN,
          managedScan: {
            kind: 'mono',
            assemblies: 1,
            unservedFamilyImports: 0,
            futureKey: 'x'
          }
        }
      })
      c.read('inside launchTarget', {
        launchTarget: { ...TARGET, futureKey: 'x' }
      })
      c.read('inside a fingerprint entry', {
        originalFingerprints: { 'a/b.dll': { size: 1, sha1: 'x', extra: 2 } }
      })
    }
  },
  {
    id: 'verdict--read-absent-and-wrong-kinds-read-as-never-scanned',
    run: (c) => {
      c.read('a non-numeric app id', FULL_BRIDGE, 'not-numeric', true)
      c.read('an empty app id', FULL_BRIDGE, '')
      c.read('an app id with no entry', FULL_BRIDGE, '2000000')
      c.reseed(without(BASE_ENTRY, 'mac_arch'))
      c.step(
        'readBridgeVerdict',
        { name: 'an entry with no bridge member', appId: APP },
        readBridgeVerdict(c.deps, APP) ?? null
      )
      c.read('a bridge record that is null', null)
      c.read('a bridge record that is a string', 'x86')
      c.read('a bridge record that is a number', 1)
      c.read('a bridge record that is an array', [FULL_BRIDGE])
      c.read('a bridge record that is false', false)
    }
  },
  {
    id: 'verdict--read-explicit-null-optionals-refused',
    run: (c) => {
      // `.optional()` admits absence, never `null`: the whole record reads as never scanned.
      for (const key of [
        'scan',
        'steamApi',
        'userRoute',
        'noticeAcknowledgedFor',
        'limitedNoticeShown',
        'identityFallback',
        'launchTarget',
        'drm',
        'mode',
        'interfaceVersions',
        'originalFingerprints'
      ]) {
        c.read(`${key} is null`, { ...FULL_BRIDGE, [key]: null })
      }
      for (const key of ['drmWrapper', 'managedScan', 'originalFingerprints']) {
        c.read(`scan.${key} is null`, {
          scan: { ...FULL_SCAN, [key]: null }
        })
      }
      c.read('launchTarget.workingdir is null', {
        launchTarget: { ...TARGET, workingdir: null }
      })
    }
  },
  {
    id: 'verdict--read-bad-enums-refused',
    run: (c) => {
      c.read('steamApi arm', { steamApi: 'arm' })
      c.read('steamApi is the empty string', { steamApi: '' })
      c.read('userRoute other', { userRoute: 'other' })
      c.read('userRoute with a different case', { userRoute: 'Bridge' })
      c.read('drm steamstub', { drm: 'steamstub' })
      c.read('mode tcp2', { mode: 'tcp2' })
      c.read('scan.status maybe', { scan: { ...CLEAN_SCAN, status: 'maybe' } })
      c.read('scan.arch arm64', { scan: { ...CLEAN_SCAN, arch: 'arm64' } })
      c.read('scan.drmWrapper ceg', {
        scan: { ...CLEAN_SCAN, drmWrapper: 'ceg' }
      })
      c.read('scan.managedScan.kind jvm', {
        scan: { ...CLEAN_SCAN, managedScan: { kind: 'jvm' } }
      })
    }
  },
  {
    id: 'verdict--read-wrong-types-refused',
    run: (c) => {
      c.read('noticeAcknowledgedFor a number', { noticeAcknowledgedFor: 5 })
      c.read('limitedNoticeShown a string', { limitedNoticeShown: 'yes' })
      c.read('identityFallback a number', { identityFallback: 1 })
      c.read('interfaceVersions with a number value', {
        interfaceVersions: { SteamUser: 23 }
      })
      c.read('interfaceVersions an array', { interfaceVersions: ['x'] })
      c.read('scan.missingSymbols a string', {
        scan: { ...CLEAN_SCAN, missingSymbols: 'x' }
      })
      c.read('scan.missingSymbols with a number', {
        scan: { ...CLEAN_SCAN, missingSymbols: [1] }
      })
      c.read('scan.scannedAt a number', {
        scan: { ...CLEAN_SCAN, scannedAt: 5 }
      })
      c.read('originalFingerprints with a string size', {
        originalFingerprints: { 'a/b.dll': { size: '1', sha1: 'x' } }
      })
      c.read('originalFingerprints missing sha1', {
        originalFingerprints: { 'a/b.dll': { size: 1 } }
      })
    }
  },
  {
    id: 'verdict--read-scan-missing-required-member-refused',
    run: (c) => {
      for (const key of [
        'status',
        'arch',
        'missingSymbols',
        'interfaceVersions',
        'stubbedInterfaces',
        'shimExportSetVersion',
        'scannedAt'
      ]) {
        c.read(`scan without ${key}`, { scan: without(CLEAN_SCAN, key) })
      }
    }
  },
  {
    id: 'verdict--read-launch-target-length-limits',
    run: (c) => {
      // `z.string().min(1).max(512)`: 512 passes, 513 refuses, the empty string refuses. Zod 4 counts code points, not
      // UTF-16 units: an astral character is one, so 257 of them (514 units) still hold and 513 of them do not.
      c.read('executable at 512 units', {
        launchTarget: { executable: ascii(512), installdir: 'G' }
      })
      c.read('executable at 513 units', {
        launchTarget: { executable: ascii(513), installdir: 'G' }
      })
      c.read('executable empty', {
        launchTarget: { executable: '', installdir: 'G' }
      })
      c.read('installdir at 512 units', {
        launchTarget: { executable: 'a.exe', installdir: ascii(512) }
      })
      c.read('installdir at 513 units', {
        launchTarget: { executable: 'a.exe', installdir: ascii(513) }
      })
      c.read('installdir empty', {
        launchTarget: { executable: 'a.exe', installdir: '' }
      })
      c.read('workingdir at 512 units', {
        launchTarget: { ...TARGET, workingdir: ascii(512) }
      })
      c.read('workingdir at 513 units', {
        launchTarget: { ...TARGET, workingdir: ascii(513) }
      })
      c.read('workingdir empty', {
        launchTarget: { ...TARGET, workingdir: '' }
      })
      c.read('256 astral characters, 512 UTF-16 units', {
        launchTarget: { executable: astral(256), installdir: 'G' }
      })
      c.read(
        '257 astral characters, 514 UTF-16 units: zod 4 counts code points, so it holds',
        {
          launchTarget: { executable: astral(257), installdir: 'G' }
        }
      )
      c.read('512 astral characters, 1024 UTF-16 units', {
        launchTarget: { executable: astral(512), installdir: 'G' }
      })
      c.read('513 astral characters, 1026 UTF-16 units', {
        launchTarget: { executable: astral(513), installdir: 'G' }
      })
      c.read('installdir missing', { launchTarget: { executable: 'a.exe' } })
      c.read('executable missing', { launchTarget: { installdir: 'G' } })
      c.read('executable a number', {
        launchTarget: { executable: 5, installdir: 'G' }
      })
    }
  },
  {
    id: 'verdict--read-mono-count-must-be-a-non-negative-integer',
    run: (c) => {
      const mono = (assemblies: unknown, unserved: unknown): Json => ({
        scan: {
          ...CLEAN_SCAN,
          managedScan: {
            kind: 'mono',
            assemblies,
            unservedFamilyImports: unserved
          }
        }
      })
      c.read('zero and zero', mono(0, 0))
      c.read('three and one', mono(3, 1))
      c.read('assemblies negative', mono(-1, 0))
      c.read('assemblies fractional', mono(1.5, 0))
      c.read('assemblies a string', mono('3', 0))
      c.read('assemblies null', mono(null, 0))
      c.read('unserved negative', mono(1, -1))
      c.read('unserved fractional', mono(1, 2.5))
      c.read('unserved missing', {
        scan: {
          ...CLEAN_SCAN,
          managedScan: { kind: 'mono', assemblies: 1 }
        }
      })
      c.read('il2cpp with the one reason literal', {
        scan: {
          ...CLEAN_SCAN,
          managedScan: { kind: 'il2cpp', reason: 'il2cpp: not scanned' }
        }
      })
      c.read('il2cpp with another reason', {
        scan: {
          ...CLEAN_SCAN,
          managedScan: { kind: 'il2cpp', reason: 'not scanned' }
        }
      })
      c.read('il2cpp with no reason', {
        scan: { ...CLEAN_SCAN, managedScan: { kind: 'il2cpp' } }
      })
    }
  },
  {
    id: 'verdict--read-mode-verdict-and-the-bare-mode-reader',
    run: (c) => {
      c.reseed({ ...BASE_ENTRY, bridge: { mode: 'steamclient-layer' } })
      c.step(
        'readBridgeModeVerdict',
        { appId: APP },
        readBridgeModeVerdict(c.deps, APP) ?? null
      )
      c.reseed({ ...BASE_ENTRY, bridge: { mode: 'bogus' } })
      c.step(
        'readBridgeModeVerdict',
        { appId: APP, name: 'a refused record reads as no mode' },
        readBridgeModeVerdict(c.deps, APP) ?? null
      )
      c.reseed({ ...BASE_ENTRY })
      c.step(
        'readBridgeModeVerdict',
        { appId: APP, name: 'no bridge record' },
        readBridgeModeVerdict(c.deps, APP) ?? null
      )
    }
  },

  // ----- the launch-target write -------------------------------------------------------------
  {
    id: 'verdict--write-launch-target-on-an-entry-with-no-bridge-record',
    run: (c) => {
      c.step(
        'setBridgeLaunchTarget',
        { appId: APP, target: TARGET },
        setBridgeLaunchTarget(c.deps, APP, TARGET) ?? null
      )
    }
  },
  {
    id: 'verdict--write-launch-target-keeps-every-other-bridge-key',
    seed: {
      ...BASE_ENTRY,
      bridge: { ...FULL_BRIDGE, launchTarget: undefined }
    },
    run: (c) => {
      const target = { ...TARGET, workingdir: 'Binaries' }
      c.step(
        'setBridgeLaunchTarget',
        { appId: APP, target },
        setBridgeLaunchTarget(c.deps, APP, target) ?? null
      )
    }
  },
  {
    id: 'verdict--write-launch-target-identical-target-writes-nothing',
    run: (c) => {
      c.step(
        'setBridgeLaunchTarget',
        { appId: APP, target: TARGET },
        setBridgeLaunchTarget(c.deps, APP, TARGET) ?? null
      )
      c.step(
        'setBridgeLaunchTarget',
        { appId: APP, target: TARGET, name: 'the same target again' },
        setBridgeLaunchTarget(c.deps, APP, TARGET) ?? null
      )
    }
  },
  {
    id: 'verdict--write-launch-target-a-changed-field-rewrites',
    run: (c) => {
      const target = { ...TARGET, workingdir: 'Bin' }
      for (const [name, next] of [
        ['the first target', target],
        ['a changed executable', { ...target, executable: 'Other.exe' }],
        ['a changed installdir', { ...target, installdir: 'Other' }],
        ['a changed working dir', { ...target, workingdir: 'Bin2' }],
        ['the working dir dropped', { ...TARGET }]
      ] as const) {
        c.step(
          'setBridgeLaunchTarget',
          { appId: APP, name, target: next },
          setBridgeLaunchTarget(c.deps, APP, next) ?? null
        )
      }
    }
  },
  {
    id: 'verdict--write-launch-target-refusals-leave-the-store-alone',
    run: (c) => {
      const attempts: Array<[string, string, Json]> = [
        ['a non-numeric app id', 'not-numeric', TARGET],
        ['an empty executable', APP, { ...TARGET, executable: '' }],
        ['an empty installdir', APP, { ...TARGET, installdir: '' }],
        ['an empty working dir', APP, { ...TARGET, workingdir: '' }],
        [
          'an executable at 513 units',
          APP,
          { ...TARGET, executable: ascii(513) }
        ],
        [
          'an installdir at 513 units',
          APP,
          { ...TARGET, installdir: ascii(513) }
        ],
        [
          'a working dir at 513 units',
          APP,
          { ...TARGET, workingdir: ascii(513) }
        ],
        [
          'an executable of 257 astral characters, 514 UTF-16 units: the writer counts units, the reader code points',
          APP,
          { ...TARGET, executable: astral(257) }
        ],
        [
          'an executable at 512 units is accepted',
          APP,
          { ...TARGET, executable: ascii(512) }
        ]
      ]
      for (const [name, appId, target] of attempts) {
        c.step(
          'setBridgeLaunchTarget',
          { appId, name, target },
          setBridgeLaunchTarget(
            c.deps,
            appId,
            target as { executable: string; installdir: string }
          ) ?? null
        )
      }
    }
  },
  {
    id: 'verdict--write-launch-target-fabricates-a-minimal-entry-when-none-exists',
    seed: null,
    run: (c) => {
      c.step(
        'setBridgeLaunchTarget',
        { appId: APP, target: TARGET },
        setBridgeLaunchTarget(c.deps, APP, TARGET) ?? null
      )
    }
  },

  // ----- the other writers -------------------------------------------------------------------
  {
    id: 'verdict--write-scan-verdict-replaces-scan-keeps-the-rest',
    seed: { ...BASE_ENTRY, bridge: { steamApi: 'x86', userRoute: 'bottle' } },
    run: (c) => {
      c.step(
        'writeBridgeScanVerdict',
        { appId: APP, scan: CLEAN_SCAN },
        writeBridgeScanVerdict(c.deps, APP, CLEAN_SCAN as never) ?? null
      )
      c.step(
        'writeBridgeScanVerdict',
        {
          appId: APP,
          name: 'a second verdict replaces the first',
          scan: FULL_SCAN
        },
        writeBridgeScanVerdict(c.deps, APP, FULL_SCAN as never) ?? null
      )
      c.step(
        'writeBridgeScanVerdict',
        { appId: 'not-numeric', scan: CLEAN_SCAN },
        writeBridgeScanVerdict(c.deps, 'not-numeric', CLEAN_SCAN as never) ??
          null
      )
    }
  },
  {
    id: 'verdict--write-clear-scan-retains-the-version-pool-and-fingerprints',
    seed: {
      ...BASE_ENTRY,
      bridge: { userRoute: 'bridge', steamApi: 'x64', scan: FULL_SCAN }
    },
    run: (c) => {
      c.step(
        'clearBridgeScanVerdict',
        { appId: APP },
        clearBridgeScanVerdict(c.deps, APP) ?? null
      )
      c.step(
        'clearBridgeScanVerdict',
        { appId: APP, name: 'nothing left to clear: no write' },
        clearBridgeScanVerdict(c.deps, APP) ?? null
      )
      c.step(
        'writeBridgeScanVerdict',
        { appId: APP, name: 'a scan with an empty pool', scan: CLEAN_SCAN },
        writeBridgeScanVerdict(c.deps, APP, CLEAN_SCAN as never) ?? null
      )
      c.step(
        'clearBridgeScanVerdict',
        { appId: APP, name: 'an empty pool leaves the retained one in place' },
        clearBridgeScanVerdict(c.deps, APP) ?? null
      )
      c.step(
        'clearBridgeScanVerdict',
        { appId: 'not-numeric' },
        clearBridgeScanVerdict(c.deps, 'not-numeric') ?? null
      )
    }
  },
  {
    id: 'verdict--write-clear-scan-never-fabricates-an-entry',
    seed: null,
    run: (c) => {
      c.step(
        'clearBridgeScanVerdict',
        { appId: APP },
        clearBridgeScanVerdict(c.deps, APP) ?? null
      )
    }
  },
  {
    id: 'verdict--write-steam-api-prescreen-and-user-route',
    run: (c) => {
      c.step(
        'setBridgeSteamApiPrescreen',
        { appId: APP, steamApi: 'x64' },
        setBridgeSteamApiPrescreen(c.deps, APP, 'x64') ?? null
      )
      c.step(
        'setBridgeUserRoute',
        { appId: APP, userRoute: 'bridge' },
        setBridgeUserRoute(c.deps, APP, 'bridge') ?? null
      )
      c.step(
        'setBridgeUserRoute',
        { appId: APP, name: 'removed: the key goes, never undefined' },
        setBridgeUserRoute(c.deps, APP, undefined) ?? null
      )
      c.step(
        'setBridgeSteamApiPrescreen',
        { appId: 'not-numeric', steamApi: 'x64' },
        setBridgeSteamApiPrescreen(c.deps, 'not-numeric', 'x64') ?? null
      )
    }
  },
  {
    id: 'verdict--write-drm-verdict-set-remove-and-the-no-op-removal',
    run: (c) => {
      c.step(
        'writeBridgeDrmVerdict',
        {
          appId: APP,
          name: 'removal with nothing stored: no write',
          drm: null
        },
        writeBridgeDrmVerdict(c.deps, APP, undefined) ?? null
      )
      c.step(
        'writeBridgeDrmVerdict',
        { appId: APP, drm: 'ceg' },
        writeBridgeDrmVerdict(c.deps, APP, 'ceg') ?? null
      )
      c.step(
        'writeBridgeDrmVerdict',
        { appId: APP, name: 'removed', drm: null },
        writeBridgeDrmVerdict(c.deps, APP, undefined) ?? null
      )
    }
  },
  {
    id: 'verdict--write-mode-verdict-unchanged-writes-nothing',
    run: (c) => {
      c.step(
        'writeBridgeModeVerdict',
        { appId: APP, mode: 'steamclient-layer' },
        writeBridgeModeVerdict(c.deps, APP, 'steamclient-layer') ?? null
      )
      c.step(
        'writeBridgeModeVerdict',
        { appId: APP, name: 'unchanged: no write', mode: 'steamclient-layer' },
        writeBridgeModeVerdict(c.deps, APP, 'steamclient-layer') ?? null
      )
      c.step(
        'writeBridgeModeVerdict',
        { appId: APP, name: 'changed', mode: 'tcp' },
        writeBridgeModeVerdict(c.deps, APP, 'tcp') ?? null
      )
    }
  },
  {
    id: 'verdict--write-notice-limited-notice-and-identity-flags',
    run: (c) => {
      c.step(
        'setBridgeNoticeAcknowledged',
        { appId: APP, reason: 'coverage-miss' },
        setBridgeNoticeAcknowledged(c.deps, APP, 'coverage-miss') ?? null
      )
      c.step(
        'markBridgeLimitedNoticeShown',
        { appId: APP },
        markBridgeLimitedNoticeShown(c.deps, APP) ?? null
      )
      c.step(
        'markBridgeLimitedNoticeShown',
        { appId: APP, name: 'already shown: no write' },
        markBridgeLimitedNoticeShown(c.deps, APP) ?? null
      )
      c.step(
        'setBridgeIdentityFallback',
        { appId: APP, identityFallback: true },
        setBridgeIdentityFallback(c.deps, APP, true) ?? null
      )
      c.step(
        'setBridgeIdentityFallback',
        { appId: APP, identityFallback: false },
        setBridgeIdentityFallback(c.deps, APP, false) ?? null
      )
    }
  },

  // ----- the dual-writer interleavings (Pitfall 5, the 89-06 case shape) ----------------------
  {
    id: 'verdict--dual-writer-ts-read-before-subrecord-write-erases-it',
    run: (c) => {
      // The TS whole-entry write read the entry; then the owner's `.bridge` sub-record write landed; then the
      // TS write ran from what it had read. The sub-record is gone.
      c.racing(
        () => c.ownerWrite('bridge', OWNER_BRIDGE),
        () =>
          c.step(
            'tsWholeEntryWriteReadBeforeSubRecordWrite',
            {
              writer: 'setBridgeLaunchTarget',
              appId: APP,
              target: TARGET,
              ownerWrote: { key: 'bridge', value: OWNER_BRIDGE }
            },
            setBridgeLaunchTarget(c.deps, APP, TARGET) ?? null
          )
      )
    }
  },
  {
    id: 'verdict--dual-writer-subrecord-write-after-ts-write-keeps-both',
    run: (c) => {
      // The TS write ran first; the owner's sub-record write came after and touched only `bridge`.
      c.step(
        'tsWholeEntryWrite',
        { writer: 'setBridgeLaunchTarget', appId: APP, target: TARGET },
        setBridgeLaunchTarget(c.deps, APP, TARGET) ?? null
      )
      c.ownerWrite('bridge', {
        launchTarget: TARGET,
        ...OWNER_BRIDGE
      })
      c.step('ownerSubRecordWrite', {
        appId: APP,
        key: 'bridge',
        value: { launchTarget: TARGET, ...OWNER_BRIDGE }
      })
    }
  },
  {
    id: 'verdict--dual-writer-ts-read-before-mac-arch-write-erases-the-verdict-keys',
    run: (c) => {
      // The owner writes the Mac arch verdict keys between the TS read and the TS write: they are lost too.
      c.racing(
        () => {
          c.ownerWrite('mac_arch', '32')
          c.ownerWrite('mac_arch_source', 'known-fix')
          c.ownerWrite('mac_arch_verified', true)
        },
        () =>
          c.step(
            'tsWholeEntryWriteReadBeforeSubKeyWrites',
            {
              writer: 'setBridgeSteamApiPrescreen',
              appId: APP,
              steamApi: 'x64',
              ownerWrote: ['mac_arch', 'mac_arch_source', 'mac_arch_verified']
            },
            setBridgeSteamApiPrescreen(c.deps, APP, 'x64') ?? null
          )
      )
    }
  },
  {
    id: 'verdict--dual-writer-ts-write-that-changes-nothing-never-clobbers',
    seed: { ...BASE_ENTRY, bridge: { launchTarget: TARGET } },
    run: (c) => {
      // An identical launch target returns before the `set`, so the owner's sub-record write survives the race.
      c.racing(
        () => c.ownerWrite('bridge', { launchTarget: TARGET, ...OWNER_BRIDGE }),
        () =>
          c.step(
            'tsWriteReadBeforeSubRecordWrite',
            {
              writer: 'setBridgeLaunchTarget',
              appId: APP,
              target: TARGET,
              ownerWrote: {
                key: 'bridge',
                value: { launchTarget: TARGET, ...OWNER_BRIDGE }
              }
            },
            setBridgeLaunchTarget(c.deps, APP, TARGET) ?? null
          )
      )
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(def: VerdictCase): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const frames: StoreFrame[] = []
    const root = createTestStoreRoot(p.userData, { recordFrames: frames })
    const stores = createSteamStores({ registry: createStoreRegistry(), root })
    const deps = { stores: { steam: stores } } as unknown as SteamStoresDeps
    const store = stores.steamMetadataStore
    const file = join(p.userData, 'store_cache', 'steam_metadata.json')

    const seed = def.seed === undefined ? BASE_ENTRY : def.seed
    if (seed !== null) store.set(APP, structuredClone(seed) as never)
    frames.splice(0)
    seedFiles(p, {})

    const readFile = (): string | null => {
      try {
        return readFileSync(file, 'utf8')
      } catch {
        return null
      }
    }
    const snapshot = (): Json => {
      const fileText = readFile()
      const doc = fileText === null ? {} : (JSON.parse(fileText) as Json)
      const entry = (doc[APP] ?? null) as Json | null
      return {
        entry,
        entryText: entry === null ? null : JSON.stringify(entry),
        fileText,
        storeWrites: frames.splice(0).map((f) => ({
          store: f.store,
          op: f.op,
          key: f.key ?? null
        }))
      }
    }

    const steps: GoldenStep[] = []
    const ctx: Ctx = {
      p,
      deps,
      step: (op, input, result) => {
        steps.push(
          recordStep(p, op, input, { returned: result ?? null, ...snapshot() })
        )
      },
      reseed: (entry) => {
        if (entry === null) store.delete(APP)
        else store.set(APP, structuredClone(entry) as never)
        frames.splice(0)
      },
      read: (name, bridge, appId = APP, alsoSeed = false) => {
        ctx.reseed({ ...BASE_ENTRY, bridge })
        if (alsoSeed) {
          // The entry sits under the odd id too, so only the app id check can refuse it.
          store.set(appId, { ...BASE_ENTRY, bridge } as never)
          frames.splice(0)
        }
        ctx.step(
          'readBridgeVerdict',
          { name, appId, bridge },
          readBridgeVerdict(deps, appId) ?? null
        )
      },
      ownerWrite: (key, value) => {
        const text = readFile()
        const doc = (text === null ? {} : JSON.parse(text)) as Json
        const entry = (doc[APP] ?? {}) as Json
        doc[APP] = { ...entry, [key]: value }
        const stamps = (doc.__timestamp ?? {}) as Json
        doc.__timestamp = { ...stamps, [APP]: new Date().toString() }
        mkdirSync(dirname(file), { recursive: true })
        writeFileSync(file, JSON.stringify(doc, undefined, '\t'))
      },
      racing: (after, fn) => {
        const original = store.get.bind(store)
        const spy = jest.spyOn(store, 'get')
        let armed: (() => void) | null = after
        spy.mockImplementation(((key: string) => {
          const result = original(key)
          if (armed !== null) {
            const run = armed
            armed = null
            run()
          }
          return result
        }) as never)
        try {
          const out = fn()
          expect(armed).toBeNull()
          return out
        } finally {
          spy.mockRestore()
        }
      }
    }
    await def.run(ctx)

    writeOrCompareGolden(
      FAMILY,
      def.id,
      goldenCase(p, {
        family: FAMILY,
        case: def.id,
        tag: 'none',
        seed: {
          config: { appId: APP },
          stores: {
            steam_metadata: seed === null ? {} : { [APP]: seed }
          }
        },
        steps
      }),
      MODE
    )
  })
}

describe('steam bridge oracle: verdict', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('records both dual-writer interleavings and the schema edges', () => {
    for (const id of [
      'verdict--dual-writer-ts-read-before-subrecord-write-erases-it',
      'verdict--dual-writer-subrecord-write-after-ts-write-keeps-both',
      'verdict--read-launch-target-length-limits',
      'verdict--read-explicit-null-optionals-refused',
      'verdict--read-mono-count-must-be-a-non-negative-integer'
    ]) {
      expect(CASE_IDS).toContain(id)
    }
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, VERDICT_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, VERDICT_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, VERDICT_FLOOR)
  })
})
