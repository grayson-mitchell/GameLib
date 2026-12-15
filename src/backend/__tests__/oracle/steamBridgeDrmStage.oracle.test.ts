/**
 * The DRM bottle stage oracle (Phase 97.1-08, D-09, STM-05): the `drm_stage` golden family the Rust
 * `drm::stage::stage_drm_bottle` is held to (record before port, 95 D-03). It drives the real `stageDrmBottle`
 * (`bridge/drm/stageDrmBottle.ts`) over a per-game bridge bottle in a fake HOME, with its wine `reg add`, its process
 * listing and the end of its own session scripted by `steamBridgeOracle/drmRig.ts` (`createStageRig`) and its depot select
 * of a missing original answered by the profile's scripted Rust seam. No request reaches the network and no process is
 * spawned (T-97.1-18).
 *
 * A step records `{ op, input, result, rust, files, spawns, tree }`:
 * - `stage_drm_bottle`: `input` is `{ appId, bottleName, exePath, installRoot, installdir, valveClientDir, componentDir,
 *   extraExeDirs, stageLogDir, aborted, regTimeoutMs }` (`aborted` is a signal that was already aborted when the stage
 *   started; `regTimeoutMs` is the wait the TypeScript stage was given for one `reg add`, shortened so a call that never
 *   ends is cheap); `result` is the step answer, `{ status: 'ok', steamDirHost, steamDirWin, helperHostPath, helperWinPath,
 *   steamClient64WinPath, restored, removed, foreignSteamClientLeft, staged, registryWritten }` or `{ status: 'error',
 *   step, cause }`. `spawns` are the `reg add` calls (`{ argv, timeoutMs, reply }`, the reply `{ code, stderr? }` or `{
 *   timedOut: true }`); `rust` holds the process listing (`stage_list_bottle_processes`), the end of the stage's session
 *   (`stage_end_session`) and the depot select of a missing original (`steaminstall_select_files`); `tree` is the manifest of
 *   everything under the fake HOME;
 * - `edit_file`: `input` is `{ path, text }` (a `<HOME>`-relative path), `result` is `null`: the case writes `text`.
 *
 * `seed.config` carries what text files cannot say: `dirs`, `links` (a link's path to its target) and `binary` (path to
 * hex text, a file whose bytes are not text), so a Rust replay rebuilds the identical tree.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { writeFileSync } from 'fs'
import { join } from 'path'
import { stageDrmBottle } from 'backend/storeManagers/steam/bridge/drm/stageDrmBottle'
import type { StageDrmBottleInput } from 'backend/storeManagers/steam/bridge/drm/stageDrmTypes'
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
  createStageRig,
  scriptDepot,
  seedBinaryFiles,
  seedCloneTree,
  STAGE_REG_TEST_TIMEOUT_MS,
  type CloneTreeSeed,
  type DepotSpec,
  type StageRegReply
} from 'backend/testUtils/steamBridgeOracle/drmRig'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'drm_stage'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DRM_STAGE_FLOOR = 40

const ID = (name: string): string => `${FAMILY}--${name}`

// ---------------------------------------------------------------------------------------------
// The layout
// ---------------------------------------------------------------------------------------------

const APP = '1'
const BOTTLE_NAME = 'GameLibSteamBridge-1'
const BOTTLE = `Library/Application Support/CrossOver/Bottles/${BOTTLE_NAME}`
const DRIVE_C = `${BOTTLE}/drive_c`
const PF86 = `${DRIVE_C}/Program Files (x86)`
const STEAM = `${PF86}/Steam`
const INSTALL = `${STEAM}/steamapps/common/Grim Dawn`
const EXE = `${INSTALL}/Game.exe`
const GAME_DLL = `${INSTALL}/steam_api64.dll`
const VALVE =
  'Library/Application Support/GameLib/steam-bridge/drm/valve-client/1761084000'
const COMP =
  'Library/Application Support/GameLib/steam-bridge/drm/component/steamclient-layer-cx26.3.0.39832'
const USER_REG = `${BOTTLE}/user.reg`
const TRACE = 'Library/Application Support/GameLib/steam-bridge/drm/trace'

const VALVE_FILES = ['steamclient64.dll', 'tier0_s64.dll', 'vstdlib_s64.dll']
const COMPONENT_FILES = ['lsteamclient.dll', 'steam.exe']

const SHIM = 'MZ....GameLibSteamBridgeShim....'
const ORIGINAL = 'MZ-original'

/** A `user.reg` body that already holds the four values the stage writes. */
const STAGED_REG = `[Software\\\\Valve\\\\Steam] 1792813500
#time=1dd6369cfefa400
"SteamPath"="C:\\\\Program Files (x86)\\\\Steam"

[Software\\\\Valve\\\\Steam\\\\ActiveProcess] 1792813400
#time=1dd6369cfefa3fa
"SteamClientDll64"="C:\\\\Program Files (x86)\\\\Steam\\\\steamclient64.dll"
"SteamPath"="C:\\\\Program Files (x86)\\\\Steam"
"Universe"="Public"
`

