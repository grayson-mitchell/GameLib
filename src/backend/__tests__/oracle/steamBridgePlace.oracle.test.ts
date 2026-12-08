/**
 * The Steam bridge shim-placement oracle (Phase 95-06, D-14): the golden/place family the Rust
 * `gamelib-steambridge` placement is held to ("the same placed layout as the TS goldens", SC2).
 *
 * Drives the real `placeShimForGame` (the placement body in `shimPlacement.ts` and the DRM stamp in
 * `shimGenerate.ts` / `shimDrmWrapper.ts`) on a tree seeded in a per-game bridge bottle in a fake HOME,
 * with the fake built shims from `writeBuiltShims`, and records every call with the result, the
 * rustInvoke scan calls it made and the tree manifest of the game folder after it (relative paths,
 * sizes and the sha1 of every `steam_api*.dll` and `*.gamelib-orig`), so the layout is pinned as well
 * as the answer. The paths covered:
 *  - the exe-imports branch: x86 and x64 placed, a fresh original backed up (the interface versions
 *    read from the original BEFORE the overwrite), an older GameLib shim with and without persisted
 *    versions or a restorable backup, a coverage miss, the importer PEs of the install tree, the
 *    delay-import and blocking-interface withhold rules and their refresh fallbacks, the persisted
 *    original fingerprints (unchanged, changed, absent) and the identity guard (`already-placed`);
 *  - the runtime-loaded branch (the exe imports nothing and the install tree ships a steam_api dll):
 *    x86, x64 and both, a Unity Mono title, an IL2CPP title, an AnyCPU launch exe, an Unreal stub plus
 *    Shipping layout, the x86 runner-gap withhold, an importer PE, an older shim and an up-to-date one;
 *  - `no-steam-api`, `shim-not-built` and every `error` (non-numeric appId, unsafe bottle name, an exe
 *    outside the bottle, a backup path that is a folder, a scan that fails or whose transport fails);
 *  - the DRM stamp: SteamStub `.bind` on the launch exe or an Unreal Shipping exe, CEG markers, a clean
 *    PE, scans that fail closed, a withheld result stamped, and a launch exe the containment check refuses.
 * `scan_pe_imported_dlls` is not reached by placement and is not scripted.
 *
 * Each scan channel the TS reaches (`scan_steam_api_imports`, `scan_contained_real`,
 * `scan_steamstub_section`, `scan_steam_drm`) is scripted per case with the answer the Rust scanner gives
 * for that synthetic PE, recorded in each step's `rust`; the tree and the scripted answers sit in
 * `seed.config` so the Rust replay rebuilds the same case from the golden alone. Where the walk order
 * is the filesystem's (readdir), the step sorts a run of consecutive same-channel `rust` calls by their
 * args, and the result's `shimPaths` and `restored` by path: the Rust owner sorts, it does not mimic a
 * directory order. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists here,
 * never from Rust); the default run recomputes and compares byte for byte. Every case runs on a fresh
 * fake HOME.
 */
import { relative, sep, join } from 'path'
import { rmSync } from 'fs'
import { placeShimForGame } from 'backend/storeManagers/steam/bridge/shimGenerate'
import {
  BRIDGE_SHIM64_FILENAME,
  BRIDGE_SHIM_FILENAME
} from 'backend/storeManagers/steam/bridge/shimOriginals'
import {
  seedBridgeBottle,
  treeManifest,
  writeBuiltShims
} from 'backend/testUtils/steamBridgeOracle/fixtureTrees'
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
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  buildTree,
  type TreeEntry
} from 'backend/testUtils/steamBridgeOracle/treeSpec'

const FAMILY = 'place'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
const PLACE_FLOOR = 83

/** A synthetic app id and folder name, never a real title (a case that localises a live item names its own). */
const APP_ID = '1000000'
const INSTALLDIR = 'SyntheticGame'

const X86 = 'steam_api.dll'
const X64 = 'steam_api64.dll'
const BACKUP = '.gamelib-orig'

const ORIG_X86 = 'MZ game original steam_api.dll SteamUser023'
const ORIG_X64 = 'MZ game original steam_api64.dll SteamUser023'
/** An original that carries no interface version string, so the exe's own strings decide. */
const PLAIN_X64 = 'MZ game original steam_api64.dll bytes'
const OLD_SHIM = 'MZ older GameLibSteamBridgeShim/1 shim bytes\0'
const SHIM_BYTES =
  'MZ\0\0GameLibSteamBridgeShim/2 shim bytes carried by a backup\0'

type ScanAnswer = Record<string, unknown>

const none = (): ScanAnswer => ({
  status: 'ok',
  arch: 'none',
  dll: null,
  symbols: []
})
const imports = (
  arch: 'x86' | 'x64',
  symbols: string[],
  delaySymbols?: string[]
): ScanAnswer => ({
  status: 'ok',
  arch,
  dll: arch === 'x64' ? X64 : X86,
  symbols,
  ...(delaySymbols === undefined ? {} : { delaySymbols })
})

/** The scan channels placement reaches, scripted by path relative to the game folder. */
interface PlaceScript {
  /** `scan_steam_api_imports` answers. */
  imports?: Record<string, ScanAnswer>
  /** `scan_steam_drm` answers. */
  drm?: Record<string, ScanAnswer>
  /** `scan_steamstub_section` answers. */
  steamstub?: Record<string, ScanAnswer>
  /** `scan_contained_real` answers (default: contained, `real` is the path itself). */
  contained?: Record<string, ScanAnswer>
  /** Channels whose transport rejects. */
  reject?: string[]
}

interface PlaceOver {
  appId?: string
  /** The launch exe, relative to the game folder (default `Game.exe`). */
  exe?: string
  /** The launch exe as an absolute path (an exe outside the bottle). */
  exeAbs?: string
  /** Merged over the default options; an explicit `undefined` drops a default key. */
  opts?: Record<string, unknown>
}

