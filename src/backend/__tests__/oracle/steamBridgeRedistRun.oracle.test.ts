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
 * 95.1-01 recorded the tracer (one case, end to end); 95.1-02 records the rest of the family through
 * the same rig: one case per `it` of `sharedRedistInstall.test.ts`, arranged the way that `it` arranges
 * it, plus the two join cases the Q6 quirk fix needs. A case whose arrangement is a rule rather than a
 * count (the registry is empty, one installer fails, the Graphics value is stateful) scripts wine through
 * `rig.scriptWineDefault`. A step's `input` may also carry `before` (the files written into the profile
 * before the call), `abort` (when the call's signal fired) and `gate` is a case-level arrangement in
 * `seed.config`. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists here,
 * never from Rust); the default run recomputes and compares byte for byte. Every case runs on a fresh
 * fake HOME, with synthetic ids.
 */
import type { GameSettings } from 'common/types'
import {
  RUST_ENGINE_BOTTLE_KILL_WINESERVER,
  RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
  RUST_ENGINE_CX_RESOLVE_BIN_DIR,
  RUST_STEAMINSTALL_CANCEL,
  RUST_STEAMINSTALL_SHARED_REDIST
} from 'common/types/sidecarTransport'
import {
  createSharedRedistInstaller,
  REDIST_FAILURE_BACKOFF_AFTER,
  REDIST_FAILURE_BACKOFF_MS
} from 'backend/storeManagers/steam/bridge/sharedRedistInstall'
import {
  classifySharedRedist,
  type InstallScriptEntry
} from 'backend/storeManagers/steam/bridge/sharedRedists'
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
  createRedistRig,
  EXIT_OK,
  HANGS,
  loadRedistEntryFixtures,
  REG_ABSENT,
  type RedistRig,
  type RedistRigOptions,
  type WineReply,
  type WineScript
} from 'backend/testUtils/steamBridgeOracle/redistRig'
import { yieldUntil } from 'backend/testUtils/yieldUntil'

const FAMILY = 'redist_run'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor: measured 2026-12-09 as the number of case files after the tracer pass
 * of 95.1-02 (one case per describe group of `sharedRedistInstall.test.ts`).
 */
const REDIST_RUN_FLOOR = 11

/** A synthetic app id, never a real title. */
const APP_ID = '1000000'

/** A synthetic cache the downloaded depots sit in, a host path the TS turns into `Z:\...`. */
const DEPOT_ROOT = '/cache/steamapps/common/Steamworks Shared'

/** A synthetic CrossOver `bin` directory Rust's lookup answers for the stock session end. */
const CX_BIN =
  '/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'

const ENTRIES = loadRedistEntryFixtures()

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

/** The ids and keys the cases below share. */
const DRIVERS = 'HKEY_CURRENT_USER\\Software\\Wine\\Drivers'
const DX_KEY =
  'hkey_local_machine\\software\\valve\\steam\\apps\\commonredist\\directx\\jun2010|dxsetup'
const BOTTLE_REL = `Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-${APP_ID}`

const dx = (): DepotReply =>
  depot(
    '228990',
    '228990-directx-jun2010.vdf',
    '_CommonRedist\\DirectX\\Jun2010\\installscript.vdf'
  )
const vc2010 = (): DepotReply =>
  depot(
    '228983',
    '228983-vcredist-2010.vdf',
    '_CommonRedist\\vcredist\\2010\\installscript.vdf'
  )
/** What `steaminstall_shared_redist` answers for a finished download. */
const ok = (
  depots: DepotReply[],
  extra: { failed?: string[]; skipped?: string[] } = {}
) => ({ status: 'ok', depots, failed: [], skipped: [], ...extra })

/** The reply that holds no depot, with the status the client reports. */
const nothing = (status: 'offline' | 'none') => ({
  status,
  depots: [],
  failed: [],
  skipped: []
})

// ---------------------------------------------------------------------------------------------
// Wine scripts (a rule of the arrangement, not a count: the TS suite's `defaultWine`)
// ---------------------------------------------------------------------------------------------

type WineCommand = Parameters<
  Extract<WineScript, (...a: never[]) => unknown>
>[0]

const partsOf = (command: WineCommand): string[] => command.commandParts ?? []
const isGfx = (p: string[]): boolean => p[2] === DRIVERS
const isRegQuery = (p: string[]): boolean => p[0] === 'reg' && p[1] === 'query'
const exe = (p: string[], name: string): boolean => (p[0] ?? '').endsWith(name)

/** Registry queries find nothing, every other call exits 0, unless `overrides` answers. */
function defaultWine(
  overrides: (p: string[]) => WineReply | undefined = () => undefined
): WineScript {
  return (command) => {
    const p = partsOf(command)
    return overrides(p) ?? (isRegQuery(p) ? REG_ABSENT : EXIT_OK)
  }
}

