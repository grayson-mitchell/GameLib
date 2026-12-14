/**
 * The overlay's file effects oracle (Phase 97.2-02, D-13): the `overlay_files` golden family the Rust
 * `overlay::{inputs, wine_log}` modules are held to (record before port, 95 D-03). It drives the real
 * `checkOverlayInputs` (`overlayLaunch.ts`) and `openOverlayWineLog` (`overlayWineLog.ts`) over a fake HOME tree seeded by
 * `steamBridgeOracle/overlayRig.ts`: no process runs, nothing outside the profile is read.
 *
 * Every step is one call over a fresh slot of the fake HOME (`overlay-files/s<n>`), seeded from a plain value the step's
 * `input.seed` holds, so a Rust replay rebuilds the identical tree from the golden alone. A step records
 * `{ op, input, result, tree }`; `tree` is the manifest of the slot after the call (every file with its size, a link as
 * `{ link: true }`, never what it points at):
 *
 * - `check_overlay_inputs`: `input` is `{ seed: { loader, renderer, shim } }` (each a `SeedKind` of `overlayRig.ts`),
 *   `result` is `{ status: 'ok' }` or `{ status: 'error', step, cause }`. The check is read-only, so the tree is the seed;
 * - `prepare_overlay_wine_log`: `input` is `{ seed: { root, existing? }, appId, now }` (`relativeRoot: true` hands the
 *   TypeScript a relative trace root), `result` is `{ path, rootMode }`: `path` is the new log relative to the trace root
 *   or `null` when the TypeScript refused, `rootMode` the trace root's permission bits in octal when it is a real
 *   directory afterwards, else `null`. The TypeScript's sink is closed straight away, so the tree is final.
 *
 * The deltas (`overlay_files/deltas.json`, mirrored by `DELTAS` in the Rust replay), each with its reason:
 * - `op-open` (RESEARCH delta 4, D-11): the TypeScript created the log itself with an exclusive open; the Rust prepare
 *   answers the path and the launch op's own `O_NOFOLLOW` open creates the file, so the replay opens the answered path
 *   before it compares the recorded tree;
 * - `fixed-words` (RESEARCH delta 3, T-28-04): where the TypeScript's warning carried a thrown error's text, which holds an
 *   absolute path, the Rust logs one line of fixed words.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { existsSync, lstatSync, readFileSync } from 'fs'
import { join, relative } from 'path'
import { checkOverlayInputs } from 'backend/storeManagers/steam/bridge/overlay/overlayLaunch'
import { openOverlayWineLog } from 'backend/storeManagers/steam/bridge/overlay/overlayWineLog'
import {
  manifestOf,
  seedOverlayShim,
  seedOverlayTraceRoot,
  seedSteamDylibDir,
  slotDir,
  type SeedKind,
  type SteamDylibSeed,
  type TraceEntryKind,
  type TraceRootSeed
} from 'backend/testUtils/steamBridgeOracle/overlayRig'
import {
  GOLDEN_ROOT,
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordDelta,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'overlay_files'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const OVERLAY_FILES_FLOOR = 1

const ID = (name: string): string => `${FAMILY}--${name}`

type DeltaKind = 'op-open' | 'fixed-words'

const DELTA_REASONS: Record<DeltaKind, string> = {
  'op-open':
    "97.2-02 (D-11, RESEARCH delta 4). The recorded TypeScript `openOverlayWineLog` created the log itself with an exclusive open (`wx`, mode 0600) and kept the descriptor for its sink. The Rust `prepare_overlay_wine_log` makes and checks the 0700 trace root, applies the keep-eight retention and answers the path only: the file is created by the launch op's own `O_NOFOLLOW` open (`prod::BoundedWineLog::open`), so nothing is pre-created and closed first. The replay opens the answered path with that open and only then compares the recorded tree, which is then the TypeScript's tree. The answered path, the root mode and the retained set are the recorded ones.",
  'fixed-words':
    "97.2-02 (T-28-04, RESEARCH delta 3). The recorded TypeScript logged `overlayWineLog: unavailable: ${String(error)}`, and the text of a Node filesystem error (`EEXIST: file already exists, mkdir '<path>'`) carries the absolute path. The Rust logs one line of fixed words, `SteamGame: appId <id> overlay wine log unavailable (<word>)`, never the thrown text or a path. The answer (`null`) and the tree are the recorded ones; the replay also holds the Rust warning to that fixed shape."
}

/** The log name the TypeScript builds for `appId` stamped `id`. */
const logName = (appId: string, id: number | string): string =>
  `${appId}-${id}.overlay.wine.log`