/** A Phase 52 forwarder: a PE stub carrying the version-resource description in UTF-16LE. */
const FORWARDER = Buffer.concat([
  Buffer.from('MZ-fwd'),
  Buffer.from('GameLib steamclient forwarder', 'utf16le')
])

/** The files every case starts from: a game exe in a Steam-shaped bottle, a ready Valve client and a ready component. */
function baseFiles(): Record<string, string> {
  const files: Record<string, string> = { [EXE]: 'MZ-exe' }
  for (const n of VALVE_FILES) files[`${VALVE}/${n}`] = `MZ-valve-${n}`
  for (const n of COMPONENT_FILES) files[`${COMP}/${n}`] = `MZ-comp-${n}`
  return files
}

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

/** What a case may change in the stage's input; paths are HOME-relative. */
interface StageOver {
  appId?: string
  bottleName?: string
  exePath?: string
  installRoot?: string
  extraExeDirs?: string[]
  stageLogDir?: string
  aborted?: boolean
}

/** A `stage_drm_bottle` step: the input changes and the scripted answers, in order. */
interface StageStep {
  kind: 'stage'
  over?: StageOver
  regs?: StageRegReply[]
  processes?: string[][]
  /** The depot select answers, in order. */
  select?: DepotSpec[]
}

interface EditStep {
  kind: 'edit'
  /** HOME-relative. */
  path: string
  text: string
}

type Step = StageStep | EditStep

interface StageCase {
  id: string
  tag?: GateTag
  /** Files added to (or replacing) the base files; the base files named in `omit` are left out. */
  files?: Record<string, string>
  omit?: string[]
  /** Files whose bytes are not text (HOME-relative path to its bytes). */
  binary?: Record<string, Buffer>
  /** A tree the case needs that text files cannot say (directories, links). */
  tree?: (home: string) => CloneTreeSeed
  steps: Step[]
}

const OK: StageRegReply = { code: 0 }
const FOUR_OK: StageRegReply[] = [OK, OK, OK, OK]

const stage = (over: Partial<StageStep> = {}): StageStep => ({
  kind: 'stage',
  regs: FOUR_OK,
  ...over
})

/** A refusal that happens before any `reg add`. */
const refused = (over: StageOver): StageStep => ({
  kind: 'stage',
  over,
  regs: []
})

