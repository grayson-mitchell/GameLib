/**
 * The recorder of the Phase 98.3 `mac32_offer` goldens (98.3-11): the 32-bit macOS recovery offer of GOG, Legendary and
 * Steam.
 *
 * The test beside it drives the real TypeScript `offerWindowsReinstall` and the real `steamMacArchVerdict` listener over
 * injected fakes and records every call they made, in order, under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/mac32_offer/<case>.json`; `gamelib_app::mac32::offer` is held to
 * those recordings. No golden is typed by hand: `GAMELIB_WRITE_MAC32_OFFER_GOLDEN=1` writes them from the TypeScript,
 * and every other run compares. Temporary: it goes with the TypeScript it records (98.3-12).
 *
 * This file imports no product module the deletion schedules count: the test beside it does.
 *
 * Two-profile rule: nothing here reads a profile, touches the filesystem outside the fixtures or spawns. Every
 * collaborator is scripted per case (an unscripted call rejects by name). There is no real-profile arm: a recording must
 * not depend on what the operator has installed.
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

export const FAMILY = 'mac32_offer'

/** `GAMELIB_WRITE_MAC32_OFFER_GOLDEN=1` writes the goldens, anything else compares. */
export function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode:
      process.env.GAMELIB_WRITE_MAC32_OFFER_GOLDEN === '1' ? 'write' : 'compare'
  }
}

/** A scripted answer of one call: it gives `reply`, or throws with `reject` as its message. */
export type Answer = { reply: unknown } | { reject: string }

export interface CaseSpec {
  name: string
  runner: 'gog' | 'legendary' | 'steam'
  appName: string
  /** GOG and Legendary: the title the listener read. Steam: the library entry's title (absent: no entry). */
  title?: string
  /** `getInstallInfo(appName, 'Windows')` (GOG and Legendary). */
  installInfo?: Answer
  /** `showMessageBox`: the pressed button, or a failure. */
  dialog?: Answer
  /** `getGameInfo(appName)` before the uninstall. */
  before?: Answer
  /** The uninstall rustInvoke. */
  uninstall?: Answer
  /** `getGameInfo(appName, true)` after the uninstall. */
  after?: Answer
  /** The queue's `enqueue`. */
  enqueue?: Answer
  /** `steamlib_install_clear` (Steam). */
  clear?: Answer
  /** The Steam router's `install` (Steam). */
  install?: Answer
}

export interface Golden {
  case: string
  input: Record<string, unknown>
  effects: Record<string, unknown>[]
}

/** A JSON copy, so a recording never holds a live object. */
export const plain = <T>(value: T): T =>
  value === undefined ? (null as T) : (JSON.parse(JSON.stringify(value)) as T)

/**
 * Records `effect` with how it is answered, then gives that answer: the reply, or a thrown `Error`. `rejectAs` renders
 * the thrown error as the words the TypeScript puts in its log, which is what the Rust port answers with.
 */
export function answerCall(
  effects: Record<string, unknown>[],
  effect: Record<string, unknown>,
  answer: Answer | undefined,
  rejectAs: (error: Error) => string
): unknown {
  effects.push(effect)
  const given: Answer = answer ?? { reject: 'unscripted call' }
  if ('reject' in given) {
    const error = new Error(given.reject)
    effect.reject = rejectAs(error)
    throw error
  }
  effect.reply = plain(given.reply)
  return given.reply
}