/** What a case's steps may do. */
interface Ctx {
  inputs(seed: InputsSeed): Promise<void>
  wineLog(
    seed: TraceRootSeed,
    appId: string,
    now: number,
    options?: { relativeRoot?: boolean }
  ): void
}

interface InputsSeed extends SteamDylibSeed {
  shim: SeedKind
}

interface FilesCase {
  id: string
  /** Names the delta this case carries, when it does. */
  delta?: DeltaKind
  run: (c: Ctx) => Promise<void>
}

/** A trace entry seed. */
const entry = (
  name: string,
  kind: TraceEntryKind = 'file'
): { name: string; kind: TraceEntryKind } => ({ name, kind })

const APP = '206060'
const NOW = 1700000000000

const CASES: FilesCase[] = [
  {
    id: ID('inputs-all-present'),
    run: async (c) => {
      await c.inputs({ loader: 'file', renderer: 'file', shim: 'file' })
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

const DELTAS: Record<string, string> = Object.fromEntries(
  CASES.filter((c) => c.delta !== undefined).map((c) => [
    c.id,
    DELTA_REASONS[c.delta as DeltaKind]
  ])
)

/** The permission bits of `path` in octal when it is a real directory, else `null`. */
function realDirMode(path: string): string | null {
  try {
    const st = lstatSync(path)
    return st.isDirectory() ? (st.mode & 0o777).toString(8) : null
  } catch {
    return null
  }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: FilesCase
): Promise<GoldenStep[]> {
  const steps: GoldenStep[] = []
  let slotCount = 0
  const nextSlot = (): string => `s${slotCount++}`
  const rec = (
    op: string,
    input: unknown,
    result: unknown,
    slot: string
  ): void => {
    const step = recordStep(p, op, input, result)
    step.tree = manifestOf(slotDir(p, slot))
    steps.push(step)
  }
  await def.run({
    inputs: async (seed) => {
      const slot = nextSlot()
      const steamBinDir = seedSteamDylibDir(p, seed, slot)
      const shimPath = seedOverlayShim(p, seed.shim, slot)
      const result = await checkOverlayInputs({ shimPath, steamBinDir })
      rec('check_overlay_inputs', { seed }, result, slot)
    },
    wineLog: (seed, appId, now, options = {}) => {
      const slot = nextSlot()
      const { traceRoot } = seedOverlayTraceRoot(p, seed, slot)
      const handed = options.relativeRoot
        ? 'relative/steam-bridge/overlay/trace'
        : traceRoot
      const log = openOverlayWineLog(handed, appId, now)
      const path = log === null ? null : relative(traceRoot, log.path)
      log?.close()
      const rootMode = options.relativeRoot ? null : realDirMode(traceRoot)
      const input: Record<string, unknown> = { seed, appId, now }
      if (options.relativeRoot) input.relativeRoot = true
      rec('prepare_overlay_wine_log', input, { path, rootMode }, slot)
    }
  })
  return steps
}

const TAG: GateTag = 'none'

describe('steam bridge oracle: overlay_files', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const steps = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, { family: FAMILY, case: def.id, tag: TAG, steps }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, OVERLAY_FILES_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, OVERLAY_FILES_FLOOR, MODE)
  })

  it('records the deltas the Rust replay is held to, and nothing else', () => {
    if (MODE === 'write') {
      for (const [id, reason] of Object.entries(DELTAS)) {
        recordDelta(FAMILY, id, reason)
      }
    }
    const file = join(GOLDEN_ROOT, FAMILY, 'deltas.json')
    if (Object.keys(DELTAS).length === 0) {
      expect(existsSync(file)).toBe(false)
      return
    }
    const sorted = Object.fromEntries(
      Object.entries(DELTAS).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    )
    expect(JSON.parse(readFileSync(file, 'utf8'))).toEqual(sorted)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, OVERLAY_FILES_FLOOR)
  })
})

// Referenced by the retention cases added with the wine-log arms.
void logName
void entry
void APP
void NOW
