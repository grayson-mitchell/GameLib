/**
 * The bottle rig the launch-flow and session-monitor oracle recorders share (Phase 96-11, trimmed in 96.1-08): fixture
 * bottle trees under the fake HOME, a scripted engine host over `fakeBottleRust.ts` and a scripted `spawnAsync`.
 *
 * The bottle lifecycle recorder that drove the rest of this rig retired in 96.1-08 with the TS it recorded (the stop family
 * is a Rust op now; the `bottle_lifecycle` goldens stay committed and `golden_bottle_lifecycle.rs` replays them), so what
 * stays is what `launchRig.ts`, `sessionRig.ts` and `steamBridgeLaunchFlow.oracle.test.ts` import.
 *
 * Nothing here touches CrossOver or a process. Every bottle is a directory inside the profile's fake HOME, every engine
 * op (`engine_bottle_*`, the CrossOver bin-dir lookup) is answered by a scripted function the harness records, and the
 * one program the lifecycle spawns itself (`wineserver -k`) is answered by a scripted reply that touches no fixture
 * directory (T-96-24).
 */
import { basename, join } from 'path'
import {
  RUST_ENGINE_BOTTLE_KILL_WINESERVER,
  RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
  RUST_ENGINE_BOTTLE_RECONCILE_MARKER,
  RUST_ENGINE_CX_RESOLVE_BIN_DIR
} from 'common/types/sidecarTransport'
import type { SpawnAsync } from 'backend/spawnAsync'
import { createFakeBottleRust } from 'backend/testUtils/fakeBottleRust'
import type { SteamBridgeOracleProfile } from './harness'

/** A CrossOver `bin` directory that does not exist on disk: the engine host answers for it. */
const CROSSOVER_BIN_DIR =
  '/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'

/** The per-game bottle name of an app. */
export const bridgeBottleNameOf = (appId: string): string =>
  `GameLibSteamBridge-${appId}`

/** `<HOME>/Library/Application Support/CrossOver/Bottles`: where the per-game bottles live. */
export const bottlesRootOf = (home: string): string =>
  join(home, 'Library', 'Application Support', 'CrossOver', 'Bottles')

/** The engine channels the lifecycle can reach, each scripted so none rejects as unscripted. */
const ENGINE_CHANNELS = [
  RUST_ENGINE_BOTTLE_KILL_WINESERVER,
  RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
  RUST_ENGINE_BOTTLE_RECONCILE_MARKER,
  RUST_ENGINE_CX_RESOLVE_BIN_DIR
] as const

interface EngineHostScript {
  /** Answers per channel, by name; each wins over the default. */
  others?: Record<string, (arg: unknown) => unknown>
  /** Where CrossOver is: a path, or `null` for "not installed". Default {@link CROSSOVER_BIN_DIR}. */
  crossoverBinDir?: string | null
}

/**
 * Scripts every engine channel on the profile's Rust seam over `fakeBottleRust.ts`: the harness records each request,
 * the fake answers it. The fallback creation and the created-bottle discard retired from this seam in 96.1-09 (the bridge
 * provision is `steambridge_bottle_provision`, not an engine channel), so no channel here changes the fixture tree.
 */
export function scriptEngineHost(
  profile: SteamBridgeOracleProfile,
  script: EngineHostScript = {}
): void {
  const binDir =
    script.crossoverBinDir === undefined
      ? CROSSOVER_BIN_DIR
      : script.crossoverBinDir
  const fake = createFakeBottleRust({
    others: script.others,
    crossoverBinDir: () => binDir ?? undefined
  })
  for (const channel of ENGINE_CHANNELS) {
    profile.scriptRust(channel, (args: unknown) =>
      (fake.requestRustInvoke as (c: string, a: unknown) => unknown)(
        channel,
        args
      )
    )
  }
}

interface BottleSpawnScript {
  /** `wineserver -k`: completes (default), is killed by its cap, or cannot start. */
  kill?: 'ok' | 'times-out' | 'throws'
}

/**
 * The `spawnAsync` the lifecycle is handed. Every run goes through the profile's recorded helper-run seam
 * (`argv` and the timeout), with the `WINEPREFIX` bottle of the run kept apart (the full environment is never
 * recorded, it carries the developer's own). Only `wineserver -k` is answered (the provision is a Rust op since 96.1-09,
 * so no `cxbottle --create` is scripted here); any other program is refused by name.
 */
export function createBottleSpawn(
  profile: SteamBridgeOracleProfile,
  script: BottleSpawnScript = {}
): { spawnAsync: SpawnAsync; prefixes: string[] } {
  const prefixes: string[] = []
  const handler = (argv: string[]): unknown => {
    const program = basename(argv[0] ?? '')
    if (program === 'wineserver' && argv[argv.length - 1] === '-k') {
      const mode = script.kill ?? 'ok'
      if (mode === 'throws') throw new Error('spawn wineserver ENOENT')
      if (mode === 'times-out') {
        return { code: null, stdout: '', stderr: '', timedOut: true }
      }
      return { code: 0, stdout: '', stderr: '' }
    }
    throw new Error(`bottleRig: unscripted program ${argv.join(' ')}`)
  }
  const spawnAsync: SpawnAsync = async (command, args, options) => {
    const prefix = options?.env?.WINEPREFIX
    if (prefix) prefixes.push(basename(prefix))
    profile.scriptSpawn(handler)
    return (await profile.runHelper(
      [command, ...args],
      options?.timeout
    )) as Awaited<ReturnType<SpawnAsync>>
  }
  return { spawnAsync, prefixes }
}

/**
 * The `{ level, message }` list of `logInfo`, `logWarning` and `logError` calls since the last take, in call order
 * across the three. All three must be the `jest.fn()`s of the test's `backend/logger` mock.
 */
export function captureBottleLogs(mocks: {
  info: unknown
  warn: unknown
  error: unknown
}): { take(): Array<{ level: string; message: string }> } {
  const levels = [
    ['info', mocks.info as jest.Mock<unknown, [unknown]>],
    ['warn', mocks.warn as jest.Mock<unknown, [unknown]>],
    ['error', mocks.error as jest.Mock<unknown, [unknown]>]
  ] as const
  const seen = new Map<string, number>(
    levels.map(([level, mock]) => [level, mock.mock.calls.length])
  )
  return {
    take() {
      const entries: Array<{ level: string; message: string; order: number }> =
        []
      for (const [level, mock] of levels) {
        const from = seen.get(level) ?? 0
        mock.mock.calls.slice(from).forEach((call, i) => {
          entries.push({
            level,
            message: String(call[0]),
            order: mock.mock.invocationCallOrder[from + i] ?? 0
          })
        })
        seen.set(level, mock.mock.calls.length)
      }
      return entries
        .sort((a, b) => a.order - b.order)
        .map(({ level, message }) => ({ level, message }))
    }
  }
}