interface Ctx {
  p: SteamBridgeOracleProfile
  bottleDir: string
  gameDir: string
  abs(rel: string): string
  /** The persisted-fingerprint key of a shim target (its path relative to the bottle, `/`-separated). */
  key(rel: string): string
  place(over?: PlaceOver): Promise<Record<string, unknown>>
}

interface PlaceCase {
  id: string
  tag?: GateTag
  appId?: string
  installdir?: string
  tree: TreeEntry[]
  script?: PlaceScript
  /** Which built shims exist (default both). */
  shims?: { x86?: boolean; x64?: boolean }
  /** The statuses the case's place steps are expected to record, in order: the path the case names. */
  statuses: string[]
  run(ctx: Ctx): Promise<void>
}

const text = (path: string, content: string): TreeEntry => ({
  path,
  text: content
})
const exe86 = (trailingAscii?: string): TreeEntry => ({
  path: 'Game.exe',
  importPe: { plus: false, dlls: [X86], trailingAscii }
})
const exe64 = (trailingAscii?: string): TreeEntry => ({
  path: 'Game.exe',
  importPe: { plus: true, dlls: [X64], trailingAscii }
})
/** A launch exe that imports no steam_api (the runtime-loaded and the no-steam-api branches). */
const exeBare = (plus: boolean, trailingAscii?: string): TreeEntry => ({
  path: 'Game.exe',
  importPe: { plus, dlls: ['kernel32.dll'], trailingAscii }
})

const unityMono = (names: string[], constants: string): TreeEntry[] => [
  {
    path: 'Game_Data/Managed/Steamworks.NET.dll',
    managedPe: {
      moduleRefs: ['steam_api64'],
      implMaps: names.map((name) => ({ name, module: 1 }))
    },
    utf16Tail: constants
  },
  text('Game_Data/Plugins/x86_64/steam_api64.dll', ORIG_X64)
]

const COVERED_X86 = ['SteamAPI_Init', 'SteamAPI_Shutdown']
const UE_COVERED = [
  'SteamAPI_RestartAppIfNecessary',
  'SteamInternal_SteamAPI_Init',
  'SteamInternal_FindOrCreateUserInterface'
]
const UE_VERSIONS =
  'SteamUser019 SteamFriends015 SteamUtils008 STEAMHTTP_INTERFACE_VERSION003 STEAMUGC_INTERFACE_VERSION010'
const UE_SHIPPING = 'Game/Binaries/Win64/Game-Win64-Shipping.exe'
const UE_DLL =
  'Engine/Binaries/ThirdParty/Steamworks/Steamv157/Win64/steam_api64.dll'
const UE_STUB: TreeEntry = {
  path: 'Game.exe',
  importPe: { plus: true, dlls: ['kernel32.dll'] }
}
const bogusDelay = (): ScanAnswer =>
  imports('x64', [...UE_COVERED, 'SteamAPI_Bogus'], ['SteamAPI_Bogus'])

const ELEX_2026 =
  'SteamUser019 SteamFriends015 SteamUtils008 SteamController003 STEAMUGC_INTERFACE_VERSION008'
const ELEX_IMPORTS = imports('x64', [
  'SteamAPI_Init',
  'SteamInternal_CreateInterface'
])

const UNDERTALE_NAMES =
  'SteamAPI_RestartAppIfNecessary\0SteamAPI_InitSafe\0SteamAPI_GetHSteamPipe\0SteamAPI_GetHSteamUser\0SteamAPI_RunCallbacks\0'

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

