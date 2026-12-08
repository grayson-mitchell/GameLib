/**
 * The Steam bridge install-tree walk oracle (Phase 95-05, D-14): the golden/walk family the Rust
 * `gamelib-steambridge` scan placement is held to.
 *
 * Drives the real `bridgeScan.ts` over game trees built inside a per-game bridge bottle in a fake
 * HOME (`seedBridgeBottle`, the declarative `treeSpec`, the in-repo synthetic PE builders):
 *  - containment: `isContainedWithin` is resolve-and-relative, never a string prefix (a sibling bottle
 *    `GameLibSteamBridge-10000000` against `GameLibSteamBridge-1000000`, `..`, a symlink out), and
 *    `resolveWalkRoot` falls back to the exe's folder for anything not contained;
 *  - `findRuntimeLoadedSteamApiDlls`: depth 4, exact `steam_api(64).dll` names only, a `.gamelib-orig`
 *    never a candidate, symlinks skipped by entry type and lstat, GameLib shims flagged, extra roots
 *    walked and deduped;
 *  - `findUnrealLayout`: the stub-plus-Shipping layout, the Steamworks folder, real-folder lstat at every
 *    segment, containment, the eight-exe cap;
 *  - `findSteamApiImporterPes`: priority paths first and outside the 512-file cap, the cap itself, scan
 *    errors skipped, symlinks skipped, the launch exe and steam_api dlls never scanned;
 *  - `scanManagedSteamApi` (Mono, IL2CPP, none, the 256-assembly cap), its family partition
 *    (`partitionManagedImports`, `servedFamiliesFor`; Pitfall 9) and `readFileEffectiveArch`.
 *
 * The scan channel the walks reach (`scan_steam_api_imports`) is scripted per case with the answer
 * the Rust scanner gives for those synthetic PEs, recorded in each step's `rust`; `scan_pe_imported_dlls`
 * and `scan_contained_real` are not reached by `bridgeScan.ts`. Where a walk's result order is the
 * filesystem's (readdir order), the case sorts it by path: the Rust owner sorts, it does not mimic a
 * directory order. Each step records the result and the tree manifest of the game folder. The seed
 * (`seed.config`) carries the tree spec, so the Rust replay rebuilds the same tree.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists here, never from
 * Rust); the default run recomputes and compares byte for byte. Every case runs on a fresh fake HOME.
 */
import { relative, join, dirname, sep } from 'path'
import {
  findRuntimeLoadedSteamApiDlls,
  findSteamApiImporterPes,
  findUnrealLayout,
  isContainedWithin,
  partitionManagedImports,
  readFileEffectiveArch,
  resolveWalkRoot,
  scanManagedSteamApi,
  servedFamiliesFor,
  type BridgeScanDeps
} from 'backend/storeManagers/steam/bridge/bridgeScan'
import { scanSteamApiImports } from 'backend/storeManagers/steam/bridge/importScan'
import { isGameLibShimBytes } from 'backend/storeManagers/steam/bridge/shimOriginals'
import { buildImportPe } from 'backend/storeManagers/steam/bridge/__tests__/fixtures/importPe'
import {
  seedBridgeBottle,
  treeManifest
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
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  buildTree,
  type TreeEntry
} from 'backend/testUtils/steamBridgeOracle/treeSpec'

const FAMILY = 'walk'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
const WALK_FLOOR = 36

/** A synthetic app id and folder name, never a real title. */
const APP_ID = '1000000'
const INSTALLDIR = 'SyntheticGame'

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
  dll: arch === 'x64' ? 'steam_api64.dll' : 'steam_api.dll',
  symbols,
  ...(delaySymbols === undefined ? {} : { delaySymbols })
})

interface Ctx {
  p: SteamBridgeOracleProfile
  bottleDir: string
  gameDir: string
  exePath: string
  /** The `BridgeScanDeps` the case drives: the scan goes over the scripted Rust channel. */
  deps: BridgeScanDeps
  warnings: string[]
  abs(rel: string): string
  /** Records a step with the game folder's tree manifest (or without it for a bulk tree). */
  step(op: string, input: unknown, result: unknown, tree?: boolean): void
}

interface WalkCase {
  id: string
  tree: TreeEntry[]
  /** The scripted `scan_steam_api_imports` answers by path relative to the game folder. */
  imports?: Record<string, ScanAnswer>
  run(ctx: Ctx): Promise<void> | void
}

const byPath = <T extends { path: string }>(rows: T[]): T[] =>
  [...rows].sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0))

const SHIM_BYTES = 'MZ\0\0GameLibSteamBridgeShim/2 fake shim\0'

const dll = (path: string, text = 'game original'): TreeEntry => ({
  path,
  text
})

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

