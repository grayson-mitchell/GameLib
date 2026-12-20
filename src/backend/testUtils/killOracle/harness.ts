/**
 * The recorder of the Phase 98.3 `kill` goldens (98.3-09).
 *
 * The test beside it drives the real TypeScript `dispatch.kill` over the real routers' `stop` members and records every
 * call it made, in order, under `src-tauri/crates/gamelib-app/tests/fixtures/golden/kill/<case>.json`;
 * `gamelib_app::kill` and `gamelib_launch::wine_shutdown` are held to those recordings. No golden is typed by hand:
 * `GAMELIB_WRITE_KILL_GOLDEN=1` writes them from the TypeScript, and every other run compares. `deltas.json` is written
 * by a person. Temporary: it goes with the TypeScript it records (98.3-10).
 *
 * This file imports no product module the deletion schedules count: the test beside it does.
 *
 * Two-profile rule: nothing here reads a profile, touches the filesystem outside the fixtures or spawns. The Rust side is
 * scripted per case (an unscripted call rejects by name). There is no real-profile arm: a recording must not depend on
 * what the operator has installed.
 */
import { join } from 'path'
import type { GoldenMode } from 'backend/testUtils/goldenIo'

/** The repo root. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/** The fixtures root of the crate that replays the family; `goldenIo` adds `golden/<family>`. */
const FIXTURES_ROOT = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-app',
  'tests',
  'fixtures'
)

export const FAMILY = 'kill'

/** `GAMELIB_WRITE_KILL_GOLDEN=1` writes the goldens, anything else compares. */
export function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode: process.env.GAMELIB_WRITE_KILL_GOLDEN === '1' ? 'write' : 'compare'
  }
}

/** A scripted answer of one call: it resolves to `reply`, or rejects with `reject` as its message. */
export type Answer = { reply: unknown } | { reject: string }

export interface CaseSpec {
  name: string
  runner: 'gog' | 'legendary' | 'nile' | 'sideload' | 'steam'
  /** The host the routers believe they run on. Default `darwin`. */
  host?: 'darwin' | 'linux' | 'win32'
  /** The install platform the library mirror holds (GOG and Legendary). */
  installPlatform?: string
  /** A local abort controller is registered under the app name. */
  abortFound?: boolean
  /** `launch_tracked_kill`. */
  trackedKill?: Answer
  /** The settings `engine_launch_settings_get` answers (GOG and Legendary, not native). */
  launchSettings?: Answer
  /** `engine_bottle_kill_wineserver`. */
  bottleKill?: Answer
  /** The `wineserver -k` spawn. */
  wineserver?: Answer
  /** The `wineboot -k` run. */
  wineboot?: Answer
  nileStop?: Answer
  nileStopGame?: Answer
  sideloadStop?: Answer
  /** `steampoll_status`, the probe `kill` ran before the abort. */
  pollStatus?: Answer
  /** `steamlaunch_stop`, before the bridge. */
  beforeBridge?: Answer
  /** `steambridge_session_stop`. */
  sessionStop?: Answer
  /** `steamlaunch_stop`, after the bridge. */
  afterBridge?: Answer
}

export interface Golden {
  case: string
  input: Record<string, unknown>
  effects: Record<string, unknown>[]
  settle: 'resolved' | { rejected: string }
}

/** A JSON copy, so a recording never holds a live object. */
export const plain = <T>(value: T): T =>
  value === undefined ? (null as T) : (JSON.parse(JSON.stringify(value)) as T)

export const messageOf = (error: unknown): string =>
  error instanceof Error ? error.message : String(error)

/** Records `effect`, then answers as `answer` says, writing the reply or the rejection into the same entry. */
export function answerCall(
  effects: Record<string, unknown>[],
  effect: Record<string, unknown>,
  answer: Answer | undefined
): Promise<unknown> {
  effects.push(effect)
  if (!answer) {
    effect.reject = 'unscripted call'
    return Promise.reject(new Error('unscripted call'))
  }
  if ('reject' in answer) {
    effect.reject = answer.reject
    return Promise.reject(new Error(answer.reject))
  }
  effect.reply = plain(answer.reply)
  return Promise.resolve(answer.reply)
}
