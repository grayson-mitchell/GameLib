/**
 * The recorder for the Phase 98.2 Steam game-page action goldens (98.2-04).
 *
 * It drives the real `registerSteamFlows` handlers of `steamDirectLaunchVerdict`, `steamLaunchWithoutSteamOnce` and
 * `steamPlayHere` over a real `SteamRouterGame` and a scripted `requestRustInvoke`, and records
 * `{ channel, args, crate, calls, answer }` per case under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/steam_actions/<case>.json`: the raw crate reply (or rejection) the
 * case fed in, the appIds that reached Rust and the answer the renderer got. The Rust port
 * (`gamelib_app::steam_actions`) is held to those bytes by `tests/golden_steam_actions.rs`. No expected value is typed
 * by hand: `GAMELIB_WRITE_STEAM_ACTIONS_GOLDEN=1` writes the goldens from the TypeScript, and the default mode
 * compares against them.
 */
import { join } from 'path'
import {
  registerSteamFlows,
  type SteamFlowDeps
} from 'backend/sidecar/steamFlowRegistration'
import { SteamRouterGame } from 'backend/storeManagers/steam/router/steamRouter'
import type { ManagerDeps } from 'backend/services/types'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenOptions
} from 'backend/testUtils/goldenIo'

const FAMILY = 'steam_actions'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-app',
  'tests',
  'fixtures'
)

const options = (): GoldenOptions => ({
  root: FIXTURES_ROOT,
  mode:
    process.env.GAMELIB_WRITE_STEAM_ACTIONS_GOLDEN === '1' ? 'write' : 'compare'
})

export type SteamActionChannel =
  | 'steamDirectLaunchVerdict'
  | 'steamLaunchWithoutSteamOnce'
  | 'steamPlayHere'

/** What the scripted crate answers: a reply, or a rejection with its message. */
export type CrateScript = { reply: unknown } | { error: string }

export interface SteamActionsCase {
  /** The golden's file name: a plain name. */
  id: string
  channel: SteamActionChannel
  /** The renderer's positional args; `[]` is an absent appId. */
  args: unknown[]
  crate: CrateScript
  /** `getGame` throws before any crate call (to the port, a failed call). */
  getGameThrows?: boolean
}

export interface SteamActionsGolden {
  channel: SteamActionChannel
  args: unknown[]
  crate: CrateScript
  /** Present when `getGame` threw, so no call was made: the port reads it as a failed call. */
  getGameThrows?: true
  /** The appIds that reached the crate, in order. */
  calls: string[]
  answer: unknown
}

type Handler = (event: unknown, ...args: unknown[]) => Promise<unknown>

/** Runs one case through the registered handler. */
export async function runSteamActionsCase(
  entry: SteamActionsCase
): Promise<SteamActionsGolden> {
  const handlers = new Map<string, Handler>()
  const calls: string[] = []
  const requestRustInvoke = (
    _channel: string,
    args: unknown[]
  ): Promise<unknown> => {
    calls.push((args[0] as { appId: string }).appId)
    return 'error' in entry.crate
      ? Promise.reject(new Error(entry.crate.error))
      : Promise.resolve(entry.crate.reply)
  }
  const managerDeps = { requestRustInvoke } as unknown as ManagerDeps
  const deps = {
    ipc: {
      handle: (channel: string, handler: Handler) => {
        handlers.set(channel, handler)
      },
      on: () => undefined
    },
    launcher: { requestRustInvoke },
    managers: {
      library: {
        steam: {
          getGame: (appId: string) => {
            if (entry.getGameThrows) throw new Error('getGame failed')
            return new SteamRouterGame(appId, managerDeps)
          }
        }
      }
    }
  } as unknown as SteamFlowDeps
  registerSteamFlows(deps)
  const handler = handlers.get(entry.channel)
  if (!handler) throw new Error(`${entry.channel} is not registered`)
  const answer = await handler({}, ...entry.args)
  return {
    channel: entry.channel,
    args: entry.args,
    crate: entry.crate,
    ...(entry.getGameThrows ? { getGameThrows: true as const } : {}),
    calls,
    answer
  }
}

export function writeOrCompareSteamActionsGolden(
  caseId: string,
  golden: SteamActionsGolden
): void {
  writeOrCompareGolden(FAMILY, caseId, golden, options())
}

export function syncSteamActionsManifest(
  caseIds: readonly string[],
  floor: number
): void {
  syncManifest(FAMILY, caseIds, floor, options())
}

export function assertSteamActionsManifest(
  caseIds: readonly string[],
  floor: number
): void {
  assertManifest(FAMILY, caseIds, floor, options())
}
