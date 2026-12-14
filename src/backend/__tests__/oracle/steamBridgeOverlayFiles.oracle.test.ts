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
const OVERLAY_FILES_FLOOR = 22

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

/** `count` older logs of `appId`, ids `start`, `start + 1`, ... (all older than `NOW`). */
const older = (
  appId: string,
  count: number,
  start = 1699999999000
): { name: string; kind: TraceEntryKind }[] =>
  Array.from({ length: count }, (_, i) => entry(logName(appId, start + i)))

const ALL_FILES: InputsSeed = { loader: 'file', renderer: 'file', shim: 'file' }

const CASES: FilesCase[] = [
  // ----- checkOverlayInputs: the stat / lstat split (Pitfall 5) -------------------------------------
  {
    id: ID('inputs-all-present'),
    run: async (c) => {
      await c.inputs(ALL_FILES)
    }
  },
  {
    id: ID('inputs-steam-dylibs-reached-through-links-pass'),
    run: async (c) => {
      await c.inputs({
        loader: 'symlink-to-file',
        renderer: 'symlink-to-file',
        shim: 'file'
      })
      await c.inputs({ ...ALL_FILES, loader: 'symlink-to-file' })
      await c.inputs({ ...ALL_FILES, renderer: 'symlink-to-file' })
    }
  },
  {
    id: ID('inputs-a-missing-steam-dylib-is-named'),
    run: async (c) => {
      await c.inputs({ ...ALL_FILES, loader: 'missing' })
      await c.inputs({ ...ALL_FILES, renderer: 'missing' })
      await c.inputs({ ...ALL_FILES, loader: 'symlink-dangling' })
      await c.inputs({ ...ALL_FILES, renderer: 'symlink-dangling' })
    }
  },
  {
    id: ID('inputs-a-steam-dylib-that-is-a-directory-is-not-a-file'),
    run: async (c) => {
      await c.inputs({ ...ALL_FILES, loader: 'dir' })
      await c.inputs({ ...ALL_FILES, renderer: 'dir' })
    }
  },
  {
    id: ID('inputs-the-steam-dylibs-are-checked-before-the-shim'),
    run: async (c) => {
      await c.inputs({
        loader: 'missing',
        renderer: 'missing',
        shim: 'missing'
      })
      await c.inputs({ loader: 'file', renderer: 'dir', shim: 'missing' })
      await c.inputs({ loader: 'file', renderer: 'missing', shim: 'dir' })
      await c.inputs({ loader: 'dir', renderer: 'dir', shim: 'dir' })
    }
  },
  {
    id: ID('inputs-a-missing-shim-is-named'),
    run: async (c) => {
      await c.inputs({ ...ALL_FILES, shim: 'missing' })
    }
  },
  {
    id: ID('inputs-a-shim-that-is-a-directory-is-not-a-file'),
    run: async (c) => {
      await c.inputs({ ...ALL_FILES, shim: 'dir' })
    }
  },
  {
    id: ID('inputs-a-linked-shim-is-refused'),
    run: async (c) => {
      await c.inputs({ ...ALL_FILES, shim: 'symlink-to-file' })
      await c.inputs({ ...ALL_FILES, shim: 'symlink-dangling' })
      await c.inputs({
        loader: 'symlink-to-file',
        renderer: 'symlink-to-file',
        shim: 'symlink-to-file'
      })
    }
  },

  // ----- openOverlayWineLog: the trace root, the retention and the new path -------------------------
  {
    id: ID('wine-log-makes-the-root-0700-and-answers-the-new-path'),
    delta: 'op-open',
    run: async (c) => {
      c.wineLog({ root: 'missing' }, APP, NOW)
      c.wineLog({ root: 'missing' }, '1', NOW)
      c.wineLog({ root: 'missing' }, '1234567890', NOW)
    }
  },
  {
    id: ID('wine-log-sets-an-existing-root-to-0700'),
    delta: 'op-open',
    run: async (c) => {
      c.wineLog({ root: 'dir-0755' }, APP, NOW)
      c.wineLog({ root: 'dir' }, APP, NOW)
    }
  },
  {
    id: ID('wine-log-stamps-the-name-with-the-clock-as-an-integer'),
    delta: 'op-open',
    run: async (c) => {
      c.wineLog({ root: 'missing' }, APP, 0)
      c.wineLog({ root: 'missing' }, APP, 1)
      c.wineLog({ root: 'missing' }, APP, 9007199254740991)
    }
  },
  {
    id: ID('wine-log-keeps-seven-older-logs-and-the-new-one'),
    delta: 'op-open',
    run: async (c) => {
      c.wineLog({ root: 'dir', existing: older(APP, 9) }, APP, NOW)
      c.wineLog({ root: 'dir', existing: older(APP, 8) }, APP, NOW)
      c.wineLog({ root: 'dir', existing: older(APP, 7) }, APP, NOW)
    }
  },
  {
    id: ID('wine-log-keeps-every-log-while-fewer-than-eight'),
    delta: 'op-open',
    run: async (c) => {
      c.wineLog({ root: 'dir', existing: older(APP, 1) }, APP, NOW)
      c.wineLog({ root: 'dir', existing: older(APP, 6) }, APP, NOW)
    }
  },
  {
    id: ID('wine-log-orders-the-retention-by-number-not-by-text'),
    delta: 'op-open',
    run: async (c) => {
      const ids = [1, 2, 3, 10, 20, 30, 100, 200, 300, 1000]
      c.wineLog(
        {
          root: 'dir',
          existing: ids.map((id) => entry(logName(APP, id)))
        },
        APP,
        NOW
      )
    }
  },
  {
    id: ID('wine-log-retention-spares-the-logs-of-other-apps'),
    delta: 'op-open',
    run: async (c) => {
      c.wineLog(
        {
          root: 'dir',
          existing: [
            ...older('62', 9),
            ...older('620', 9),
            ...older('6', 9),
            ...older('2', 9)
          ]
        },
        '62',
        NOW
      )
    }
  },
  {
    id: ID('wine-log-retention-spares-other-names-and-other-kinds'),
    delta: 'op-open',
    run: async (c) => {
      c.wineLog(
        {
          root: 'dir',
          existing: [
            ...older(APP, 9),
            entry(`${logName(APP, 5)}.bak`),
            entry(`${APP}-5.wine.log`),
            entry(`${APP}-5.stage.wine.log`),
            entry(`${APP}-x.overlay.wine.log`),
            entry(`${APP}-.overlay.wine.log`),
            entry(`${APP}-12345678901234567.overlay.wine.log`),
            entry(`input-probe-${APP}-5.log`),
            entry(`${APP}.overlay.wine.log`),
            entry(`${APP}-77.overlay.wine.log`, 'dir-with-file'),
            entry(`${APP}-78.overlay.wine.log`, 'symlink-to-file'),
            entry(`${APP}-79.overlay.wine.log`, 'symlink-dangling')
          ]
        },
        APP,
        NOW
      )
    }
  },
  {
    id: ID('wine-log-a-linked-root-is-refused'),
    run: async (c) => {
      c.wineLog({ root: 'symlink-to-dir' }, APP, NOW)
      c.wineLog({ root: 'symlink-to-dir', existing: older(APP, 9) }, APP, NOW)
    }
  },
  {
    id: ID('wine-log-a-dangling-linked-root-is-refused'),
    delta: 'fixed-words',
    run: async (c) => {
      c.wineLog({ root: 'symlink-dangling' }, APP, NOW)
    }
  },
  {
    id: ID('wine-log-a-root-that-is-a-file-is-refused'),
    delta: 'fixed-words',
    run: async (c) => {
      c.wineLog({ root: 'file' }, APP, NOW)
    }
  },
  {
    id: ID('wine-log-an-entry-already-at-the-new-path-is-refused'),
    delta: 'fixed-words',
    run: async (c) => {
      const name = logName(APP, NOW)
      for (const kind of [
        'file',
        'dir-with-file',
        'symlink-to-file',
        'symlink-dangling'
      ] as const) {
        c.wineLog({ root: 'dir', existing: [entry(name, kind)] }, APP, NOW)
      }
      c.wineLog(
        { root: 'dir', existing: [...older(APP, 9), entry(name)] },
        APP,
        NOW
      )
    }
  },
  {
    id: ID('wine-log-a-bad-app-id-touches-nothing'),
    run: async (c) => {
      for (const appId of ['', 'abc', '12a', '../1', '12345678901', '1-2']) {
        c.wineLog({ root: 'dir-0755', existing: older('1', 9) }, appId, NOW)
      }
      c.wineLog({ root: 'missing' }, '../../x', NOW)
    }
  },
  {
    id: ID('wine-log-a-relative-root-is-refused'),
    run: async (c) => {
      c.wineLog({ root: 'missing' }, APP, NOW, { relativeRoot: true })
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
