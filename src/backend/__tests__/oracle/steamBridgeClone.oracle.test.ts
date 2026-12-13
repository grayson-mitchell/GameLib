/**
 * The clone core oracle (Phase 97.1-04, D-07, D-08): the `clone` golden family the Rust `clone::{detect, verify, sign, fs,
 * runner_settings}` modules are held to (record before port, 95 D-03). It drives the real `runnerCrossover.ts`,
 * `runnerVerify.ts`, `runnerEntitlements.ts`, `overlayRunnerClone.ts` and `bridgeBottle.ts` exports over a fake HOME and
 * the scripted tool runner of `steamBridgeOracle/drmRig.ts`: no process runs, no real CrossOver is read.
 *
 * A step records `{ op, input, result, spawns, files }`; `spawns` is every tool call in order as `{ argv, timeoutMs, reply }`
 * (`argv` is `[tool, ...args]`), and a case's `seed` carries the clone tree (`files`, plus `config.modes`, `config.links`,
 * `config.mtimes`, `config.dirs`, and the `config.standIn` the detect cases use).
 *
 * The one stand-in. The pinned ntdll row is keyed by the REAL clean ntdll's sha256, which a synthetic file cannot have.
 * A detect case therefore seeds a text ntdll and hands the TypeScript's `findRow` seam a finder that maps that file's sha256
 * to the pinned clean sha256 (`config.standIn.sha256`); every other hash looks up the pinned table as it is. The Rust replay
 * hands `detect_crossover_with` the same finder. The row, the allowlist and the patched hash the answer carries are the
 * pinned ones.
 *
 * - `detect_crossover`: `input` is `{ policy, binDir, appFolder, platform }` (`policy` is `drm` or `overlay`); `result` is
 *   `{ status: 'ok', appPath, cxRoot, binDir, crossoverBuild, ... }` (DRM adds `cleanNtdllSha256`, `rowBuild`,
 *   `patchedSha256` and `supportedBuilds`) or `{ status: 'error', step, cause }`.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { createHash } from 'crypto'
import { join } from 'path'
import {
  NTDLL_REL,
  detectAllowedCrossover
} from 'backend/storeManagers/steam/bridge/drm/runnerCrossover'
import {
  NTDLL_PATCH_ROWS,
  findNtdllPatchRow,
  type NtdllPatchRow
} from 'backend/storeManagers/steam/bridge/drm/ntdllPatchTable'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  createCloneRig,
  seedCloneTree,
  toolReply,
  type CloneRig,
  type CloneTreeSeed
} from 'backend/testUtils/steamBridgeOracle/drmRig'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'clone'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const CLONE_FLOOR = 1

const ID = (name: string): string => `${FAMILY}--${name}`

const sha256 = (text: string): string =>
  createHash('sha256').update(text).digest('hex')

/** The installed CrossOver, inside the fake HOME. */
const APP = 'Applications/CrossOver.app'
const CX = `${APP}/Contents/SharedSupport/CrossOver`
const BIN = `${CX}/bin`
const NTDLL_FILE = `${CX}/${NTDLL_REL.split('\\').join('/')}`

/** The text of the synthetic clean ntdll the detect cases seed. */
const SYNTHETIC_NTDLL = 'synthetic clean ntdll for the 97.1 detect cases'

/** The pinned row's clean sha256: what the stand-in finder maps the synthetic file's hash to. */
const PINNED = ((): NtdllPatchRow => {
  const row = NTDLL_PATCH_ROWS['26.3.0.39832']
  if (!row) throw new Error('the pinned ntdll row is missing')
  return row
})()

interface Ctx {
  home: string
  rig: CloneRig
  detect(
    policy: 'drm' | 'overlay',
    opts: {
      binDir: string | null
      appFolder?: string
      platform?: 'darwin' | 'linux'
    }
  ): Promise<void>
}

interface CloneCase {
  id: string
  tag?: GateTag
  seed: CloneTreeSeed
  run(c: Ctx): Promise<void>
}

/** The stand-in finder: the synthetic file's hash is the pinned clean hash, every other hash is looked up as it is. */
const standInFinder = (build: string, sha: string) =>
  findNtdllPatchRow(
    build,
    sha === sha256(SYNTHETIC_NTDLL) ? PINNED.cleanSha256 : sha
  )

const CASES: CloneCase[] = [
  {
    id: ID('detect-drm-allowed'),
    seed: {
      files: { [NTDLL_FILE]: SYNTHETIC_NTDLL },
      extra: { standIn: { sha256: sha256(SYNTHETIC_NTDLL) } }
    },
    run: async (c) => {
      c.rig.script(toolReply.ok('26.3.0.39832\n'))
      await c.detect('drm', { binDir: join(c.home, BIN) })
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

async function runCase(
  p: SteamBridgeOracleProfile,
  def: CloneCase
): Promise<{ seed: GoldenSeed; steps: GoldenStep[] }> {
  const rig = createCloneRig(p)
  const record = seedCloneTree(p, def.seed)
  const steps: GoldenStep[] = []
  const rec = (op: string, input: unknown, result: unknown): void => {
    steps.push(recordStep(p, op, input, result))
  }
  const ctx: Ctx = {
    home: p.home,
    rig,
    detect: async (policy, opts) => {
      const platform = opts.platform ?? 'darwin'
      const resolve = async (): Promise<string | undefined> =>
        opts.binDir ?? undefined
      const deps = {
        runTool: rig.runTool,
        runner: { run: () => Promise.reject(new Error('unscripted runner')) },
        requestRustInvoke: p.requestRustInvoke,
        resolveCrossoverBinDir: resolve,
        findRow: standInFinder,
        platform
      } as unknown as Parameters<typeof detectAllowedCrossover>[1]
      const opt = {
        ...(opts.binDir ? { crossoverBinDir: opts.binDir } : {}),
        ...(opts.appFolder ? { appFolder: opts.appFolder } : {})
      }
      const input = {
        policy,
        binDir: opts.binDir,
        appFolder: opts.appFolder ?? null,
        platform
      }
      const got = await detectAllowedCrossover(opt, deps)
      rec(
        'detect_crossover',
        input,
        got.status === 'ok'
          ? {
              status: 'ok',
              appPath: got.appPath,
              cxRoot: got.cxRoot,
              binDir: got.binDir,
              crossoverBuild: got.crossoverBuild,
              cleanNtdllSha256: got.cleanNtdllSha256,
              rowBuild: got.row.crossoverBuild,
              patchedSha256: got.row.patchedSha256,
              supportedBuilds: got.supportedBuilds
            }
          : { status: 'error', step: got.step, cause: got.cause }
      )
    }
  }
  await def.run(ctx)
  rig.finish()
  return {
    seed: {
      config: Object.keys(record.config).length > 0 ? record.config : null,
      library: null,
      stores: {},
      files: record.files
    },
    steps
  }
}

describe('steam bridge oracle: clone', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag ?? 'none',
          seed,
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, CLONE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, CLONE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, CLONE_FLOOR)
  })

  it('pins the supported build the detect cases stand in for', () => {
    expect(PINNED.crossoverBuild).toBe('26.3.0.39832')
  })
})
