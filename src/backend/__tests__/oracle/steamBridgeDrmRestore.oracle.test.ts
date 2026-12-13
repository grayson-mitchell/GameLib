/**
 * The DRM bottle restore oracle (Phase 97.1-08, D-09, STM-05): the `drm_restore` golden family the Rust
 * `drm::restore::{restore_drm_originals, remove_tcp_bridge_artifacts}` and `drm::restore_originals` are held to (record
 * before port, 95 D-03). It drives the real `restoreDrmOriginals` and `removeTcpBridgeArtifacts`
 * (`bridge/drm/drmRestore.ts`) and, through the first, the real `restoreBridgeSteamApiOriginals`
 * (`bridge/originalRestore.ts`), over a per-game bridge bottle in a fake HOME. The depot select the restore sends for an
 * original that has no backup (`steaminstall_select_files`) is scripted by `steamBridgeOracle/drmRig.ts` (`scriptDepot`):
 * no request reaches the network and no process is spawned (T-97.1-18).
 *
 * A step records `{ op, input, result, rust, files, tree }`:
 * - `restore_drm_originals`: `input` is `{ appId, exePath, installRoot, installdir, defaultSteamPath }`; `result` is `{ ok:
 *   true, restored }` (the files put back, relative to the install root) or `{ ok: false, cause }`. `rust` is the depot select
 *   (`steaminstall_select_files`, `[{ appId, opts, selectPaths }]`) and its reply, which carries an `effect: { writes }` of the
 *   files the scripted download put under the staged install, or a `reject`;
 * - `remove_tcp_bridge_artifacts`: `input` is `{ appId, exePath, installRoot, runtimeDllPaths, extraExeDirs }`; `result` is `{
 *   ok: true, removed, foreignSteamClientLeft }` or `{ ok: false, cause }`;
 * - `edit_file`: `input` is `{ path, text }`, `result` is `null`: the case writes `text`.
 *
 * `tree` is the manifest of everything under the fake HOME. `seed.config` carries `dirs`, `links` and `binary` as the stage
 * oracle's does.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { writeFileSync } from 'fs'
import { join } from 'path'
import {
  removeTcpBridgeArtifacts,
  restoreDrmOriginals
} from 'backend/storeManagers/steam/bridge/drm/drmRestore'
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
  bottlesManifest,
  type BottlesManifestEntry
} from 'backend/testUtils/steamBridgeOracle/fixtureTrees'
import {
  scriptDepot,
  seedBinaryFiles,
  seedCloneTree,
  type CloneTreeSeed,
  type DepotSpec
} from 'backend/testUtils/steamBridgeOracle/drmRig'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'drm_restore'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DRM_RESTORE_FLOOR = 25

const ID = (name: string): string => `${FAMILY}--${name}`

// ---------------------------------------------------------------------------------------------
// The layout
// ---------------------------------------------------------------------------------------------

const APP = '1'
const BOTTLE =
  'Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-1'
const INSTALL = `${BOTTLE}/drive_c/Program Files (x86)/Steam/steamapps/common/Grim Dawn`
const EXE = `${INSTALL}/Game.exe`
const LIVE = `${INSTALL}/x64/steam_api64.dll`
const PLUGIN = `${INSTALL}/Plugins/steam_api64.dll`
const CFG = 'gamelib_bridge.cfg'

const SHIM = 'MZ....GameLibSteamBridgeShim....'
const ORIGINAL = 'MZ-original'
const BACKUP = '.gamelib-orig'

/** A Phase 52 forwarder: a PE stub carrying the version-resource description in UTF-16LE. */
const FORWARDER = Buffer.concat([
  Buffer.from('MZ-fwd'),
  Buffer.from('GameLib steamclient forwarder', 'utf16le')
])

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

interface RestoreStep {
  kind: 'restore'
  /** The depot select answers, in order. */
  select?: DepotSpec[]
  /** The exe, relative to HOME (the game's own `Game.exe` when absent). */
  exe?: string
  defaultSteamPath?: string
}

interface ArtifactsStep {
  kind: 'artifacts'
  /** The runtime dll paths the walk would have found, relative to HOME. */
  dlls?: string[]
  extra?: string[]
}

interface EditStep {
  kind: 'edit'
  /** HOME-relative. */
  path: string
  text: string
}

