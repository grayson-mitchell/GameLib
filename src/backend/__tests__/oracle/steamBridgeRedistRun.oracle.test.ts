/**
 * The shared-redist runner oracle (Phase 95.1-01, D-14): the golden/redist_run family the Rust
 * `gamelib-steambridge` redist runner is held to, byte for byte.
 *
 * Drives the real `createSharedRedistInstaller().installSteamBridgeSharedRedists` on a fresh fake HOME
 * through the redist rig (`redistRig.ts`): wine, the Rust download and the session-end helper are
 * scripted per call, everything else (the ledger on disk, the version gate answered over the real
 * file, the known-fix profile read, the status frames, the session-end guards) is the production code.
 * One step is one call. Its `input` holds the app id, the bottle settings and the options; `result`
 * holds `{ ledger }`, the ledger file's final bytes or null; `rust` holds `steaminstall_shared_redist`,
 * every `wine_run_command` (with the `timeoutMs` the TS armed for it), the `engine_*` calls of a
 * session end and `steaminstall_cancel`; `emits` and `bus` hold the `gameStatusUpdate` frames; `spawns`
 * holds the session end's `wineserver -k`; `files` holds the ledger and backup effects. The ledger gate
 * channels are answered and not recorded (see the rig).
 *
 * This plan records the tracer (one case, end to end); 95.1-02 records the rest of the family through
 * the same rig. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists here,
 * never from Rust); the default run recomputes and compares byte for byte. Every case runs on a fresh
 * fake HOME, with synthetic ids.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import type { GameSettings } from 'common/types'
import {
  RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
  RUST_ENGINE_CX_RESOLVE_BIN_DIR,
  RUST_STEAMINSTALL_SHARED_REDIST
} from 'common/types/sidecarTransport'
import { createSharedRedistInstaller } from 'backend/storeManagers/steam/bridge/sharedRedistInstall'
import {
  classifySharedRedist,
  type InstallScriptEntry
} from 'backend/storeManagers/steam/bridge/sharedRedists'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  createRedistRig,
  EXIT_OK,
  REG_ABSENT,
  type RedistRig
} from 'backend/testUtils/steamBridgeOracle/redistRig'

const FAMILY = 'redist_run'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor; 95.1-02 raises it with the rest of the family.
 */
const REDIST_RUN_FLOOR = 1

/** A synthetic app id, never a real title. */
const APP_ID = '1000000'

/** A synthetic cache the downloaded depots sit in, a host path the TS turns into `Z:\...`. */
const DEPOT_ROOT = '/cache/steamapps/common/Steamworks Shared'

/** A synthetic CrossOver `bin` directory Rust's lookup answers for the stock session end. */
const CX_BIN =
  '/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'

const ENTRIES = JSON.parse(
  readFileSync(
    join(
      __dirname,
      '..',
      '..',
      'storeManagers',
      'steam',
      'bridge',
      '__tests__',
      'fixtures',
      'sharedRedists',
      'entries.json'
    ),
    'utf8'
  )
) as Record<string, InstallScriptEntry[]>

/** The shape of the `steaminstall_shared_redist` reply the TS narrows (one depot). */
interface DepotReply {
  depotId: string
  gid: string
  kind: string
  label: string
  installDirHost: string
  entries: InstallScriptEntry[]
}

/** A depot as Rust's download answers it, from a recorded installscript entry list. */
function depot(
  id: string,
  file: string,
  scriptPath: string,
  pick: (entries: InstallScriptEntry[]) => InstallScriptEntry[] = (e) => e
): DepotReply {
  const entries = pick(ENTRIES[file]!)
  const { kind, label } = classifySharedRedist(scriptPath, entries)
  return {
    depotId: id,
    gid: `gid-${id}`,
    kind,
    label: label ?? `depot ${id}`,
    installDirHost: DEPOT_ROOT,
    entries
  }
}

interface Ctx {
  p: SteamBridgeOracleProfile
  rig: RedistRig
  /** Scripts the session end (the CrossOver lookup, the `wineserver -k` helper, the reap) `times` times. */
  scriptSessionEnds(times: number): void
  /** Runs the real installer once and records one step. */
  install(input: {
    appId: string
    bottleSettings: GameSettings
    opts?: { allowLogon?: boolean }
  }): Promise<void>
}

interface RedistRunCase {
  id: string
  /** The seed the case builds in the fake HOME, as the golden's `seed.files`. */
  seed(rig: RedistRig): Record<string, string>
  run(ctx: Ctx): Promise<void>
}

const CASES: RedistRunCase[] = [
  {
    id: 'run--vcredist-installs-marks-and-settles',
    seed: (rig) => rig.seedBottle(APP_ID),
    run: async (c) => {
      c.p.scriptRust(RUST_STEAMINSTALL_SHARED_REDIST, {
        status: 'ok',
        depots: [
          depot(
            '228983',
            '228983-vcredist-2010.vdf',
            '_CommonRedist\\vcredist\\2010\\installscript.vdf',
            (entries) => entries.filter((e) => e.name === 'x86')
          )
        ],
        failed: [],
        skipped: []
      })
      c.scriptSessionEnds(2)
      // HasRunKey query (unmarked), Graphics query (absent), Graphics add null, installer exit 0,
      // HasRunKey add, Graphics delete, Graphics verify query (absent).
      c.rig.scriptWine(
        REG_ABSENT,
        REG_ABSENT,
        EXIT_OK,
        EXIT_OK,
        EXIT_OK,
        EXIT_OK,
        REG_ABSENT
      )
      await c.install({
        appId: APP_ID,
        bottleSettings: c.rig.bottleSettings(APP_ID)
      })
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id).sort()

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(def: RedistRunCase): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const rig = createRedistRig(p)
    try {
      const seedFilesRecorded = def.seed(rig)
      const installer = createSharedRedistInstaller()
      const steps: GoldenStep[] = []
      const ctx: Ctx = {
        p,
        rig,
        scriptSessionEnds: (times) => {
          p.scriptRust(RUST_ENGINE_CX_RESOLVE_BIN_DIR, CX_BIN)
          p.scriptRust(RUST_ENGINE_BOTTLE_REAP_SURVIVORS, {
            found: [],
            terminated: 0,
            killed: 0,
            kept: []
          })
          for (let i = 0; i < times; i++) {
            p.scriptSpawn({ code: 0, stdout: '', stderr: '' })
          }
        },
        install: async (input) => {
          await installer.installSteamBridgeSharedRedists(
            rig.deps,
            input.appId,
            input.bottleSettings,
            undefined,
            input.opts
          )
          steps.push(
            recordStep(
              p,
              'installSteamBridgeSharedRedists',
              {
                appId: input.appId,
                bottleSettings: input.bottleSettings,
                opts: input.opts ?? null
              },
              { ledger: rig.readLedgerBytes(input.appId) }
            )
          )
        }
      }
      await def.run(ctx)
      rig.finish()

      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: 'none',
          seed: { config: { appId: APP_ID }, files: seedFilesRecorded },
          steps
        }),
        MODE
      )
    } finally {
      rig.dispose()
    }
  })
}

describe('steam bridge oracle: redist_run', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, REDIST_RUN_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, REDIST_RUN_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, REDIST_RUN_FLOOR)
  })
})