/** A Graphics value the fake tracks the way `wine reg` reports it (`initial` null = no value). */
function gfxWine(
  initial: string | null,
  hooks: (p: string[]) => WineReply | undefined = () => undefined
): WineScript {
  let value = initial
  return (command) => {
    const p = partsOf(command)
    const h = hooks(p)
    if (h !== undefined) return h
    if (isGfx(p)) {
      if (p[1] === 'add') value = p[8] ?? null
      if (p[1] === 'delete') value = null
      if (p[1] === 'query') {
        return value === null
          ? REG_ABSENT
          : {
              code: 0,
              stdout: `${DRIVERS}\r\n    Graphics    REG_SZ    ${value}\r\n`
            }
      }
      return EXIT_OK
    }
    return isRegQuery(p) ? REG_ABSENT : EXIT_OK
  }
}

// ---------------------------------------------------------------------------------------------
// What a case seeds
// ---------------------------------------------------------------------------------------------

/** A ledger holding an interrupted null display window (`prior: 'mac'`), at `version`. */
const pendingRestore = (version: number): string =>
  JSON.stringify({
    version,
    done: { [DX_KEY]: 'gid-228990' },
    timedOut: {},
    failures: {},
    rejected: {},
    markPending: {},
    displayDriver: { prior: 'mac', at: '2026-01-01T00:00:00.000Z' }
  })

/** The seed of a per-game bottle plus the ledger `content` in it. */
function seedWithLedger(
  rig: RedistRig,
  p: SteamBridgeOracleProfile,
  content: string
): Record<string, string> {
  return {
    ...rig.seedBottle(APP_ID),
    ...seedFiles(p, { [rig.ledgerRel(APP_ID)]: content })
  }
}

/** The bundled Wine Mono installer an engine ships (the H1 repair looks for it). */
const MONO_MSI =
  'engine/share/wine/mono/wine-mono-11.3.0/support/winemono-support.msi'

/** Settings of a per-game bottle run by a bundled engine rooted at `root` (under the fake HOME). */
function engineSettings(
  root: string,
  type: 'wine' | 'crossover' = 'wine',
  name = 'built-in'
): GameSettings {
  return {
    wineCrossoverBottle: `GameLibSteamBridge-${APP_ID}`,
    wineVersion: {
      type,
      bin: `${root}/bin/wine`,
      name,
      wineserver: `${root}/bin/wineserver`
    }
  } as unknown as GameSettings
}

interface InstallInput {
  appId?: string
  bottleSettings?: GameSettings
  opts?: { allowLogon?: boolean }
  signal?: AbortSignal
  /** When the signal fires, as the golden's `input.abort` words it (the signal itself is not data). */
  abort?: string
  /** Writes files into the profile before the call and returns them: the golden's `input.before`. */
  before?: () => Record<string, string>
}

interface Pending {
  /** The promise the installer returned, untouched (a join case compares two of these). */
  promise: Promise<unknown>
  /** Settles once the call has finished and its step is recorded. */
  done: Promise<void>
}

interface Ctx {
  p: SteamBridgeOracleProfile
  rig: RedistRig
  /** Root of the fake profile, for a case that builds engine settings under it. */
  home: string
  /**
   * Scripts the session end (the CrossOver lookup, the engine `wineserver -k`, the reap) and queues the
   * `wineserver -k` helper runs it will make: a count of clean exits, or the replies themselves. The
   * case fails when the steps record a different number of helper runs.
   */
  scriptSessionEnds(spawns: number | unknown[]): void
  /**
   * Scripts `steaminstall_shared_redist`: each call takes the next reply, the last one repeats. A reply
   * may be a function of the request args (it may throw, or return a pending promise).
   */
  scriptDownload(...replies: unknown[]): void
  /** Starts the real installer and records one step when it settles. */
  start(input: InstallInput, result?: () => Record<string, unknown>): Pending
  /** `start`, then waits for the step. */
  install(input: InstallInput): Promise<void>
  /** Records a step for something the case observed rather than called. */
  observe(op: string, input: unknown, result: unknown): void
}