type Step = RestoreStep | ArtifactsStep | EditStep

interface RestoreCase {
  id: string
  tag?: GateTag
  /** Files under the fake HOME before the first step; `Game.exe` is always there. */
  files?: Record<string, string>
  /** Files whose bytes are not text. */
  binary?: Record<string, Buffer>
  /** A tree the case needs that text files cannot say (directories, links). */
  tree?: (home: string) => CloneTreeSeed
  steps: Step[]
}

const restore = (over: Partial<RestoreStep> = {}): RestoreStep => ({
  kind: 'restore',
  ...over
})

/** A depot answer that holds the file `filename` with `text` as its content. */
const done = (filename: string, text = 'MZ-depot-original'): DepotSpec => ({
  status: 'done',
  files: [{ filename, text }]
})

const CASES: RestoreCase[] = [
  {
    id: ID('a-shim-is-swapped-for-its-original-and-no-backup-is-left'),
    files: { [LIVE]: SHIM, [LIVE + BACKUP]: ORIGINAL },
    steps: [restore()]
  },
  {
    id: ID('a-second-run-changes-nothing'),
    files: { [LIVE]: SHIM, [LIVE + BACKUP]: ORIGINAL },
    steps: [restore(), restore()]
  },
  {
    id: ID('a-game-own-steam-api-is-left-in-place-beside-a-backup'),
    files: { [LIVE]: ORIGINAL, [LIVE + BACKUP]: 'MZ-other' },
    steps: [restore()]
  },
  {
    id: ID('a-shim-with-no-original-in-the-depot-refuses-all-or-nothing'),
    files: { [LIVE]: SHIM, [LIVE + BACKUP]: ORIGINAL, [PLUGIN]: SHIM },
    steps: [restore({ select: [{ status: 'done', files: [] }] })]
  },
  {
    id: ID('a-missing-backup-is-fetched-from-the-depot-and-both-are-swapped'),
    files: { [LIVE]: SHIM, [LIVE + BACKUP]: ORIGINAL, [PLUGIN]: SHIM },
    steps: [restore({ select: [done('Plugins/steam_api64.dll')] })]
  },
  {
    id: ID('the-depot-is-asked-for-exactly-the-shims-without-a-backup'),
    files: { [LIVE]: SHIM, [PLUGIN]: SHIM, [`${INSTALL}/steam_api.dll`]: SHIM },
    steps: [
      restore({
        select: [
          {
            status: 'done',
            files: [
              { filename: 'x64\\steam_api64.dll', text: 'MZ-x64' },
              { filename: 'Plugins/steam_api64.dll', text: 'MZ-plugin' },
              { filename: 'steam_api.dll', text: 'MZ-x86' }
            ]
          }
        ]
      })
    ]
  },
  {
    id: ID('the-default-steam-path-setting-reaches-the-depot-select'),
    files: { [LIVE]: SHIM },
    steps: [
      restore({
        defaultSteamPath: '/Users/example/Steam',
        select: [done('x64/steam_api64.dll')]
      })
    ]
  },
  {
    id: ID('a-failed-depot-download-leaves-no-restorable-original'),
    files: { [LIVE]: SHIM },
    steps: [
      restore({ select: [{ status: 'error', error: 'depot unavailable' }] })
    ]
  },
  {
    id: ID('a-cancelled-depot-download-leaves-no-restorable-original'),
    files: { [LIVE]: SHIM },
    steps: [restore({ select: [{ status: 'cancelled' }] })]
  },
  {
    id: ID('a-rejected-depot-request-leaves-no-restorable-original'),
    files: { [LIVE]: SHIM },
    steps: [restore({ select: [{ reject: 'the depot is not ready' }] })]
  },
  {
    id: ID('a-depot-file-with-the-wrong-sha1-is-refused'),
    files: { [LIVE]: SHIM },
    steps: [
      restore({
        select: [
          {
            status: 'done',
            files: [
              {
                filename: 'x64/steam_api64.dll',
                text: 'MZ-depot-original',
                sha1: '0000000000000000000000000000000000000000'
              }
            ]
          }
        ]
      })
    ]
  },
  {
    id: ID('a-depot-file-carrying-shim-markers-is-refused'),
    files: { [LIVE]: SHIM },
    steps: [restore({ select: [done('x64/steam_api64.dll', SHIM)] })]
  },
  {
    id: ID('a-depot-file-that-never-landed-is-refused'),
    files: { [LIVE]: SHIM },
    steps: [
      restore({
        select: [
          {
            status: 'done',
            files: [
              { filename: 'x64/steam_api64.dll', text: 'MZ-gone', write: false }
            ]
          }
        ]
      })
    ]
  },
  {
    id: ID('a-depot-path-that-escapes-the-staging-folder-is-refused'),
    files: { [LIVE]: SHIM },
    steps: [
      restore({
        select: [
          {
            status: 'done',
            files: [
              { filename: '../escape/steam_api64.dll', text: 'MZ-escape' }
            ]
          }
        ]
      })
    ]
  },
  {
    id: ID('a-backup-that-carries-shim-bytes-is-not-restorable'),
    files: { [LIVE]: SHIM, [LIVE + BACKUP]: SHIM },
    steps: [restore()]
  },
  {
    id: ID('a-linked-backup-is-not-restorable-and-asks-the-depot-nothing'),
    files: { [LIVE]: SHIM, 'target.dll': ORIGINAL },
    tree: (home) => ({ links: { [LIVE + BACKUP]: join(home, 'target.dll') } }),
    steps: [restore()]
  },
  {
    id: ID('a-linked-live-steam-api-is-never-found-by-the-walk'),
    files: { 'target.dll': SHIM, [LIVE + BACKUP]: ORIGINAL },
    tree: (home) => ({ links: { [LIVE]: join(home, 'target.dll') } }),
    steps: [restore()]
  },
  {
    id: ID('an-unreal-layout-walks-its-own-steamworks-folder'),
    files: {
      [`${INSTALL}/Engine/Binaries/ThirdParty/Steamworks/Win64/steam_api64.dll`]:
        SHIM,
      [`${INSTALL}/Engine/Binaries/ThirdParty/Steamworks/Win64/steam_api64.dll${BACKUP}`]:
        ORIGINAL
    },
    steps: [restore()]
  },
  {
    id: ID('the-cfg-is-removed-in-every-location'),
    files: {
      [`${INSTALL}/${CFG}`]: 'cfg',
      [`${INSTALL}/compat/${CFG}`]: 'cfg',
      [`${INSTALL}/x64/${CFG}`]: 'cfg',
      [`${INSTALL}/Plugins/x86_64/${CFG}`]: 'cfg'
    },
    steps: [
      {
        kind: 'artifacts',
        dlls: [`${INSTALL}/Plugins/x86_64/steam_api64.dll`]
      }
    ]
  },
  {
    id: ID('a-cfg-that-is-a-directory-is-refused'),
    files: { [`${INSTALL}/${CFG}/inside`]: 'x' },
    steps: [{ kind: 'artifacts' }]
  },
  {
    id: ID('a-linked-cfg-is-removed-as-a-link-and-its-target-kept'),
    files: { 'target.cfg': 'keep' },
    tree: (home) => ({
      links: { [`${INSTALL}/${CFG}`]: join(home, 'target.cfg') }
    }),
    steps: [{ kind: 'artifacts' }]
  },
  {
    id: ID('only-a-marked-forwarder-is-removed'),
    files: { [`${INSTALL}/x64/steamclient64.dll`]: 'MZ-game-own' },
    binary: { [`${INSTALL}/steamclient64.dll`]: FORWARDER },
    steps: [{ kind: 'artifacts', dlls: [LIVE] }]
  },
  {
    id: ID('a-linked-steamclient64-is-skipped'),
    files: { 'target.dll': 'MZ-target' },
    tree: (home) => ({
      links: { [`${INSTALL}/steamclient64.dll`]: join(home, 'target.dll') }
    }),
    steps: [{ kind: 'artifacts' }]
  },
  {
    id: ID('the-artifacts-of-an-extra-exe-dir-are-removed'),
    files: { [`${INSTALL}/Game/Binaries/Win64/${CFG}`]: 'cfg' },
    binary: { [`${INSTALL}/Game/Binaries/Win64/steamclient64.dll`]: FORWARDER },
    steps: [{ kind: 'artifacts', extra: [`${INSTALL}/Game/Binaries/Win64`] }]
  },
  {
    id: ID('an-edit-between-two-restores-is-seen-by-the-second'),
    files: { [LIVE]: SHIM },
    steps: [
      restore({ select: [{ status: 'error', error: 'depot unavailable' }] }),
      { kind: 'edit', path: LIVE + BACKUP, text: ORIGINAL },
      restore()
    ]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

// ---------------------------------------------------------------------------------------------
// The run
// ---------------------------------------------------------------------------------------------

type Seed = {
  config: Record<string, unknown> | null
  files: Record<string, string>
}

function seedCase(p: SteamBridgeOracleProfile, def: RestoreCase): Seed {
  const files = { [EXE]: 'MZ-exe', ...def.files }
  const seed: Seed = { config: null, files: seedFiles(p, files) }
  const config: Record<string, unknown> = {}
  if (def.tree) Object.assign(config, seedCloneTree(p, def.tree(p.home)).config)
  if (def.binary) config.binary = seedBinaryFiles(p, def.binary)
  if (Object.keys(config).length > 0) seed.config = config
  return seed
}

const at = (p: SteamBridgeOracleProfile, rel: string): string =>
  join(p.home, ...rel.split('/'))

async function runRestore(
  p: SteamBridgeOracleProfile,
  step: RestoreStep
): Promise<GoldenStep> {
  const depot = scriptDepot(p, step.select ?? [])
  const exePath = at(p, step.exe ?? EXE)
  const ctx = {
    rust: p.rustDeps,
    config: {
      getSettings: () => ({ defaultSteamPath: step.defaultSteamPath })
    },
    appId: APP,
    bottleDir: at(p, BOTTLE),
    exePath,
    installRoot: at(p, INSTALL),
    installdir: 'Grim Dawn',
    signal: undefined,
    deps: {}
  } as unknown as Parameters<typeof restoreDrmOriginals>[0]
  const result = await restoreDrmOriginals(ctx)
  depot.finish()
  const tree: BottlesManifestEntry[] = bottlesManifest(p.home)
  return {
    ...recordStep(
      p,
      'restore_drm_originals',
      {
        appId: APP,
        exePath,
        installRoot: at(p, INSTALL),
        installdir: 'Grim Dawn',
        defaultSteamPath: step.defaultSteamPath ?? null
      },
      result
    ),
    tree
  }
}

function runArtifacts(
  p: SteamBridgeOracleProfile,
  step: ArtifactsStep
): GoldenStep {
  const dlls = (step.dlls ?? []).map((d) => at(p, d))
  const extra = (step.extra ?? []).map((d) => at(p, d))
  const ctx = {
    appId: APP,
    bottleDir: at(p, BOTTLE),
    exePath: at(p, EXE),
    installRoot: at(p, INSTALL)
  } as unknown as Parameters<typeof removeTcpBridgeArtifacts>[0]
  const result = removeTcpBridgeArtifacts(ctx, dlls, extra)
  const tree: BottlesManifestEntry[] = bottlesManifest(p.home)
  return {
    ...recordStep(
      p,
      'remove_tcp_bridge_artifacts',
      {
        appId: APP,
        exePath: at(p, EXE),
        installRoot: at(p, INSTALL),
        runtimeDllPaths: dlls,
        extraExeDirs: extra
      },
      result
    ),
    tree
  }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: RestoreCase
): Promise<{ seed: Seed; steps: GoldenStep[] }> {
  const seed = seedCase(p, def)
  const steps: GoldenStep[] = []
  for (const step of def.steps) {
    if (step.kind === 'edit') {
      writeFileSync(at(p, step.path), step.text)
      steps.push(
        recordStep(
          p,
          'edit_file',
          { path: `<HOME>/${step.path}`, text: step.text },
          null
        )
      )
    } else if (step.kind === 'restore') {
      steps.push(await runRestore(p, step))
    } else {
      steps.push(runArtifacts(p, step))
    }
  }
  return { seed, steps }
}

describe('steam bridge oracle: drm_restore', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/graysonmitchell')
      expect(recorded).not.toMatch(/\/private\/var/)
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag ?? 'none',
          seed: {
            config: seed.config,
            library: null,
            stores: {},
            files: seed.files
          },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, DRM_RESTORE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DRM_RESTORE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DRM_RESTORE_FLOOR)
  })

  it('names every case once', () => {
    expect(new Set(CASE_IDS).size).toBe(CASE_IDS.length)
  })
})
