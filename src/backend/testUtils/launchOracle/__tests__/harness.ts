/**
 * The recorder for the Phase 98.2 `launch` goldens (98.2-05).
 *
 * It drives the real `registerSteamFlows` `launch` handler over a real `createLauncher` (so the real
 * `toLaunchRunRequest` and `settleLaunchStatus` run), a real `SteamRouterGame` and a scripted `requestRustInvoke`,
 * and records `{ args, settings, crate, calls, answer }` per case under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/launch/<case>.json`: the renderer's args, the hide settings, the
 * raw reply (or rejection) the case fed in, every Rust request and window hide in order, and the answer the renderer
 * got. The hide decision has its own matrix cases (`{ settings, isMac, hides }`), so both platforms are recorded from
 * one host. The Rust port (`gamelib_app::launch`) is held to those bytes by `tests/golden_launch.rs`. No expected
 * value is typed by hand: `GAMELIB_WRITE_LAUNCH_GOLDEN=1` writes the goldens from the TypeScript, and the default
 * mode compares against them.
 *
 * It lives under `__tests__` so the Rust-shim importer censuses, which skip that folder, do not count a test-only
 * recorder as a caller. It goes with `handleLaunch` in 98.2-06.
 */
import { join } from 'path'
import {
  hidesOnLaunch,
  registerSteamFlows,
  type SteamFlowDeps
} from 'backend/sidecar/steamFlowRegistration'
import { createLauncher } from 'backend/launchrust/launcher'
import { SteamRouterGame } from 'backend/storeManagers/steam/router/steamRouter'
import type { ManagerDeps } from 'backend/services/types'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenOptions
} from 'backend/testUtils/goldenIo'

const FAMILY = 'launch'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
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
  mode: process.env.GAMELIB_WRITE_LAUNCH_GOLDEN === '1' ? 'write' : 'compare'
})

/** What the scripted Rust request answers: a reply, or a rejection with its message. */
export type CrateScript = { reply: unknown } | { error: string }

export interface HideSettings {
  minimizeOnLaunch: boolean
  noTrayIcon: boolean
}

export interface LaunchCase {
  /** The golden's file name: a plain name. */
  id: string
  /** The renderer's positional args; `[]` is an absent params object. */
  args: unknown[]
  crate: CrateScript
  settings: HideSettings
}

/** One thing the handler asked for, in order: a Rust request by its channel, or the window hide. */
export type LaunchCall =
  | { channel: string; args: unknown[] }
  | { channel: 'hide' }

export interface LaunchGolden {
  args: unknown[]
  settings: HideSettings
  crate: CrateScript
  calls: LaunchCall[]
  answer: unknown
}

type Handler = (event: unknown, ...args: unknown[]) => Promise<unknown>

/** What reaches Rust: the request as the frame carries it, so an `undefined` member is absent. */
const asSent = (value: unknown): unknown =>
  JSON.parse(JSON.stringify(value)) as unknown

/** Runs one case through the registered `launch` handler. */
export async function runLaunchCase(entry: LaunchCase): Promise<LaunchGolden> {
  const handlers = new Map<string, Handler>()
  const calls: LaunchCall[] = []
  const requestRustInvoke = (
    channel: string,
    args: unknown[]
  ): Promise<unknown> => {
    calls.push({ channel, args: asSent(args) as unknown[] })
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
    launcher: createLauncher({ requestRustInvoke }),
    config: { getSettings: () => entry.settings },
    appState: {
      hideMainWindow: () => {
        calls.push({ channel: 'hide' })
      }
    },
    // The library's runner names are the whole guard, so this plain object is the real shape of it.
    managers: {
      library: {
        legendary: {},
        gog: {},
        sideload: {},
        nile: {},
        steam: {
          getGame: (appId: string) => new SteamRouterGame(appId, managerDeps)
        }
      }
    }
  } as unknown as SteamFlowDeps
  registerSteamFlows(deps)
  const handler = handlers.get('launch')
  if (!handler) throw new Error('launch is not registered')
  const answer = await handler({}, ...entry.args)
  return {
    args: entry.args,
    settings: entry.settings,
    crate: entry.crate,
    calls,
    answer
  }
}

export interface HidesCase {
  id: string
  settings: HideSettings
  isMac: boolean
}

export function runHidesCase({ settings, isMac }: HidesCase) {
  return { settings, isMac, hides: hidesOnLaunch(settings, isMac) }
}

export function writeOrCompareLaunchGolden(
  caseId: string,
  golden: unknown
): void {
  writeOrCompareGolden(FAMILY, caseId, golden, options())
}

export function syncLaunchManifest(
  caseIds: readonly string[],
  floor: number
): void {
  syncManifest(FAMILY, caseIds, floor, options())
}

export function assertLaunchManifest(
  caseIds: readonly string[],
  floor: number
): void {
  assertManifest(FAMILY, caseIds, floor, options())
}