interface RedistRunCase {
  id: string
  /** How Rust's ledger gate and backup answer, when the case changes it (recorded in `seed.config`). */
  gate?: RedistRigOptions['gate']
  /** The seed the case builds in the fake HOME, as the golden's `seed.files`. */
  seed(rig: RedistRig, p: SteamBridgeOracleProfile): Record<string, string>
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
      await c.install({})
    }
  },

  // installSteamBridgeSharedRedists
  {
    id: 'run--installs-directx-status-argv-mark-ledger-settled',
    seed: (rig) => rig.seedBottle(APP_ID),
    run: async (c) => {
      c.scriptDownload(ok([dx()]))
      c.scriptSessionEnds(2)
      c.rig.scriptWineDefault(defaultWine())
      await c.install({})
    }
  },

  // H1: Wine Mono repair before DirectX
  {
    id: 'run--h1-registers-bundled-mono-msi-before-dxsetup',
    seed: (rig, p) => ({
      ...rig.seedBottle(APP_ID),
      ...seedFiles(p, {
        [MONO_MSI]: 'x',
        [`${BOTTLE_REL}/system.reg`]: 'WINE REGISTRY Version 2\n'
      })
    }),
    run: async (c) => {
      c.scriptDownload(ok([dx()]))
      // The engine's wineserver does not exist under the profile: the hint is unusable, the stock
      // CrossOver `wineserver -k` ends both sessions.
      c.scriptSessionEnds(2)
      c.rig.scriptWineDefault(defaultWine())
      await c.install({ bottleSettings: engineSettings(`${c.home}/engine`) })
    }
  },

  // bounded retry (WR-04)
  {
    id: 'run--wr04-counts-consecutive-failures-backs-off-and-retries-after-window',
    seed: (rig) => rig.seedBottle(APP_ID),
    run: async (c) => {
      c.scriptDownload(ok([dx()]))
      // Every pass that reaches the installer opens and closes the null window: two session ends. The
      // backed-off call reaches nothing.
      c.scriptSessionEnds(2 * (REDIST_FAILURE_BACKOFF_AFTER + 1))
      c.rig.scriptWineDefault(
        defaultWine((p) =>
          exe(p, 'DXSETUP.exe') ? { code: 1, stdout: '' } : undefined
        )
      )
      for (let i = 1; i <= REDIST_FAILURE_BACKOFF_AFTER; i++) {
        await c.install({})
      }
      // Backed off: no registry query, no installer, still not settled or done.
      c.p.advance(REDIST_FAILURE_BACKOFF_MS - 1)
      await c.install({})
      // The window is over: one more attempt, which succeeds and clears the markers.
      c.p.advance(2)
      c.rig.scriptWineDefault(defaultWine())
      await c.install({})
    }
  },

  // HasRunKey mark failure (IN-01)
  {
    id: 'run--in01-mark-failure-non-zero-exit-keeps-done-then-retries-mark',
    seed: (rig) => rig.seedBottle(APP_ID),
    run: async (c) => {
      c.scriptDownload(ok([dx()]))
      // The failing `reg add` includes the Graphics add: no null window opens, only the restore ends one.
      c.scriptSessionEnds(1)
      c.rig.scriptWineDefault(
        defaultWine((p) =>
          p[1] === 'add' ? { code: 1, stdout: '' } : undefined
        )
      )
      await c.install({})
      // Next launch: no installer, the mark is retried and now succeeds, then it settles.
      c.rig.scriptWineDefault(defaultWine())
      await c.install({})
    }
  },

  // cancellation (WR-06)
  {
    id: 'run--wr06-abort-during-download-sends-cancel-for-the-app',
    seed: (rig) => rig.seedBottle(APP_ID),
    run: async (c) => {
      const ctl = new AbortController()
      let downloadCalled = false
      let finish: (reply: unknown) => void = () => undefined
      c.scriptDownload(() => {
        downloadCalled = true
        return new Promise((resolve) => {
          finish = resolve
        })
      })
      const pending = c.start({
        signal: ctl.signal,
        abort: 'while the download is in flight'
      })
      await yieldUntil(() => downloadCalled)
      ctl.abort()
      finish(nothing('offline'))
      await pending.done
    }
  },

  // installer timeout
  {
    id: 'run--timeout-records-timedout-stops-further-entries-and-statuses',
    seed: (rig) => rig.seedBottle(APP_ID),
    run: async (c) => {
      c.scriptDownload(ok([vc2010(), dx()]))
      // Every `reg` call exits 1 (the Graphics add too), so only the restore ends a session.
      c.scriptSessionEnds(1)
      // Every `reg` call exits 1; the installer never settles.
      c.rig.scriptWineDefault((command) =>
        partsOf(command)[0] === 'reg' ? REG_ABSENT : HANGS
      )
      const pending = c.start({})
      await c.rig.untilHung()
      c.rig.expireHung()
      await pending.done
    }
  },

  // null display window (261027-nd3)
  {
    id: 'run--nd3-orders-session-ends-around-installer',
    seed: (rig) => rig.seedBottle(APP_ID),
    run: async (c) => {
      c.scriptDownload(ok([dx()]))
      c.scriptSessionEnds(2)
      c.rig.scriptWineDefault(gfxWine(null))
      await c.install({})
    }
  },

  // ledger versioning (quick 261109-uv4)
  {
    id: 'run--uv4-restores-legacy-v1-pending-displaydriver-single-top-level-stamp',
    seed: (rig, p) => seedWithLedger(rig, p, pendingRestore(1)),
    run: async (c) => {
      c.scriptDownload(ok([dx()]))
      c.scriptSessionEnds(1)
      // The Graphics value starts as "null": an interrupted null window.
      c.rig.scriptWineDefault(gfxWine('null'))
      await c.install({})
    }
  },
  {
    id: 'run--uv4-leaves-newer-ledger-untouched-and-skips-pass',
    seed: (rig, p) => seedWithLedger(rig, p, pendingRestore(99)),
    run: async (c) => {
      c.scriptDownload(ok([dx()]))
      await c.install({})
    }
  },

  // Phase 54: allowLogon threading
  {
    id: 'run--p54-passes-no-allowlogon-at-play-time-and-true-when-install-asks',
    seed: (rig) => rig.seedBottle(APP_ID),
    run: async (c) => {
      c.scriptDownload(nothing('offline'))
      await c.install({})
      await c.install({ opts: { allowLogon: true } })
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id).sort()

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(def: RedistRunCase): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const rig = createRedistRig(p, { gate: def.gate })
    try {
      const seedFilesRecorded = def.seed(rig, p)
      const installer = createSharedRedistInstaller()
      const steps: GoldenStep[] = []
      let scriptedSpawns = 0
      let downloadReplies: unknown[] = []
      // Cancelling a download is always answerable; it is recorded only when the TS sends it.
      p.scriptRust(RUST_STEAMINSTALL_CANCEL, true)
      const ctx: Ctx = {
        p,
        rig,
        home: p.home,
        scriptSessionEnds: (spawns) => {
          p.scriptRust(RUST_ENGINE_CX_RESOLVE_BIN_DIR, CX_BIN)
          p.scriptRust(RUST_ENGINE_BOTTLE_KILL_WINESERVER, true)
          p.scriptRust(RUST_ENGINE_BOTTLE_REAP_SURVIVORS, {
            found: [],
            terminated: 0,
            killed: 0,
            kept: []
          })
          const replies =
            typeof spawns === 'number'
              ? Array.from({ length: spawns }, () => ({
                  code: 0,
                  stdout: '',
                  stderr: ''
                }))
              : spawns
          for (const reply of replies) p.scriptSpawn(reply)
          scriptedSpawns += replies.length
        },
        scriptDownload: (...replies) => {
          downloadReplies = [...replies]
          p.scriptRust(RUST_STEAMINSTALL_SHARED_REDIST, (args: unknown[]) => {
            const next =
              downloadReplies.length > 1
                ? downloadReplies.shift()
                : downloadReplies[0]
            return typeof next === 'function'
              ? (next as (a: unknown[]) => unknown)(args)
              : next
          })
        },
        start: (input, result) => {
          const appId = input.appId ?? APP_ID
          const bottleSettings =
            input.bottleSettings ?? rig.bottleSettings(appId)
          const before = input.before?.()
          const promise = installer.installSteamBridgeSharedRedists(
            rig.deps,
            appId,
            bottleSettings,
            input.signal,
            input.opts
          )
          const done = promise.then(() => {
            steps.push(
              recordStep(
                p,
                'installSteamBridgeSharedRedists',
                {
                  appId,
                  bottleSettings,
                  opts: input.opts ?? null,
                  ...(input.abort === undefined ? {} : { abort: input.abort }),
                  ...(before === undefined ? {} : { before })
                },
                {
                  ledger: rig.readLedgerBytes(
                    appId,
                    bottleSettings.wineCrossoverBottle
                  ),
                  ...(result?.() ?? {})
                }
              )
            )
          })
          return { promise, done }
        },
        install: (input) => ctx.start(input).done,
        observe: (op, input, result) => {
          steps.push(recordStep(p, op, input, result))
        }
      }
      await def.run(ctx)
      rig.finish()
      const spawned = steps.reduce((n, s) => n + s.spawns.length, 0)
      if (spawned !== scriptedSpawns) {
        throw new Error(
          `${def.id}: ${scriptedSpawns} helper runs were scripted, the steps record ${spawned}`
        )
      }
      if (downloadReplies.length > 1) {
        throw new Error(
          `${def.id}: ${downloadReplies.length - 1} scripted download replies were never used`
        )
      }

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
              ...(def.gate === undefined ? {} : { gate: def.gate })
            },
            files: seedFilesRecorded
          },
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