const MONO_TREE: TreeEntry[] = [
  { path: 'Game.exe', text: 'MZ launch exe' },
  {
    path: 'Game_Data/Managed/com.rlabrecque.steamworks.net.dll',
    managedPe: {
      moduleRefs: ['steam_api64', 'steam_api'],
      implMaps: [
        { name: 'SteamAPI_Init', module: 1 },
        { name: 'SteamAPI_ISteamUser_GetSteamID', module: 1 },
        { name: 'SteamAPI_ISteamUGC_CreateQueryAllUGCRequestPage', module: 1 },
        { name: 'SteamAPI_Shutdown', module: 2 }
      ]
    },
    utf16Tail: 'xxSteamUser023\0'
  },
  { path: 'Game_Data/Managed/Assembly-CSharp.dll', managedPe: {} }
]

const CASES: WalkCase[] = [
  // ----- containment -------------------------------------------------------------------------
  {
    id: 'walk--contain-inside',
    tree: [],
    run: (c) => {
      const vectors: Array<[string, string]> = [
        ['child', join(c.bottleDir, 'drive_c')],
        ['grandchild', join(c.gameDir, 'bin', 'x.dll')],
        ['dot-dot-named child', join(c.bottleDir, '..foo')],
        ['dot-dot-named grandchild', join(c.bottleDir, '..foo', 'bar')],
        ['unnormalised inside', join(c.bottleDir, 'a', '..', 'b')],
        ['the root itself', c.bottleDir]
      ]
      for (const [name, candidate] of vectors) {
        c.step(
          'isContainedWithin',
          { name, root: c.bottleDir, candidate },
          isContainedWithin(c.bottleDir, candidate)
        )
      }
    }
  },
  {
    id: 'walk--contain-sibling-prefix',
    tree: [],
    run: (c) => {
      // A string prefix says all of these are inside; resolve-and-relative says none are.
      const vectors: Array<[string, string]> = [
        ['sibling bottle sharing the prefix', `${c.bottleDir}0`],
        [
          'a file in the sibling bottle',
          join(`${c.bottleDir}0`, 'drive_c', 'x')
        ],
        ['the root with a character appended', `${c.bottleDir}x`],
        ['the parent of the root', dirname(c.bottleDir)]
      ]
      for (const [name, candidate] of vectors) {
        c.step(
          'isContainedWithin',
          { name, root: c.bottleDir, candidate },
          isContainedWithin(c.bottleDir, candidate)
        )
      }
    }
  },
  {
    id: 'walk--contain-dotdot',
    tree: [],
    run: (c) => {
      const vectors: Array<[string, string]> = [
        ['dot-dot out of the root', join(c.bottleDir, '..', 'x')],
        ['dot-dot only', join(c.bottleDir, '..')],
        ['dot-dot deep then out', join(c.bottleDir, 'a', '..', '..', 'x')],
        ['dot-dot as text, never normalised by join', `${c.bottleDir}/../x`],
        ['dot-dot in then back in', join(c.bottleDir, 'a', '..', 'b')]
      ]
      for (const [name, candidate] of vectors) {
        c.step(
          'isContainedWithin',
          { name, root: c.bottleDir, candidate },
          isContainedWithin(c.bottleDir, candidate)
        )
      }
    }
  },
  {
    id: 'walk--contain-symlink-out',
    tree: [
      {
        base: 'home',
        path: 'outside/steam_api64.dll',
        text: 'outside original'
      },
      { path: 'out', symlink: '<HOME>/outside' },
      { path: 'bin/steam_api.dll', text: 'game original' }
    ],
    run: async (c) => {
      // Containment is lexical: a symlink inside the bottle reads as contained. The walk is what
      // refuses to follow it (the real-path check is the Rust scanner's `scan_contained_real`).
      const through = join(c.gameDir, 'out', 'steam_api64.dll')
      c.step(
        'isContainedWithin',
        {
          name: 'a path through a symlink out',
          root: c.bottleDir,
          candidate: through
        },
        isContainedWithin(c.bottleDir, through)
      )
      const found = await findRuntimeLoadedSteamApiDlls(c.gameDir, [], c.deps)
      c.step(
        'findRuntimeLoadedSteamApiDlls',
        { root: c.gameDir, extraRoots: [] },
        byPath(found)
      )
    }
  },

  // ----- the walk root -----------------------------------------------------------------------
  {
    id: 'walk--root-install-root-inside',
    tree: [{ path: 'game/Game.exe', text: 'MZ' }],
    run: (c) => {
      const exe = join(c.gameDir, 'game', 'Game.exe')
      for (const [name, installRoot] of [
        ['the game folder', c.gameDir],
        ['a folder inside it', join(c.gameDir, 'game')],
        ['an unnormalised path inside it', join(c.gameDir, 'game', '..')]
      ] as const) {
        c.step(
          'resolveWalkRoot',
          {
            name,
            bottleDir: c.bottleDir,
            exePath: exe,
            gameInstallRoot: installRoot
          },
          resolveWalkRoot(c.bottleDir, exe, installRoot)
        )
      }
    }
  },
  {
    id: 'walk--root-install-root-outside',
    tree: [{ path: 'game/Game.exe', text: 'MZ' }],
    run: (c) => {
      const exe = join(c.gameDir, 'game', 'Game.exe')
      for (const [name, installRoot] of [
        ['a folder outside the bottle', join(c.p.home, 'elsewhere')],
        ['the sibling bottle sharing the prefix', join(`${c.bottleDir}0`, 'g')],
        ['the bottle itself', c.bottleDir],
        ['dot-dot out of the bottle', join(c.bottleDir, '..', 'x')]
      ] as const) {
        c.step(
          'resolveWalkRoot',
          {
            name,
            bottleDir: c.bottleDir,
            exePath: exe,
            gameInstallRoot: installRoot
          },
          resolveWalkRoot(c.bottleDir, exe, installRoot)
        )
      }
    }
  },
  {
    id: 'walk--root-no-install-root',
    tree: [{ path: 'game/Game.exe', text: 'MZ' }],
    run: (c) => {
      const exe = join(c.gameDir, 'game', 'Game.exe')
      c.step(
        'resolveWalkRoot',
        {
          name: 'absent',
          bottleDir: c.bottleDir,
          exePath: exe,
          gameInstallRoot: null
        },
        resolveWalkRoot(c.bottleDir, exe, undefined)
      )
      c.step(
        'resolveWalkRoot',
        {
          name: 'empty string',
          bottleDir: c.bottleDir,
          exePath: exe,
          gameInstallRoot: ''
        },
        resolveWalkRoot(c.bottleDir, exe, '')
      )
    }
  },

  // ----- the runtime-loaded steam_api walk ---------------------------------------------------
  {
    id: 'walk--runtime-found-at-depth-0-1-and-4',
    tree: [
      dll('steam_api.dll'),
      dll('bin/steam_api64.dll'),
      dll('a/b/c/d/steam_api64.dll')
    ],
    run: async (c) => {
      const found = await findRuntimeLoadedSteamApiDlls(c.gameDir, [], c.deps)
      c.step(
        'findRuntimeLoadedSteamApiDlls',
        { root: c.gameDir, extraRoots: [] },
        byPath(found)
      )
    }
  },
  {
    id: 'walk--runtime-depth-5-not-found',
    tree: [dll('a/b/c/d/e/steam_api64.dll'), dll('a/b/c/d/e/f/steam_api.dll')],
    run: async (c) => {
      const found = await findRuntimeLoadedSteamApiDlls(c.gameDir, [], c.deps)
      c.step(
        'findRuntimeLoadedSteamApiDlls',
        { root: c.gameDir, extraRoots: [] },
        byPath(found)
      )
    }
  },
  {
    id: 'walk--runtime-symlinks-skipped',
    tree: [
      dll('real/steam_api64.dll'),
      { path: 'dirlink', symlink: 'real' },
      { path: 'bin/steam_api.dll', symlink: '../real/steam_api64.dll' },
      { base: 'home', path: 'outside/steam_api.dll', text: 'outside original' },
      { path: 'outlink', symlink: '<HOME>/outside' }
    ],
    run: async (c) => {
      const found = await findRuntimeLoadedSteamApiDlls(c.gameDir, [], c.deps)
      c.step(
        'findRuntimeLoadedSteamApiDlls',
        { root: c.gameDir, extraRoots: [] },
        byPath(found)
      )
    }
  },
  {
    id: 'walk--runtime-orig-backup-never-a-candidate',
    tree: [
      dll('steam_api64.dll'),
      dll('steam_api64.dll.gamelib-orig', 'the saved original'),
      dll('bin/steam_api.dll.gamelib-orig', 'the saved original')
    ],
    run: async (c) => {
      const found = await findRuntimeLoadedSteamApiDlls(c.gameDir, [], c.deps)
      c.step(
        'findRuntimeLoadedSteamApiDlls',
        { root: c.gameDir, extraRoots: [] },
        byPath(found)
      )
    }
  },
  {
    id: 'walk--runtime-exact-name-rule',
    tree: [
      dll('xsteam_api.dll'),
      dll('steam_api.dll.bak'),
      dll('steam_api64.txt'),
      dll('steam_api32.dll'),
      dll('steam_api_64.dll'),
      dll('notes/steam_api.dll.txt'),
      dll('upper/STEAM_API64.DLL'),
      dll('mixed/Steam_Api.dll')
    ],
    run: async (c) => {
      const found = await findRuntimeLoadedSteamApiDlls(c.gameDir, [], c.deps)
      c.step(
        'findRuntimeLoadedSteamApiDlls',
        { root: c.gameDir, extraRoots: [] },
        byPath(found)
      )
    }
  },
  {
    id: 'walk--runtime-shim-flagged',
    tree: [
      dll('own/steam_api.dll', 'an original with no marker'),
      { path: 'shim/steam_api64.dll', text: SHIM_BYTES },
      {
        path: 'older/steam_api.dll',
        text: 'MZ older release 127.0.0.1 connect'
      }
    ],
    run: async (c) => {
      const found = await findRuntimeLoadedSteamApiDlls(c.gameDir, [], c.deps)
      c.step(
        'findRuntimeLoadedSteamApiDlls',
        { root: c.gameDir, extraRoots: [] },
        byPath(found)
      )
    }
  },
  {
    id: 'walk--runtime-extra-roots-deduped',
    tree: [
      dll('bin/steam_api.dll'),
      dll(
        'Engine/Binaries/ThirdParty/Steamworks/Steamv153/Win64/steam_api64.dll'
      )
    ],
    run: async (c) => {
      const steamworks = join(
        c.gameDir,
        'Engine',
        'Binaries',
        'ThirdParty',
        'Steamworks'
      )
      // The Steamworks dll is 6 folders down: past the main walk's depth 4, reached only as an extra
      // root. A second extra root that overlaps the main walk finds nothing new.
      c.step(
        'findRuntimeLoadedSteamApiDlls',
        { root: c.gameDir, extraRoots: [steamworks, join(c.gameDir, 'bin')] },
        byPath(
          await findRuntimeLoadedSteamApiDlls(
            c.gameDir,
            [steamworks, join(c.gameDir, 'bin')],
            c.deps
          )
        )
      )
      c.step(
        'findRuntimeLoadedSteamApiDlls',
        { root: c.gameDir, extraRoots: [] },
        byPath(await findRuntimeLoadedSteamApiDlls(c.gameDir, [], c.deps))
      )
    }
  },
  {
    id: 'walk--runtime-missing-root',
    tree: [],
    run: async (c) => {
      const missing = join(c.gameDir, 'not-there')
      c.step(
        'findRuntimeLoadedSteamApiDlls',
        { root: missing, extraRoots: [] },
        await findRuntimeLoadedSteamApiDlls(missing, [], c.deps)
      )
    }
  },

  // ----- the Unreal layout -------------------------------------------------------------------
  {
    id: 'walk--unreal-shipping-and-steamworks',
    tree: [
      { path: 'Game.exe', text: 'MZ stub' },
      dll(
        'Engine/Binaries/ThirdParty/Steamworks/Steamv153/Win64/steam_api64.dll'
      ),
      { path: 'Game/Binaries/Win64/Game-Win64-Shipping.exe', text: 'MZ' },
      { path: 'Game/Binaries/Win64/Game.exe', text: 'MZ not a shipping exe' },
      { path: 'Other/Binaries/Win64/Other-Win64-SHIPPING.exe', text: 'MZ' },
      {
        path: 'Engine/Binaries/Win64/Editor-Win64-Shipping.exe',
        text: 'MZ in the engine folder, never a game folder'
      },
      { path: 'NoWin64/Binaries/Other/X-Win64-Shipping.exe', text: 'MZ' }
    ],
    run: async (c) => {
      c.step(
        'findUnrealLayout',
        { bottleDir: c.bottleDir, ueRoot: c.gameDir },
        await findUnrealLayout(c.bottleDir, c.gameDir)
      )
    }
  },
  {
    id: 'walk--unreal-no-engine-folder',
    tree: [
      { path: 'Game.exe', text: 'MZ' },
      { path: 'Game/Binaries/Win64/Game-Win64-Shipping.exe', text: 'MZ' }
    ],
    run: async (c) => {
      c.step(
        'findUnrealLayout',
        { bottleDir: c.bottleDir, ueRoot: c.gameDir },
        await findUnrealLayout(c.bottleDir, c.gameDir)
      )
    }
  },
  {
    id: 'walk--unreal-engine-without-steamworks',
    tree: [
      { path: 'Engine/Binaries/Win64/readme.txt', text: 'x' },
      { path: 'Game/Binaries/Win64/Game-Win64-Shipping.exe', text: 'MZ' }
    ],
    run: async (c) => {
      c.step(
        'findUnrealLayout',
        { bottleDir: c.bottleDir, ueRoot: c.gameDir },
        await findUnrealLayout(c.bottleDir, c.gameDir)
      )
    }
  },
  {
    id: 'walk--unreal-engine-folder-is-a-symlink',
    tree: [
      dll(
        'RealEngine/Binaries/ThirdParty/Steamworks/Steamv153/Win64/steam_api64.dll'
      ),
      { path: 'Engine', symlink: 'RealEngine' },
      { path: 'Game/Binaries/Win64/Game-Win64-Shipping.exe', text: 'MZ' }
    ],
    run: async (c) => {
      c.step(
        'findUnrealLayout',
        { bottleDir: c.bottleDir, ueRoot: c.gameDir },
        await findUnrealLayout(c.bottleDir, c.gameDir)
      )
    }
  },
  {
    id: 'walk--unreal-steamworks-and-shipping-symlinks',
    tree: [
      dll('Real/Steamv153/Win64/steam_api64.dll'),
      {
        path: 'Engine/Binaries/ThirdParty/Steamworks',
        symlink: '../../../Real'
      },
      { path: 'Game/Binaries/Win64/Real-Win64-Shipping.exe', text: 'MZ' },
      {
        path: 'Game/Binaries/Win64/Link-Win64-Shipping.exe',
        symlink: 'Real-Win64-Shipping.exe'
      },
      { path: 'Linked', symlink: 'Game' }
    ],
    run: async (c) => {
      c.step(
        'findUnrealLayout',
        { bottleDir: c.bottleDir, ueRoot: c.gameDir },
        await findUnrealLayout(c.bottleDir, c.gameDir)
      )
    }
  },
  {
    id: 'walk--unreal-shipping-exes-capped-at-eight',
    tree: [
      dll('Engine/Binaries/ThirdParty/Steamworks/x.txt', 'x'),
      ...Array.from(
        { length: 10 },
        (_, i): TreeEntry => ({
          path: `P${String(i).padStart(2, '0')}/Binaries/Win64/P${String(i).padStart(2, '0')}-Win64-Shipping.exe`,
          text: 'MZ'
        })
      )
    ],
    run: async (c) => {
      c.step(
        'findUnrealLayout',
        { bottleDir: c.bottleDir, ueRoot: c.gameDir },
        await findUnrealLayout(c.bottleDir, c.gameDir)
      )
    }
  },
  {
    id: 'walk--unreal-root-outside-the-bottle',
    tree: [
      dll(
        'outside/Engine/Binaries/ThirdParty/Steamworks/Steamv153/Win64/steam_api64.dll'
      ),
      {
        path: 'outside/Game/Binaries/Win64/Game-Win64-Shipping.exe',
        text: 'MZ'
      }
    ].map((e): TreeEntry => ({ ...e, base: 'home' })),
    run: async (c) => {
      const ueRoot = join(c.p.home, 'outside')
      c.step(
        'findUnrealLayout',
        { bottleDir: c.bottleDir, ueRoot },
        await findUnrealLayout(c.bottleDir, ueRoot)
      )
    }
  },

  // ----- the importer-PE walk ----------------------------------------------------------------
  {
    id: 'walk--importer-engine-dll-imports-steam-api',
    tree: [
      { path: 'Game.exe', text: 'MZ launch exe' },
      {
        path: 'x64/Engine.dll',
        importPe: { plus: true, dlls: ['steam_api64.dll'] }
      },
      dll('x64/steam_api64.dll'),
      dll('x64/steam_api64.dll.gamelib-orig'),
      dll('x64/Helper.EXE'),
      dll('data/other.dll'),
      dll('readme.txt'),
      dll('a/b/c/d/Deep.dll'),
      dll('a/b/c/d/e/TooDeep.dll')
    ],
    imports: {
      'x64/Engine.dll': imports('x64', ['SteamAPI_Init', 'SteamAPI_Shutdown']),
      'x64/Helper.EXE': imports(
        'x86',
        ['SteamAPI_Init'],
        ['SteamAPI_RunCallbacks']
      ),
      'a/b/c/d/Deep.dll': imports('x64', ['SteamAPI_IsSteamRunning'])
    },
    run: async (c) => {
      const found = await findSteamApiImporterPes(
        APP_ID,
        c.gameDir,
        c.exePath,
        [],
        c.deps
      )
      c.step(
        'findSteamApiImporterPes',
        {
          label: APP_ID,
          root: c.gameDir,
          excludePath: c.exePath,
          priorityPaths: []
        },
        { found: byPath(found), warnings: c.warnings }
      )
    }
  },
  {
    id: 'walk--importer-priority-paths-first',
    tree: [
      { path: 'Game.exe', text: 'MZ stub' },
      { path: 'Game/Binaries/Win64/Game-Win64-Shipping.exe', text: 'MZ' },
      {
        path: 'Game/Binaries/Win64/Link-Win64-Shipping.exe',
        symlink: 'Game-Win64-Shipping.exe'
      },
      dll('Plugins/Online.dll')
    ],
    imports: {
      'Game/Binaries/Win64/Game-Win64-Shipping.exe': imports('x64', [
        'SteamAPI_Init'
      ]),
      'Game/Binaries/Win64/Link-Win64-Shipping.exe': imports('x64', [
        'SteamAPI_Init'
      ]),
      'Game.exe': imports('x64', ['SteamAPI_Init']),
      'Plugins/Online.dll': imports('x64', ['SteamAPI_Shutdown'])
    },
    run: async (c) => {
      // The Shipping exe is a priority path (scanned first, outside the cap, never again by the walk);
      // the launch exe is excluded even when named as a priority path; a symlinked priority path is
      // skipped; a missing one is skipped.
      const priority = [
        join(c.gameDir, 'Game', 'Binaries', 'Win64', 'Game-Win64-Shipping.exe'),
        join(c.gameDir, 'Game', 'Binaries', 'Win64', 'Link-Win64-Shipping.exe'),
        c.exePath,
        join(c.gameDir, 'Missing-Win64-Shipping.exe')
      ]
      const found = await findSteamApiImporterPes(
        APP_ID,
        c.gameDir,
        c.exePath,
        priority,
        c.deps
      )
      c.step(
        'findSteamApiImporterPes',
        {
          label: APP_ID,
          root: c.gameDir,
          excludePath: c.exePath,
          priorityPaths: priority
        },
        { found, warnings: c.warnings }
      )
    }
  },
  {
    id: 'walk--importer-scan-errors-and-none-skipped',
    tree: [
      { path: 'Game.exe', text: 'MZ' },
      dll('a.dll'),
      dll('b.dll'),
      dll('c.dll'),
      dll('d.exe')
    ],
    imports: {
      'a.dll': { status: 'error', error: 'Rust scan failed: synthetic' },
      'b.dll': none(),
      'c.dll': imports('x86', ['SteamAPI_Init']),
      'd.exe': imports('x64', ['SteamAPI_Init'])
    },
    run: async (c) => {
      const found = await findSteamApiImporterPes(
        APP_ID,
        c.gameDir,
        c.exePath,
        [],
        c.deps
      )
      c.step(
        'findSteamApiImporterPes',
        {
          label: APP_ID,
          root: c.gameDir,
          excludePath: c.exePath,
          priorityPaths: []
        },
        { found: byPath(found), warnings: c.warnings }
      )
    }
  },
  {
    id: 'walk--importer-symlinks-skipped',
    tree: [
      { path: 'Game.exe', text: 'MZ' },
      dll('real/Engine.dll'),
      { path: 'dirlink', symlink: 'real' },
      { path: 'Linked.dll', symlink: 'real/Engine.dll' }
    ],
    imports: { 'real/Engine.dll': imports('x64', ['SteamAPI_Init']) },
    run: async (c) => {
      const found = await findSteamApiImporterPes(
        APP_ID,
        c.gameDir,
        c.exePath,
        [],
        c.deps
      )
      c.step(
        'findSteamApiImporterPes',
        {
          label: APP_ID,
          root: c.gameDir,
          excludePath: c.exePath,
          priorityPaths: []
        },
        { found: byPath(found), warnings: c.warnings }
      )
    }
  },
  {
    id: 'walk--importer-512-file-cap',
    tree: [
      { path: 'Game.exe', text: 'MZ' },
      { template: 'd/f{i}.dll', count: 520, text: 'x' }
    ],
    run: async (c) => {
      // Which 512 of the 520 files are scanned follows the directory order, so the case records the
      // counts: the cap is hit at exactly 512 scans, with exactly one warning.
      const scanned: string[] = []
      const deps: BridgeScanDeps = {
        ...c.deps,
        scanImports: (path) => {
          scanned.push(path)
          return Promise.resolve({
            status: 'ok',
            arch: 'x64',
            symbols: ['SteamAPI_Init']
          })
        }
      }
      const found = await findSteamApiImporterPes(
        APP_ID,
        c.gameDir,
        c.exePath,
        [],
        deps
      )
      c.step(
        'findSteamApiImporterPes',
        {
          label: APP_ID,
          root: c.gameDir,
          excludePath: c.exePath,
          priorityPaths: []
        },
        { scans: scanned.length, found: found.length, warnings: c.warnings },
        false
      )
    }
  },

  // ----- the managed (Mono) scan -------------------------------------------------------------
  {
    id: 'walk--managed-mono-x64',
    tree: MONO_TREE,
    run: async (c) => {
      const scan = await scanManagedSteamApi(
        c.exePath,
        c.bottleDir,
        'x64',
        c.deps
      )
      c.step(
        'scanManagedSteamApi',
        { exePath: c.exePath, bottleDir: c.bottleDir, arch: 'x64' },
        scan
      )
      // Pitfall 9: the family partition of what the scan found, against the arch's served families.
      if (scan.kind === 'mono') {
        c.step(
          'partitionManagedImports',
          {
            names: scan.symbols,
            servedFamilies: [...servedFamiliesFor('x64')].sort()
          },
          partitionManagedImports(scan.symbols, servedFamiliesFor('x64'))
        )
      }
    }
  },
  {
    id: 'walk--managed-mono-x86',
    tree: MONO_TREE,
    run: async (c) => {
      const scan = await scanManagedSteamApi(
        c.exePath,
        c.bottleDir,
        'x86',
        c.deps
      )
      c.step(
        'scanManagedSteamApi',
        { exePath: c.exePath, bottleDir: c.bottleDir, arch: 'x86' },
        scan
      )
      if (scan.kind === 'mono') {
        c.step(
          'partitionManagedImports',
          {
            names: scan.symbols,
            servedFamilies: [...servedFamiliesFor('x86')].sort()
          },
          partitionManagedImports(scan.symbols, servedFamiliesFor('x86'))
        )
      }
    }
  },
  {
    id: 'walk--managed-il2cpp-not-scanned',
    tree: [
      { path: 'Game.exe', text: 'MZ' },
      { path: 'GameAssembly.dll', text: 'MZ il2cpp' }
    ],
    run: async (c) => {
      c.step(
        'scanManagedSteamApi',
        { exePath: c.exePath, bottleDir: c.bottleDir, arch: 'x64' },
        await scanManagedSteamApi(c.exePath, c.bottleDir, 'x64', c.deps)
      )
    }
  },
  {
    id: 'walk--managed-none',
    tree: [{ path: 'Game.exe', text: 'MZ' }],
    run: async (c) => {
      c.step(
        'scanManagedSteamApi',
        { exePath: c.exePath, bottleDir: c.bottleDir, arch: 'x64' },
        await scanManagedSteamApi(c.exePath, c.bottleDir, 'x64', c.deps)
      )
    }
  },
  {
    id: 'walk--managed-dir-is-a-symlink',
    tree: [
      { path: 'Game.exe', text: 'MZ' },
      {
        path: 'real/steamworks.dll',
        managedPe: {
          moduleRefs: ['steam_api64'],
          implMaps: [{ name: 'SteamAPI_Init', module: 1 }]
        }
      },
      { path: 'Game_Data/Managed', symlink: '../real' },
      {
        path: 'GameAssembly.dll',
        text: 'MZ il2cpp beside a symlinked Managed folder'
      }
    ],
    run: async (c) => {
      c.step(
        'scanManagedSteamApi',
        { exePath: c.exePath, bottleDir: c.bottleDir, arch: 'x64' },
        await scanManagedSteamApi(c.exePath, c.bottleDir, 'x64', c.deps)
      )
    }
  },
  {
    id: 'walk--managed-symlinked-and-junk-assemblies',
    tree: [
      ...MONO_TREE,
      {
        base: 'home',
        path: 'outside/evil.dll',
        managedPe: {
          moduleRefs: ['steam_api64'],
          implMaps: [{ name: 'Evil', module: 1 }]
        }
      },
      {
        path: 'Game_Data/Managed/evil.dll',
        symlink: '<HOME>/outside/evil.dll'
      },
      { path: 'Game_Data/Managed/junk.dll', text: 'not a pe' },
      { path: 'Game_Data/Managed/notes.txt', text: 'not a dll' }
    ],
    run: async (c) => {
      c.step(
        'scanManagedSteamApi',
        { exePath: c.exePath, bottleDir: c.bottleDir, arch: 'x64' },
        await scanManagedSteamApi(c.exePath, c.bottleDir, 'x64', c.deps)
      )
    }
  },
  {
    id: 'walk--managed-256-assembly-cap',
    tree: [
      { path: 'Game.exe', text: 'MZ' },
      { template: 'Game_Data/Managed/a{i}.dll', count: 260, text: 'x' }
    ],
    run: async (c) => {
      c.step(
        'scanManagedSteamApi',
        { exePath: c.exePath, bottleDir: c.bottleDir, arch: 'x64' },
        {
          scan: await scanManagedSteamApi(
            c.exePath,
            c.bottleDir,
            'x64',
            c.deps
          ),
          warnings: c.warnings
        },
        false
      )
    }
  },
  {
    id: 'walk--managed-partition-vectors',
    tree: [],
    run: (c) => {
      const names = [
        'SteamAPI_Init',
        'SteamAPI_ManualDispatch_Init',
        'SteamAPI_ISteamUser_GetSteamID',
        'SteamAPI_ISteamUserStats_GetStat',
        'SteamAPI_ISteamUGC_CreateQueryAllUGCRequestPage',
        'SteamAPI_SteamUser_v023',
        'SteamAPI_SteamUGC_v016',
        'SteamAPI_ISteamUser_GetSteamID',
        'NotASteamName',
        'SteamAPI_ISteamFriends_GetPersonaName'
      ]
      for (const [name, served] of [
        ['no families served', []],
        ['SteamUser served', ['SteamUser']],
        [
          'mixed-case served names are lowercased',
          ['STEAMUSER', 'steamfriends']
        ]
      ] as const) {
        c.step(
          'partitionManagedImports',
          { name, names, servedFamilies: served },
          partitionManagedImports(names, new Set(served))
        )
      }
      for (const arch of ['x86', 'x64'] as const) {
        c.step(
          'servedFamiliesFor',
          { arch },
          [...servedFamiliesFor(arch)].sort()
        )
      }
    }
  },
  {
    id: 'walk--managed-effective-arch',
    tree: [
      { path: 'anycpu.exe', managedPe: { machine: 0x14c, clrFlags: 0x1 } },
      {
        path: 'x86-required.exe',
        managedPe: { machine: 0x14c, clrFlags: 0x20001 }
      },
      {
        path: 'x86-preferred.exe',
        managedPe: { machine: 0x14c, clrFlags: 0x20003 }
      },
      {
        path: 'x64-managed.exe',
        managedPe: { machine: 0x8664, clrFlags: 0x1 }
      },
      {
        path: 'native-x86.exe',
        importPe: { plus: false, dlls: ['steam_api.dll'] }
      },
      {
        path: 'native-x64.exe',
        importPe: { plus: true, dlls: ['steam_api64.dll'] }
      },
      { path: 'not-a-pe.exe', text: 'plain text, not a PE' },
      {
        path: 'truncated.exe',
        base64: buildImportPe({ plus: true, dlls: [] })
          .subarray(0, 100)
          .toString('base64')
      }
    ],
    run: (c) => {
      for (const rel of [
        'anycpu.exe',
        'x86-required.exe',
        'x86-preferred.exe',
        'x64-managed.exe',
        'native-x86.exe',
        'native-x64.exe',
        'not-a-pe.exe',
        'truncated.exe',
        'missing.exe'
      ]) {
        c.step(
          'readFileEffectiveArch',
          { path: rel },
          readFileEffectiveArch(c.abs(rel))
        )
      }
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(def: WalkCase): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const bottle = seedBridgeBottle(p.home, APP_ID, { installdir: INSTALLDIR })
    buildTree(p.home, bottle.gameDir, def.tree)
    // The seeded tree is the baseline the first step's `files.created` diffs against.
    seedFiles(p, {})

    const answers = def.imports ?? {}
    p.scriptRust('scan_steam_api_imports', (args: unknown[]) => {
      const exePath = (args[0] as { exePath: string }).exePath
      const rel = relative(bottle.gameDir, exePath).split(sep).join('/')
      return answers[rel] ?? none()
    })
    const warnings: string[] = []
    const steps: GoldenStep[] = []
    const ctx: Ctx = {
      p,
      bottleDir: bottle.bottleDir,
      gameDir: bottle.gameDir,
      exePath: join(bottle.gameDir, 'Game.exe'),
      deps: {
        scanImports: (path) =>
          scanSteamApiImports(p.rustDeps, APP_ID, path, 'bridgeScan'),
        warn: (message) => warnings.push(message),
        isShimBytes: isGameLibShimBytes
      },
      warnings,
      abs: (rel) => join(bottle.gameDir, ...rel.split('/')),
      step: (op, input, result, tree = true) => {
        const recorded = recordStep(p, op, input, result)
        steps.push(
          tree ? { ...recorded, tree: treeManifest(bottle.gameDir) } : recorded
        )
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
          config: {
            appId: APP_ID,
            installdir: INSTALLDIR,
            tree: def.tree,
            scanImports: answers
          }
        },
        steps
      }),
      MODE
    )
  })
}

describe('steam bridge oracle: walk', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('records a hostile-path edge for the walk: a sibling prefix, dot-dot, a symlink out and the 512 cap', () => {
    for (const id of [
      'walk--contain-sibling-prefix',
      'walk--contain-dotdot',
      'walk--contain-symlink-out',
      'walk--importer-512-file-cap'
    ]) {
      expect(CASE_IDS).toContain(id)
    }
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, WALK_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, WALK_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, WALK_FLOOR)
  })
})