const CASES: StageCase[] = [
  {
    id: ID('fresh-bottle'),
    steps: [stage()]
  },
  {
    id: ID('a-staged-bottle-is-left-alone-on-a-second-run'),
    steps: [
      stage(),
      { kind: 'edit', path: USER_REG, text: STAGED_REG },
      stage({ regs: [] })
    ]
  },
  {
    id: ID('a-user-reg-missing-a-value-is-written-again'),
    files: { [USER_REG]: STAGED_REG.replace('"Universe"="Public"\n', '') },
    steps: [stage()]
  },
  {
    id: ID('a-user-reg-already-staged-writes-no-registry'),
    files: { [USER_REG]: STAGED_REG },
    steps: [stage({ regs: [] })]
  },
  {
    id: ID('a-stale-staged-file-is-replaced'),
    files: { [`${STEAM}/steam.exe`]: 'MZ-stale' },
    steps: [stage()]
  },
  {
    id: ID('a-staged-file-that-is-already-current-is-not-written'),
    files: { [`${STEAM}/steam.exe`]: 'MZ-comp-steam.exe' },
    steps: [stage()]
  },
  {
    id: ID('a-missing-steam-folder-is-made'),
    omit: [EXE],
    files: { [`${DRIVE_C}/Games/Grim Dawn/Game.exe`]: 'MZ-exe' },
    tree: () => ({ dirs: [PF86] }),
    steps: [
      stage({
        over: {
          exePath: `${DRIVE_C}/Games/Grim Dawn/Game.exe`,
          installRoot: `${DRIVE_C}/Games/Grim Dawn`
        }
      })
    ]
  },
  {
    id: ID('a-shim-with-a-backup-is-restored-and-the-cfg-removed'),
    files: {
      [GAME_DLL]: SHIM,
      [`${GAME_DLL}.gamelib-orig`]: ORIGINAL,
      [`${INSTALL}/gamelib_bridge.cfg`]: 'cfg'
    },
    steps: [stage()]
  },
  {
    id: ID('a-game-own-steam-api-is-left-alone-beside-a-backup'),
    files: {
      [GAME_DLL]: ORIGINAL,
      [`${GAME_DLL}.gamelib-orig`]: 'MZ-older-original'
    },
    steps: [stage()]
  },
  {
    id: ID('shipping-folder-artifacts-are-removed-through-extra-exe-dirs'),
    files: { [`${INSTALL}/Game/Binaries/Win64/gamelib_bridge.cfg`]: 'cfg' },
    binary: { [`${INSTALL}/Game/Binaries/Win64/steamclient64.dll`]: FORWARDER },
    steps: [
      stage({ over: { extraExeDirs: [`${INSTALL}/Game/Binaries/Win64`] } })
    ]
  },
  {
    id: ID('a-foreign-steamclient64-is-left-in-place'),
    files: { [`${INSTALL}/steamclient64.dll`]: 'MZ-foreign' },
    steps: [stage()]
  },
  {
    id: ID('an-extra-exe-dir-outside-drive-c-removes-nothing'),
    files: { [`${INSTALL}/gamelib_bridge.cfg`]: 'cfg' },
    steps: [refused({ extraExeDirs: ['elsewhere'] })]
  },
  {
    id: ID('an-empty-extra-exe-dir-list-behaves-as-before'),
    steps: [stage({ over: { extraExeDirs: [] } })]
  },
  {
    id: ID('a-non-numeric-app-id-is-refused'),
    steps: [refused({ appId: 'abc' })]
  },
  {
    id: ID('a-bottle-name-with-a-parent-segment-is-refused'),
    steps: [refused({ bottleName: '../x' })]
  },
  {
    id: ID('an-exe-outside-the-bottle-is-refused'),
    steps: [refused({ exePath: 'elsewhere/x.exe' })]
  },
  {
    id: ID('an-install-root-outside-the-bottle-is-refused'),
    steps: [refused({ installRoot: 'elsewhere' })]
  },
  {
    id: ID('a-32-bit-prefix-is-refused'),
    omit: [EXE],
    files: { [`${DRIVE_C}/Program Files/Game/Game.exe`]: 'MZ' },
    steps: [
      refused({
        exePath: `${DRIVE_C}/Program Files/Game/Game.exe`,
        installRoot: `${DRIVE_C}/Program Files/Game`
      })
    ]
  },
  {
    id: ID('a-linked-steam-folder-is-refused'),
    omit: [EXE],
    tree: (home) => ({
      dirs: [PF86, 'elsewhere'],
      links: { [STEAM]: join(home, 'elsewhere') }
    }),
    steps: [refused({})]
  },
  {
    id: ID('a-bottle-holding-a-steam-client-is-refused'),
    files: { [`${STEAM}/steamui.dll`]: 'MZ' },
    steps: [refused({})]
  },
  {
    id: ID('a-missing-source-is-refused'),
    omit: [`${VALVE}/tier0_s64.dll`],
    steps: [refused({})]
  },
  {
    id: ID('a-linked-source-is-refused'),
    omit: [`${COMP}/lsteamclient.dll`],
    files: { 'real.dll': 'MZ-x' },
    tree: (home) => ({
      links: { [`${COMP}/lsteamclient.dll`]: join(home, 'real.dll') }
    }),
    steps: [refused({})]
  },
  {
    id: ID('a-source-that-is-not-a-pe-file-is-refused'),
    files: { [`${COMP}/steam.exe`]: 'ELF-nope' },
    steps: [refused({})]
  },
  {
    id: ID('a-linked-destination-is-refused-and-its-target-untouched'),
    files: { 'victim.exe': 'victim' },
    tree: (home) => ({
      links: { [`${STEAM}/steam.exe`]: join(home, 'victim.exe') }
    }),
    steps: [refused({})]
  },
  {
    id: ID('a-pre-aborted-signal-is-refused-before-any-write'),
    steps: [refused({ aborted: true })]
  },
  {
    id: ID('a-failing-reg-add-is-a-bottle-stage-error'),
    steps: [stage({ regs: [{ code: 1, stderr: 'boom' }] })]
  },
  {
    id: ID('rerun-over-a-tcp-bottle'),
    files: {
      [GAME_DLL]: SHIM,
      [`${GAME_DLL}.gamelib-orig`]: ORIGINAL,
      [`${INSTALL}/x64/steam_api64.dll`]: SHIM,
      [`${INSTALL}/x64/steam_api64.dll.gamelib-orig`]: 'MZ-original-x64',
      [`${INSTALL}/gamelib_bridge.cfg`]: 'cfg',
      [`${INSTALL}/compat/gamelib_bridge.cfg`]: 'cfg'
    },
    binary: { [`${INSTALL}/steamclient64.dll`]: FORWARDER },
    steps: [stage()]
  },
  {
    id: ID('a-shim-without-a-backup-is-fetched-from-the-depot-then-staged'),
    files: { [GAME_DLL]: SHIM },
    steps: [
      stage({
        select: [
          {
            status: 'done',
            files: [{ filename: 'steam_api64.dll', text: 'MZ-depot-original' }]
          }
        ]
      })
    ]
  },
  {
    id: ID('a-reg-add-that-times-out-is-retried-once-on-a-fresh-session'),
    steps: [
      stage({
        regs: [{ timedOut: true }, OK, OK, OK, OK],
        processes: [['11:97.5:wineserver', '12:0.0:steam.exe']]
      })
    ]
  },
  {
    id: ID('a-timeout-on-the-third-value-retries-all-four'),
    steps: [
      stage({
        regs: [OK, OK, { timedOut: true }, OK, OK, OK, OK],
        processes: [['13:0.0:winedevice.exe']]
      })
    ]
  },
  {
    id: ID('two-attempts-that-both-time-out-fail-the-stage'),
    steps: [
      stage({
        regs: [{ timedOut: true }, { timedOut: true }],
        processes: [['11:97.5:wineserver'], ['11:97.5:wineserver']]
      })
    ]
  },
  {
    id: ID('a-failing-second-value-is-not-retried-and-ends-no-session'),
    steps: [stage({ regs: [OK, { code: 1, stderr: 'denied' }] })]
  },
  {
    id: ID(
      'a-failing-reg-add-reports-only-the-first-hundred-and-twenty-characters'
    ),
    steps: [stage({ regs: [{ code: 5, stderr: 'x'.repeat(300) }] })]
  },
  {
    id: ID('the-stage-opens-a-wine-log-and-marks-attempt-zero'),
    steps: [stage({ over: { stageLogDir: TRACE } })]
  },
  {
    id: ID('a-timed-out-attempt-is-written-to-the-stage-log-before-the-retry'),
    steps: [
      stage({
        over: { stageLogDir: TRACE },
        regs: [{ timedOut: true }, OK, OK, OK, OK],
        processes: [['11:97.5:wineserver']]
      })
    ]
  },
  {
    id: ID('an-already-staged-bottle-opens-no-stage-log'),
    files: { [USER_REG]: STAGED_REG },
    steps: [stage({ over: { stageLogDir: TRACE }, regs: [] })]
  },
  {
    id: ID(
      'old-stage-logs-are-pruned-to-eight-an-app-and-nothing-else-is-touched'
    ),
    files: {
      ...Object.fromEntries(
        Array.from({ length: 10 }, (_, i) => [
          `${TRACE}/1-${i + 1}.stage.wine.log`,
          `old ${i + 1}`
        ])
      ),
      [`${TRACE}/2-1.stage.wine.log`]: 'another app',
      [`${TRACE}/1-5.wine.log`]: 'a launch wine log',
      [`${TRACE}/1-5.log`]: 'a launch trace',
      [`${TRACE}/1-x.stage.wine.log`]: 'not a stage log id'
    },
    steps: [stage({ over: { stageLogDir: TRACE } })]
  },
  {
    id: ID('a-linked-trace-root-writes-no-log-and-the-stage-goes-on'),
    tree: (home) => ({
      dirs: [
        'elsewhere',
        'Library/Application Support/GameLib/steam-bridge/drm'
      ],
      links: { [TRACE]: join(home, 'elsewhere') }
    }),
    steps: [stage({ over: { stageLogDir: TRACE } })]
  },
  {
    id: ID('a-link-planted-at-the-stage-log-name-is-never-followed'),
    files: { 'victim.log': 'victim' },
    tree: (home) => ({
      dirs: [TRACE],
      links: {
        [`${TRACE}/1-1795953600000.stage.wine.log`]: join(home, 'victim.log')
      }
    }),
    steps: [stage({ over: { stageLogDir: TRACE } })]
  },
  {
    id: ID('a-shim-whose-depot-download-fails-refuses-before-staging'),
    files: { [GAME_DLL]: SHIM, [`${INSTALL}/gamelib_bridge.cfg`]: 'cfg' },
    steps: [
      {
        kind: 'stage',
        regs: [],
        select: [{ status: 'error', error: 'depot unavailable' }]
      }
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

function seedCase(p: SteamBridgeOracleProfile, def: StageCase): Seed {
  const files = { ...baseFiles() }
  for (const rel of def.omit ?? []) delete files[rel]
  Object.assign(files, def.files)
  const seed: Seed = { config: null, files: seedFiles(p, files) }
  const config: Record<string, unknown> = {}
  if (def.tree) {
    const record = seedCloneTree(p, def.tree(p.home))
    Object.assign(config, record.config)
  }
  if (def.binary) config.binary = seedBinaryFiles(p, def.binary)
  if (Object.keys(config).length > 0) seed.config = config
  return seed
}

async function runStep(
  p: SteamBridgeOracleProfile,
  step: StageStep
): Promise<GoldenStep> {
  const over = step.over ?? {}
  const at = (rel: string): string => join(p.home, ...rel.split('/'))
  const abort = new AbortController()
  if (over.aborted) abort.abort()
  const input: StageDrmBottleInput = {
    appId: over.appId ?? APP,
    bottleName: over.bottleName ?? BOTTLE_NAME,
    bottleSettings: { wineVersion: { name: 'clone' } } as never,
    exePath: at(over.exePath ?? EXE),
    installRoot: at(over.installRoot ?? INSTALL),
    installdir: 'Grim Dawn',
    valveClientDir: at(VALVE),
    componentDir: at(COMP),
    extraExeDirs: (over.extraExeDirs ?? []).map(at),
    ...(over.stageLogDir ? { stageLogDir: at(over.stageLogDir) } : {}),
    signal: abort.signal
  }
  const rig = createStageRig(p)
  for (const reply of step.regs ?? []) rig.scriptReg(reply)
  for (const list of step.processes ?? []) rig.scriptProcesses(list)
  const depot = scriptDepot(p, step.select ?? [])
  const deps = {
    commandRunner: { runWineCommand: jest.fn() },
    spawnAsync: jest.fn(),
    runner: {},
    config: { getSettings: () => ({}) },
    paths: { userHome: p.home },
    requestRustInvoke: p.requestRustInvoke,
    runReg: rig.runReg,
    listBottleProcesses: rig.listBottleProcesses,
    endStageSession: rig.endStageSession,
    regTimeoutMs: rig.regTimeoutMs
  }
  const result = await stageDrmBottle(input, deps as never)
  rig.finish()
  depot.finish()
  const tree: BottlesManifestEntry[] = bottlesManifest(p.home)
  return {
    ...recordStep(
      p,
      'stage_drm_bottle',
      {
        appId: input.appId,
        bottleName: input.bottleName,
        exePath: input.exePath,
        installRoot: input.installRoot,
        installdir: input.installdir,
        valveClientDir: input.valveClientDir,
        componentDir: input.componentDir,
        extraExeDirs: input.extraExeDirs ?? [],
        stageLogDir: input.stageLogDir ?? null,
        aborted: over.aborted === true,
        regTimeoutMs: STAGE_REG_TEST_TIMEOUT_MS
      },
      result
    ),
    tree
  }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: StageCase
): Promise<{ seed: Seed; steps: GoldenStep[] }> {
  const seed = seedCase(p, def)
  const steps: GoldenStep[] = []
  for (const step of def.steps) {
    if (step.kind === 'edit') {
      writeFileSync(join(p.home, ...step.path.split('/')), step.text)
      steps.push(
        recordStep(
          p,
          'edit_file',
          { path: `<HOME>/${step.path}`, text: step.text },
          null
        )
      )
      continue
    }
    steps.push(await runStep(p, step))
  }
  return { seed, steps }
}

describe('steam bridge oracle: drm_stage', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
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
    syncManifest(FAMILY, CASE_IDS, DRM_STAGE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DRM_STAGE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DRM_STAGE_FLOOR)
  })

  it('names every case once', () => {
    expect(new Set(CASE_IDS).size).toBe(CASE_IDS.length)
  })
})