const CASES: PlaceCase[] = [
  // ----- placed: the exe-imports branch ------------------------------------------------------
  {
    id: 'place--x86-placed-fresh-original-backed-up',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', ['SteamAPI_Init', 'SteamUser']) }
    },
    statuses: ['placed'],
    run: async (c) => {
      // The version string only the original carries is read before the copy overwrites it.
      await c.place()
    }
  },
  {
    id: 'place--avernum6-206060-x86-init-only-imports',
    tag: 'verified-reinstall',
    appId: '206060',
    installdir: 'Avernum 6',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: { imports: { 'Game.exe': imports('x86', ['SteamAPI_Init']) } },
    statuses: ['placed'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--x64-placed-from-the-x64-shim',
    tree: [exe64(), text(X64, ORIG_X64)],
    script: { imports: { 'Game.exe': imports('x64', COVERED_X86) } },
    statuses: ['placed'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--x86-no-original-on-disk-fresh-copy',
    tree: [exe86()],
    script: { imports: { 'Game.exe': imports('x86', COVERED_X86) } },
    statuses: ['placed'],
    run: async (c) => {
      // Nothing at the target: no backup, no fingerprint.
      await c.place()
    }
  },
  {
    id: 'place--x86-original-is-a-directory-target-unreadable',
    tree: [exe86(), { path: X86, dir: true }],
    script: { imports: { 'Game.exe': imports('x86', COVERED_X86) } },
    statuses: ['error'],
    run: async (c) => {
      await c.place()
    }
  },

  // ----- already-placed and the persisted fingerprints ---------------------------------------
  {
    id: 'place--already-placed-byte-identical-no-backup',
    tree: [exe86()],
    script: { imports: { 'Game.exe': imports('x86', COVERED_X86) } },
    statuses: ['placed', 'already-placed'],
    run: async (c) => {
      await c.place()
      // The second call is the identity no-op: no verdict, nothing rewritten.
      await c.place()
    }
  },
  {
    id: 'place--already-placed-with-persisted-fingerprints-unchanged',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', ['SteamAPI_Init', 'SteamUser']) }
    },
    statuses: ['placed', 'already-placed'],
    run: async (c) => {
      const first = await c.place()
      const verdict = first.verdict as { originalFingerprints?: unknown }
      await c.place({
        opts: { persistedOriginalFingerprints: verdict.originalFingerprints }
      })
    }
  },
  {
    id: 'place--identical-shim-new-backup-no-persisted-fingerprint-rescans',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', ['SteamAPI_Init', 'SteamUser']) }
    },
    statuses: ['placed', 'placed'],
    run: async (c) => {
      await c.place()
      // The shim is byte-identical but a backup the persisted verdict never saw sits beside it.
      await c.place()
    }
  },
  {
    id: 'place--identical-shim-fingerprint-changed-rescans',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', ['SteamAPI_Init', 'SteamUser']) }
    },
    statuses: ['placed', 'placed'],
    run: async (c) => {
      await c.place()
      await c.place({
        opts: {
          persistedOriginalFingerprints: {
            [c.key(X86)]: { size: ORIG_X86.length, sha1: '0'.repeat(40) }
          }
        }
      })
    }
  },
  {
    id: 'place--identical-shim-fingerprint-size-changed-rescans',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', ['SteamAPI_Init', 'SteamUser']) }
    },
    statuses: ['placed', 'placed'],
    run: async (c) => {
      await c.place()
      await c.place({
        opts: {
          persistedOriginalFingerprints: {
            [c.key(X86)]: { size: 1, sha1: '0'.repeat(40) }
          }
        }
      })
    }
  },

  // ----- an older GameLib shim at the target -------------------------------------------------
  {
    id: 'place--older-shim-persisted-interface-versions-used',
    tree: [exe86(), text(X86, OLD_SHIM)],
    script: {
      imports: { 'Game.exe': imports('x86', ['SteamAPI_Init', 'SteamUser']) }
    },
    statuses: ['placed'],
    run: async (c) => {
      // No original left to read: the caller's persisted verdict supplies the versions, no backup is made.
      await c.place({
        opts: { persistedInterfaceVersions: { SteamUser: 'SteamUser023' } }
      })
    }
  },
  {
    id: 'place--older-shim-no-persisted-versions-unknown-version-miss',
    tree: [exe86(), text(X86, OLD_SHIM)],
    script: { imports: { 'Game.exe': imports('x86', ['SteamUser']) } },
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--older-shim-restorable-backup-versions-read-from-backup',
    tree: [exe86(), text(X86, OLD_SHIM), text(`${X86}${BACKUP}`, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', ['SteamAPI_Init', 'SteamUser']) }
    },
    statuses: ['placed'],
    run: async (c) => {
      // The backup, not the persisted pool, is the source (the persisted pool is given and ignored).
      await c.place({
        opts: { persistedInterfaceVersions: { SteamUser: 'SteamUser999' } }
      })
    }
  },

  // ----- coverage misses ---------------------------------------------------------------------
  {
    id: 'place--placed-miss-static-uncovered-symbol',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: {
        'Game.exe': imports('x86', [
          'SteamAPI_Init',
          'SteamAPI_ISteamRemoteStorage_v016'
        ])
      }
    },
    statuses: ['placed-miss'],
    run: async (c) => {
      // Placed anyway (quick 261023-oq7): the miss is the verdict the caller persists.
      await c.place()
    }
  },
  {
    id: 'place--placed-miss-version-unknown-in-the-original',
    tree: [exe86(), text(X86, 'MZ original with no version strings at all')],
    script: { imports: { 'Game.exe': imports('x86', ['SteamUser']) } },
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--placed-miss-versions-captured-before-the-overwrite',
    tree: [exe86(), text(X86, 'orig SteamUser023 orig')],
    script: {
      imports: {
        'Game.exe': imports('x86', [
          'SteamUser',
          'SteamAPI_ISteamRemoteStorage_v016'
        ])
      }
    },
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--x64-placed-miss-uncovered-symbol',
    tree: [exe64(), text(X64, ORIG_X64)],
    script: {
      imports: {
        'Game.exe': imports('x64', [
          'SteamAPI_Init',
          'SteamAPI_NotExportedAnywhere'
        ])
      }
    },
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--non-core-null-object-families-served-placed-clean',
    tree: [exe64(UE_VERSIONS), text(X64, PLAIN_X64)],
    script: { imports: { 'Game.exe': imports('x64', UE_COVERED) } },
    statuses: ['placed'],
    run: async (c) => {
      // Families answered by the x64 null object never withhold (quick 261026-mhg).
      await c.place()
    }
  },

  {
    id: 'place--elex-2026-411300-non-core-gaps-placed-miss-gaps-named',
    appId: '411300',
    tree: [
      exeBare(true, ELEX_2026),
      text(X64, 'game-original-bytes'),
      text(`${X64}${BACKUP}`, 'game-original-bytes')
    ],
    script: { imports: { 'Game.exe': ELEX_IMPORTS } },
    statuses: ['placed-miss'],
    run: async (c) => {
      // SteamController and an old UGC version are answered by the x64 null object: placed, never withheld.
      await c.place()
    }
  },
  {
    id: 'place--elex-2026-411300-older-shim-restorable-backup-refreshed-not-restored',
    appId: '411300',
    tree: [
      exeBare(true, ELEX_2026),
      text(X64, OLD_SHIM),
      text(`${X64}${BACKUP}`, 'orig-bytes')
    ],
    script: { imports: { 'Game.exe': ELEX_IMPORTS } },
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--mixed-core-and-non-core-gaps-withheld-names-both',
    tree: [
      exeBare(
        true,
        'SteamUser019 SteamFriends016 SteamController003 SteamUtils008'
      ),
      text(X64, OLD_SHIM),
      text(`${X64}${BACKUP}`, 'orig-bytes')
    ],
    script: { imports: { 'Game.exe': ELEX_IMPORTS } },
    statuses: ['withheld'],
    run: async (c) => {
      await c.place()
    }
  },

  // ----- the importer PEs of the install tree ------------------------------------------------
  {
    id: 'place--importer-pe-uncovered-symbol-named',
    tree: [
      exe64(),
      text(X64, ORIG_X64),
      text('Engine.dll', 'MZ same-arch importer'),
      text('Other.dll', 'MZ other-arch importer')
    ],
    script: {
      imports: {
        'Game.exe': imports('x64', COVERED_X86),
        'Engine.dll': imports('x64', ['SteamAPI_Init', 'SteamAPI_Bogus']),
        'Other.dll': imports('x86', [
          'SteamAPI_Init',
          'SteamAPI_OtherArchBogus'
        ])
      }
    },
    statuses: ['placed-miss'],
    run: async (c) => {
      // The x86 importer never loads in an x64 title: only the same-arch importer's gap is named.
      await c.place()
    }
  },
  {
    id: 'place--importer-pe-covered-stays-clean',
    tree: [exe64(), text(X64, ORIG_X64), text('Engine.dll', 'MZ importer')],
    script: {
      imports: {
        'Game.exe': imports('x64', COVERED_X86),
        'Engine.dll': imports('x64', ['SteamAPI_Init'])
      }
    },
    statuses: ['placed'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--importer-scan-error-skipped-placing-continues',
    tree: [exe64(), text(X64, ORIG_X64), text('Engine.dll', 'MZ importer')],
    script: {
      imports: {
        'Game.exe': imports('x64', COVERED_X86),
        'Engine.dll': { status: 'error', error: 'importer unreadable' }
      }
    },
    statuses: ['placed'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--importer-walk-never-scans-the-backup-or-the-exe',
    tree: [
      exe64(),
      text(X64, ORIG_X64),
      text('Engine.dll', 'MZ importer'),
      text('notes.txt', 'not a PE candidate'),
      { path: 'link.dll', symlink: 'Engine.dll' }
    ],
    script: {
      imports: {
        'Game.exe': imports('x64', COVERED_X86),
        'Engine.dll': imports('x64', ['SteamAPI_Init'])
      }
    },
    statuses: ['placed', 'placed'],
    run: async (c) => {
      // The second call has a `.gamelib-orig` beside the shim: it is never a candidate.
      await c.place()
      await c.place({
        opts: { persistedInterfaceVersions: { SteamUser: 'SteamUser023' } }
      })
    }
  },

  // ----- the withhold rules and their refresh fallbacks --------------------------------------
  {
    id: 'place--withheld-delay-imported-gap-game-original-untouched',
    tree: [exe64(), text(X64, 'game-original-bytes')],
    script: {
      imports: {
        'Game.exe': imports(
          'x64',
          ['SteamAPI_Init', 'SteamAPI_Bogus'],
          ['SteamAPI_Bogus']
        )
      }
    },
    statuses: ['withheld'],
    run: async (c) => {
      // The game's own dll stays, no backup, the miss verdict names the gap.
      await c.place()
    }
  },
  {
    id: 'place--withheld-older-shim-restored-from-the-backup',
    tree: [exe64(), text(X64, OLD_SHIM), text(`${X64}${BACKUP}`, 'orig-bytes')],
    script: {
      imports: {
        'Game.exe': imports(
          'x64',
          ['SteamAPI_Init', 'SteamAPI_Bogus'],
          ['SteamAPI_Bogus']
        )
      }
    },
    statuses: ['withheld'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--delay-gap-older-shim-without-a-backup-refreshed',
    tree: [exe64(), text(X64, OLD_SHIM)],
    script: {
      imports: {
        'Game.exe': imports(
          'x64',
          ['SteamAPI_Init', 'SteamAPI_Bogus'],
          ['SteamAPI_Bogus']
        )
      }
    },
    statuses: ['placed-miss'],
    run: async (c) => {
      // No game original to fall back to: the shim is refreshed and the gap is named.
      await c.place()
    }
  },
  {
    id: 'place--delay-gap-backup-carries-shim-bytes-not-restored-refreshed',
    tree: [exe64(), text(X64, OLD_SHIM), text(`${X64}${BACKUP}`, SHIM_BYTES)],
    script: {
      imports: {
        'Game.exe': imports(
          'x64',
          ['SteamAPI_Init', 'SteamAPI_Bogus'],
          ['SteamAPI_Bogus']
        )
      }
    },
    statuses: ['placed-miss'],
    run: async (c) => {
      // A tampered backup that carries the shim marker is refused: nothing is restored.
      await c.place()
    }
  },
  {
    id: 'place--delay-gap-no-dll-on-disk-placed-miss',
    tree: [exe64()],
    script: {
      imports: {
        'Game.exe': imports(
          'x64',
          ['SteamAPI_Init', 'SteamAPI_Bogus'],
          ['SteamAPI_Bogus']
        )
      }
    },
    statuses: ['placed-miss'],
    run: async (c) => {
      // WR-11: with no steam_api on disk there is nothing to fall back to.
      await c.place()
    }
  },
  {
    id: 'place--withheld-blocking-interface-gap-core-family',
    tree: [exe64('SteamUser019 SteamFriends016'), text(X64, PLAIN_X64)],
    script: { imports: { 'Game.exe': imports('x64', UE_COVERED) } },
    statuses: ['withheld'],
    run: async (c) => {
      // Static imports all covered, a core family version the shim cannot answer: withheld.
      await c.place()
    }
  },
  {
    id: 'place--blocking-gap-no-dll-on-disk-placed-miss',
    tree: [exe64('SteamUser019 SteamFriends016')],
    script: { imports: { 'Game.exe': imports('x64', UE_COVERED) } },
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },

  // ----- the runtime-loaded branch -----------------------------------------------------------
  {
    id: 'place--runtime-loaded-x64-in-a-subfolder',
    tree: [exeBare(true), text('bin/x64/steam_api64.dll', ORIG_X64)],
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-x86-dll',
    tree: [exeBare(false), text(X86, ORIG_X86)],
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-both-dlls-each-from-its-own-source',
    tree: [
      exeBare(true),
      text(`x86/${X86}`, ORIG_X86),
      text(`x64/${X64}`, ORIG_X64)
    ],
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-current-shim-new-backup-rescans',
    tree: [exeBare(true), text(`bin/${X64}`, ORIG_X64)],
    statuses: ['placed-miss', 'placed-miss'],
    run: async (c) => {
      await c.place()
      // Every entry is a current shim, but a backup the persisted verdict never saw sits beside it.
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-older-shim-then-current-already-placed-no-downgrade',
    tree: [exeBare(true), text(`bin/${X64}`, OLD_SHIM)],
    statuses: ['placed-miss', 'already-placed'],
    run: async (c) => {
      await c.place()
      // Every entry is a current GameLib shim with no backup: never downgraded to no-steam-api, no verdict.
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-older-shim-recopied',
    tree: [exeBare(true), text(`bin/${X64}`, OLD_SHIM)],
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-current-shim-persisted-fingerprints-already-placed',
    tree: [exeBare(true), text(`bin/${X64}`, ORIG_X64)],
    statuses: ['placed-miss', 'already-placed'],
    run: async (c) => {
      const first = await c.place()
      const verdict = first.verdict as { originalFingerprints?: unknown }
      await c.place({
        opts: { persistedOriginalFingerprints: verdict.originalFingerprints }
      })
    }
  },
  {
    id: 'place--runtime-loaded-importer-pe-covers-clean-placed',
    tree: [
      exeBare(true),
      text(`x64/${X64}`, ORIG_X64),
      text('x64/Engine.dll', 'MZ importer')
    ],
    script: {
      imports: { 'x64/Engine.dll': imports('x64', ['SteamAPI_Init']) }
    },
    statuses: ['placed'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-importer-pe-uncovered-symbol-named',
    tree: [
      exeBare(true),
      text(`x64/${X64}`, ORIG_X64),
      text('x64/Engine.dll', 'MZ importer'),
      text('Engine.dll', 'MZ x86 importer')
    ],
    script: {
      imports: {
        'x64/Engine.dll': imports('x64', ['SteamAPI_Init', 'SteamAPI_Bogus']),
        'Engine.dll': imports('x86', ['SteamInternal_SteamAPI_Init'])
      }
    },
    statuses: ['placed-miss'],
    run: async (c) => {
      // The Grim Dawn shape: the importer's uncovered symbol is named, not the runtime-loaded marker.
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-x64-shim-not-built',
    tree: [exeBare(true), text(`bin/${X64}`, ORIG_X64)],
    shims: { x64: false },
    statuses: ['shim-not-built'],
    run: async (c) => {
      // Nothing is copied before the missing source is found.
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-install-root-outside-the-bottle-falls-back-to-the-exe-dir',
    tree: [
      exeBare(true),
      text(X64, ORIG_X64),
      { base: 'home', path: 'outside/steam_api.dll', text: 'MZ outside' }
    ],
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place({ opts: { gameInstallRoot: join(c.p.home, 'outside') } })
    }
  },
  {
    id: 'place--runtime-loaded-backup-is-a-directory-aborts',
    tree: [
      exeBare(true),
      text(`bin/${X64}`, ORIG_X64),
      { path: `bin/${X64}${BACKUP}`, dir: true }
    ],
    statuses: ['error'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-x86-runner-gap-withheld',
    tree: [
      exeBare(false, UNDERTALE_NAMES),
      text(X86, `MZ\0${UNDERTALE_NAMES}SteamAPI_WriteMiniDump\0`)
    ],
    statuses: ['withheld'],
    run: async (c) => {
      // The undertale shape: a 32-bit runner resolving SteamAPI_* by name from the game's own dll.
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-x86-runner-gap-restores-a-placed-shim',
    tree: [
      exeBare(false, UNDERTALE_NAMES),
      text(X86, OLD_SHIM),
      text(`${X86}${BACKUP}`, `MZ\0${UNDERTALE_NAMES}SteamAPI_WriteMiniDump\0`)
    ],
    statuses: ['withheld'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--runtime-loaded-x86-runner-needs-only-served-names-placed',
    tree: [
      exeBare(false, 'SteamAPI_RestartAppIfNecessary\0SteamAPI_RunCallbacks\0'),
      text(X86, 'MZ\0SteamAPI_RestartAppIfNecessary\0SteamAPI_RunCallbacks\0')
    ],
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },

  // ----- the runtime-loaded branch: managed titles and AnyCPU --------------------------------
  {
    id: 'place--planet-crafter-1284190-unity-x64-mono-managed',
    tag: 'verified-reinstall',
    appId: '1284190',
    installdir: 'Planet Crafter',
    tree: [
      exeBare(true),
      ...unityMono(
        ['SteamAPI_Init', 'SteamAPI_ISteamUser_GetSteamID'],
        'SteamUser023\0'
      )
    ],
    statuses: ['placed'],
    run: async (c) => {
      // The Unity x64 title: the Mono assembly's DllImports reach coverage, the managed scan is recorded.
      await c.place()
    }
  },
  {
    id: 'place--unity-mono-unserved-family-counted-never-named',
    tree: [
      exeBare(true),
      ...unityMono(
        [
          'SteamAPI_Init',
          'SteamAPI_ISteamUser_GetSteamID',
          'SteamAPI_ISteamUser_Bogus',
          'SteamAPI_ISteamGameCoordinator_SendMessage'
        ],
        'SteamUser023\0'
      )
    ],
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--unity-il2cpp-keeps-the-runtime-loaded-marker',
    tree: [
      exeBare(true),
      text('GameAssembly.dll', 'MZ il2cpp game assembly'),
      text('Game_Data/Plugins/x86_64/steam_api64.dll', ORIG_X64)
    ],
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--anycpu-managed-launch-exe-places-x64',
    tree: [
      {
        path: 'Game.exe',
        managedPe: { machine: 0x14c, clrFlags: 0x1 }
      },
      text(X64, ORIG_X64)
    ],
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--x86-required-managed-launch-exe-keeps-x86',
    tree: [
      {
        path: 'Game.exe',
        managedPe: { machine: 0x14c, clrFlags: 0x20001 }
      },
      text(X86, ORIG_X86),
      text(X64, ORIG_X64)
    ],
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },

  // ----- the Unreal stub plus Shipping layout ------------------------------------------------
  {
    id: 'place--unreal-engine-steamworks-dll-covered-by-the-shipping-exe',
    tree: [UE_STUB, text(UE_SHIPPING, 'shipping-exe'), text(UE_DLL, ORIG_X64)],
    script: { imports: { [UE_SHIPPING]: imports('x64', UE_COVERED) } },
    statuses: ['placed'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--unreal-uncovered-shipping-symbol-named',
    tree: [UE_STUB, text(UE_SHIPPING, 'shipping-exe'), text(UE_DLL, ORIG_X64)],
    script: {
      imports: {
        [UE_SHIPPING]: imports('x64', [...UE_COVERED, 'SteamAPI_Bogus'])
      }
    },
    statuses: ['placed-miss'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--unreal-manor-lords-shape-withheld-delay-imports',
    tree: [
      UE_STUB,
      text(UE_SHIPPING, 'SteamUser019 SteamFriends016 SteamUtils008'),
      text(UE_DLL, 'plain-game-dll')
    ],
    script: {
      imports: {
        [UE_SHIPPING]: imports(
          'x64',
          [
            'SteamAPI_Init',
            'SteamInternal_FindOrCreateUserInterface',
            'SteamAPI_ISteamGameCoordinator_SendMessage'
          ],
          ['SteamAPI_ISteamGameCoordinator_SendMessage']
        )
      }
    },
    statuses: ['withheld'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--unreal-withheld-older-shim-restored-from-the-backup',
    tree: [
      UE_STUB,
      text(UE_SHIPPING, 'SteamUser019 SteamFriends015'),
      text(UE_DLL, 'GameLibSteamBridgeShim old'),
      text(`${UE_DLL}${BACKUP}`, 'orig-bytes')
    ],
    script: { imports: { [UE_SHIPPING]: bogusDelay() } },
    statuses: ['withheld'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--unreal-steamworks-folder-absent-no-dll-no-steam-api',
    tree: [
      UE_STUB,
      text(UE_SHIPPING, 'shipping-exe'),
      { path: 'Engine/Binaries', dir: true }
    ],
    script: { imports: { [UE_SHIPPING]: imports('x64', UE_COVERED) } },
    statuses: ['no-steam-api'],
    run: async (c) => {
      await c.place()
    }
  },

  // ----- no-steam-api ------------------------------------------------------------------------
  {
    id: 'place--no-steam-api-install-root-walk-finds-nothing',
    tree: [exeBare(false), text('data/readme.txt', 'nothing to place')],
    statuses: ['no-steam-api'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--no-steam-api-an-existing-backup-is-not-a-dll',
    tree: [exeBare(false), text(`${X86}${BACKUP}`, ORIG_X86)],
    statuses: ['no-steam-api'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--no-steam-api-dll-beyond-the-walk-depth',
    tree: [exeBare(false), text(`a/b/c/d/e/${X86}`, ORIG_X86)],
    statuses: ['no-steam-api'],
    run: async (c) => {
      await c.place()
    }
  },

  // ----- shim-not-built ----------------------------------------------------------------------
  {
    id: 'place--x86-shim-not-built-dev-time-state',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: { imports: { 'Game.exe': imports('x86', COVERED_X86) } },
    shims: { x86: false },
    statuses: ['shim-not-built'],
    run: async (c) => {
      // The missing-source check runs before the identity check: the game's dll is untouched.
      await c.place()
    }
  },
  {
    id: 'place--x64-shim-not-built-with-a-dll-already-at-the-target',
    tree: [exe64(), text(X64, ORIG_X64)],
    script: { imports: { 'Game.exe': imports('x64', COVERED_X86) } },
    shims: { x64: false },
    statuses: ['shim-not-built'],
    run: async (c) => {
      await c.place()
    }
  },

  // ----- error -------------------------------------------------------------------------------
  {
    id: 'place--error-non-numeric-app-id',
    tree: [exe86(), text(X86, ORIG_X86)],
    statuses: ['error'],
    run: async (c) => {
      // Rejected before any scan, copy or DRM read.
      await c.place({ appId: 'not-numeric' })
    }
  },
  {
    id: 'place--error-unsafe-bottle-name',
    tree: [exe86(), text(X86, ORIG_X86)],
    statuses: ['error', 'error'],
    run: async (c) => {
      await c.place({ opts: { bottleName: '../escape' } })
      await c.place({ opts: { bottleName: 'a/b' } })
    }
  },
  {
    id: 'place--error-exe-outside-the-bottle',
    tree: [{ base: 'home', path: 'outside/Game.exe', text: 'MZ outside' }],
    statuses: ['error'],
    run: async (c) => {
      // Rejected before the filesystem is touched: no scan reads an out-of-bottle path.
      await c.place({ exeAbs: join(c.p.home, 'outside', 'Game.exe') })
    }
  },
  {
    id: 'place--error-exe-dot-dot-escape-lexically-outside-the-bottle',
    tree: [exe86()],
    statuses: ['error'],
    run: async (c) => {
      await c.place({ exeAbs: join(c.bottleDir, '..', 'Other', 'Game.exe') })
    }
  },
  {
    id: 'place--error-backup-path-is-a-directory',
    tree: [
      exe86(),
      text(X86, ORIG_X86),
      { path: `${X86}${BACKUP}`, dir: true }
    ],
    script: { imports: { 'Game.exe': imports('x86', COVERED_X86) } },
    statuses: ['error'],
    run: async (c) => {
      // Aborts with the original target left in place.
      await c.place()
    }
  },
  {
    id: 'place--error-backup-path-is-a-symlink',
    tree: [
      exe86(),
      text(X86, ORIG_X86),
      text('keep/real.bin', 'must never be written through'),
      { path: `${X86}${BACKUP}`, symlink: 'keep/real.bin' }
    ],
    script: { imports: { 'Game.exe': imports('x86', COVERED_X86) } },
    statuses: ['error'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--error-scan-reports-an-error',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: {
        'Game.exe': {
          status: 'error',
          error: 'both steam_api headings present'
        }
      }
    },
    statuses: ['error'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--error-scan-transport-fails-closed',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: { reject: ['scan_steam_api_imports'] },
    statuses: ['error'],
    run: async (c) => {
      await c.place()
    }
  },

  // ----- a backup that already carries shim bytes --------------------------------------------
  {
    id: 'place--backup-carrying-shim-bytes-overwritten-by-a-fresh-original',
    tree: [exe86(), text(X86, ORIG_X86), text(`${X86}${BACKUP}`, SHIM_BYTES)],
    script: {
      imports: { 'Game.exe': imports('x86', ['SteamAPI_Init', 'SteamUser']) }
    },
    statuses: ['placed'],
    run: async (c) => {
      // The backup call copies a non-shim target over an old backup, whatever bytes it carried.
      await c.place()
    }
  },

  // ----- the DRM stamp -----------------------------------------------------------------------
  {
    id: 'place--drm-steamstub-bind-on-the-launch-exe',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', ['SteamAPI_Init', 'SteamUser']) },
      steamstub: { 'Game.exe': { drmWrapper: 'steamstub', readError: null } },
      drm: {
        'Game.exe': {
          parsed: true,
          cegMarkers: [],
          hasBindSection: true,
          readError: null
        }
      }
    },
    statuses: ['placed', 'already-placed'],
    run: async (c) => {
      // The stamp lands on the result and its verdict; the second call is already-placed and still stamped.
      const first = await c.place()
      await c.place({
        opts: {
          persistedOriginalFingerprints: (
            first.verdict as { originalFingerprints?: unknown }
          ).originalFingerprints
        }
      })
    }
  },
  {
    id: 'place--drm-ceg-markers-xcom-200510-dead-end',
    tag: 'ceg-dead-end',
    appId: '200510',
    installdir: 'XCom',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', COVERED_X86) },
      drm: {
        'Game.exe': {
          parsed: true,
          cegMarkers: ['STEAM_SPLIT_GUID', 'STEAM_GUIDD'],
          hasBindSection: false,
          readError: null
        }
      }
    },
    statuses: ['placed'],
    run: async (c) => {
      // A CEG exe keeps its normal status (the shim is still placed) and carries the signal.
      await c.place()
    }
  },
  {
    id: 'place--drm-unreal-shipping-exe-carries-bind',
    tree: [UE_STUB, text(UE_SHIPPING, 'shipping-exe'), text(UE_DLL, ORIG_X64)],
    script: {
      imports: { [UE_SHIPPING]: imports('x64', UE_COVERED) },
      steamstub: {
        [UE_SHIPPING]: { drmWrapper: 'steamstub', readError: null }
      },
      drm: {
        [UE_SHIPPING]: {
          parsed: true,
          cegMarkers: [],
          hasBindSection: true,
          readError: null
        }
      }
    },
    statuses: ['placed'],
    run: async (c) => {
      // Gap 11: UE titles carry `.bind` on the Shipping exe, not the bootstrap; the stamp and the CEG read follow it.
      await c.place()
    }
  },
  {
    id: 'place--drm-clean-pe-carries-drm-null',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: { imports: { 'Game.exe': imports('x86', COVERED_X86) } },
    statuses: ['placed', 'already-placed'],
    run: async (c) => {
      const first = await c.place()
      await c.place({
        opts: {
          persistedOriginalFingerprints: (
            first.verdict as { originalFingerprints?: unknown }
          ).originalFingerprints
        }
      })
    }
  },
  {
    id: 'place--drm-non-pe-exe-carries-no-drm-key',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', COVERED_X86) },
      drm: {
        'Game.exe': {
          parsed: false,
          cegMarkers: [],
          hasBindSection: false,
          readError: null
        }
      }
    },
    statuses: ['placed'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--drm-unreadable-exe-carries-no-drm-key',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', COVERED_X86) },
      steamstub: { 'Game.exe': { drmWrapper: null, readError: 'short read' } },
      drm: {
        'Game.exe': {
          parsed: false,
          cegMarkers: [],
          hasBindSection: false,
          readError: 'short read'
        }
      }
    },
    statuses: ['placed'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--drm-every-scan-rejects-fails-closed-no-stamp',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', COVERED_X86) },
      reject: [
        'scan_steamstub_section',
        'scan_steam_drm',
        'scan_contained_real'
      ]
    },
    statuses: ['placed'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--drm-withheld-result-is-stamped-steamstub',
    tree: [exe64(), text(X64, 'game-original-bytes')],
    script: {
      imports: {
        'Game.exe': imports(
          'x64',
          ['SteamAPI_Init', 'SteamAPI_Bogus'],
          ['SteamAPI_Bogus']
        )
      },
      steamstub: { 'Game.exe': { drmWrapper: 'steamstub', readError: null } }
    },
    statuses: ['withheld'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--drm-no-steam-api-verdict-is-stamped-steamstub',
    tree: [exeBare(false)],
    script: {
      steamstub: { 'Game.exe': { drmWrapper: 'steamstub', readError: null } }
    },
    statuses: ['no-steam-api'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--drm-launch-exe-escapes-the-game-folder-no-wrapper-read',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', COVERED_X86) },
      contained: { 'Game.exe': { real: null, reason: 'escapes' } },
      steamstub: { 'Game.exe': { drmWrapper: 'steamstub', readError: null } }
    },
    statuses: ['placed'],
    run: async (c) => {
      // The containment check refuses the exe, so the steamstub section is never read for it.
      await c.place()
    }
  },
  {
    id: 'place--drm-game-folder-unresolvable',
    tree: [exe86(), text(X86, ORIG_X86)],
    script: {
      imports: { 'Game.exe': imports('x86', COVERED_X86) },
      contained: { 'Game.exe': { real: null, reason: 'root-unresolvable' } }
    },
    statuses: ['placed'],
    run: async (c) => {
      await c.place()
    }
  },
  {
    id: 'place--drm-error-results-never-read-the-exe',
    tree: [exe86(), text(X86, ORIG_X86)],
    statuses: ['error'],
    run: async (c) => {
      // `rust` stays empty on an error result: the DRM scans run only after validation passed.
      await c.place({ appId: 'not-numeric' })
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

/** A run of consecutive same-channel rust calls is sorted by args: a walk's order is the filesystem's. */
function canonRust(calls: GoldenStep['rust']): GoldenStep['rust'] {
  const out: GoldenStep['rust'] = []
  let i = 0
  while (i < calls.length) {
    let j = i
    while (j < calls.length && calls[j]?.channel === calls[i]?.channel) j++
    out.push(
      ...calls
        .slice(i, j)
        .sort((a, b) =>
          JSON.stringify(a.args) < JSON.stringify(b.args)
            ? -1
            : JSON.stringify(a.args) > JSON.stringify(b.args)
              ? 1
              : 0
        )
    )
    i = j
  }
  return out
}

/** The result with its path lists sorted (`shimPaths`, `restored`: the walk order is the filesystem's) and an OS error reduced to its code. */
function canonResult(result: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = { ...result }
  // An error carrying the OS's own words is recorded by its code: the Rust owner cannot reproduce a Node message.
  if (typeof out.error === 'string') {
    out.error = out.error.replace(/Error: (E[A-Z]+): [\s\S]*$/, 'Error: <$1>')
  }
  for (const key of ['shimPaths', 'restored']) {
    const value = out[key]
    if (Array.isArray(value)) out[key] = [...(value as string[])].sort()
  }
  return out
}

async function runCase(def: PlaceCase): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const appId = def.appId ?? APP_ID
    const installdir = def.installdir ?? INSTALLDIR
    const bottle = seedBridgeBottle(p.home, appId, { installdir })
    buildTree(p.home, bottle.gameDir, def.tree)
    const shims = writeBuiltShims(p.home)
    const built = { x86: def.shims?.x86 ?? true, x64: def.shims?.x64 ?? true }
    if (!built.x86) rmSync(shims.shimSourcePath)
    if (!built.x64) rmSync(shims.shim64SourcePath)
    // The seeded tree is the baseline the first step's `files.created` diffs against.
    seedFiles(p, {})

    const rel = (abs: string): string =>
      relative(bottle.gameDir, abs).split(sep).join('/')
    const script = def.script ?? {}
    const rejecting = new Set(script.reject ?? [])
    const answer = (
      channel: string,
      table: Record<string, ScanAnswer> | undefined,
      field: 'exePath' | 'path',
      fallback: (args: Record<string, string>) => ScanAnswer
    ): void => {
      p.scriptRust(channel, (args: unknown[]) => {
        if (rejecting.has(channel)) throw new Error(`${channel} transport down`)
        const a = args[0] as Record<string, string>
        return table?.[rel(a[field] ?? '')] ?? fallback(a)
      })
    }
    answer('scan_steam_api_imports', script.imports, 'exePath', none)
    answer('scan_steam_drm', script.drm, 'exePath', () => ({
      parsed: true,
      cegMarkers: [],
      hasBindSection: false,
      readError: null
    }))
    answer('scan_steamstub_section', script.steamstub, 'exePath', () => ({
      drmWrapper: 'none',
      readError: null
    }))
    answer('scan_contained_real', script.contained, 'path', (a) => ({
      real: a.path ?? null,
      reason: null
    }))

    const paths = {
      userHome: p.home,
      builtBridgeShimPath: shims.shimSourcePath,
      builtBridgeShim64Path: shims.shim64SourcePath
    }
    const steps: GoldenStep[] = []
    const statuses: string[] = []
    const abs = (r: string): string => join(bottle.gameDir, ...r.split('/'))
    const ctx: Ctx = {
      p,
      bottleDir: bottle.bottleDir,
      gameDir: bottle.gameDir,
      abs,
      key: (r) => relative(bottle.bottleDir, abs(r)).split(sep).join('/'),
      place: async (over = {}) => {
        const callAppId = over.appId ?? appId
        const gameExePath = over.exeAbs ?? abs(over.exe ?? 'Game.exe')
        const opts: Record<string, unknown> = {
          shimSourcePath: shims.shimSourcePath,
          shim64SourcePath: shims.shim64SourcePath,
          gameInstallRoot: bottle.gameDir,
          ...over.opts
        }
        const result = (await placeShimForGame(
          p.rustDeps,
          paths,
          callAppId,
          gameExePath,
          opts
        )) as unknown as Record<string, unknown>
        statuses.push(String(result.status))
        const recorded = recordStep(
          p,
          'placeShimForGame',
          { appId: callAppId, gameExePath, opts },
          canonResult(result)
        )
        steps.push({
          ...recorded,
          rust: canonRust(recorded.rust),
          tree: treeManifest(bottle.gameDir)
        })
        return result
      }
    }
    await def.run(ctx)
    expect(statuses).toEqual(def.statuses)

    writeOrCompareGolden(
      FAMILY,
      def.id,
      goldenCase(p, {
        family: FAMILY,
        case: def.id,
        tag: def.tag ?? 'none',
        seed: {
          config: {
            appId,
            installdir,
            tree: def.tree,
            builtShims: built,
            shimFilenames: {
              x86: BRIDGE_SHIM_FILENAME,
              x64: BRIDGE_SHIM64_FILENAME
            },
            scan: script
          }
        },
        steps
      }),
      MODE
    )
  })
}

describe('steam bridge oracle: place', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('records every status placement can answer', () => {
    const seen = new Set(CASES.flatMap((c) => c.statuses))
    for (const status of [
      'placed',
      'already-placed',
      'placed-miss',
      'no-steam-api',
      'withheld',
      'shim-not-built',
      'error'
    ]) {
      expect(seen).toContain(status)
    }
  })

  it('records the edges: an invalid app id, an unsafe bottle name, an exe outside the bottle and a backup that is not a file', () => {
    for (const id of [
      'place--error-non-numeric-app-id',
      'place--error-unsafe-bottle-name',
      'place--error-exe-outside-the-bottle',
      'place--error-backup-path-is-a-directory',
      'place--error-backup-path-is-a-symlink'
    ]) {
      expect(CASE_IDS).toContain(id)
    }
  })

  it('tags the cases that localise a D-04 live item', () => {
    const tagged = (tag: GateTag): string[] =>
      CASES.filter((c) => c.tag === tag).map((c) => c.id)
    expect(tagged('verified-reinstall').length).toBeGreaterThanOrEqual(2)
    expect(tagged('ceg-dead-end').length).toBeGreaterThanOrEqual(1)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, PLACE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, PLACE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, PLACE_FLOOR)
  })
})
