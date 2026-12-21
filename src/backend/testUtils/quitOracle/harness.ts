/**
 * The recorder of the Phase 98.4 `quit` goldens (98.4-01).
 *
 * The test beside it drives the real TypeScript `createQuitHandler` (`backend/quitHandler.ts`) over recording fakes for
 * every dependency and records every call it made, in order, under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/quit/<case>.json`; the Rust quit port (98.4-03) is held to those
 * recordings. No golden is typed by hand: `GAMELIB_WRITE_QUIT_GOLDEN=1` writes them from the TypeScript, and every other
 * run compares. Temporary: it goes with the TypeScript it records (98.4-06).
 *
 * This file imports no product module the deletion schedules count: the test beside it does.
 *
 * Two-profile rule: nothing here reads a profile, touches the filesystem outside the fixtures or spawns. Every dependency
 * is a fake the case scripts. There is no real-profile arm: a recording must not depend on what the operator has running.
 *
 * Texts are recorded as keys: the `t` fake records each call as `{key, default, params}` and returns a token naming them,
 * so a golden holds which sentences were asked for with which values (the `gamelib_app::mac32` shape: the port returns
 * texts, the shell renders them), never catalogue wording. A title with `&` or `<` is recorded raw.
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

export const FAMILY = 'quit'

/** `GAMELIB_WRITE_QUIT_GOLDEN=1` writes the goldens, anything else compares. */
export function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode: process.env.GAMELIB_WRITE_QUIT_GOLDEN === '1' ? 'write' : 'compare'
  }
}

/**
 * A scripted answer of one call: it resolves to `reply`, rejects with `reject` as its message, or throws `throws` before
 * it returns a promise at all.
 */
export type Answer =
  | { reply: unknown }
  | { reject: string }
  | { throws: string }

/** What the quit dialog answers: the pressed index, or a dismissal (the caller receives its `cancelId`). */
export type DialogAnswer = 'no' | 'yes' | 'dismiss' | 'rejects'

export interface CaseSpec {
  name: string
  /** The legacy lock file marker. Default false. */
  locked?: boolean
  /** `isBridgeHosting`. Default `{ reply: false }`. */
  hosting?: Answer
  /** `isRunning`, the download queue. Default `{ reply: false }`. */
  queue?: Answer
  /** `isGameRunning`, the registry. Default `{ reply: false }`. */
  game?: Answer
  /** `runningGames`, the raw `launch_games_list` reply. Default `{ reply: [] }`. */
  games?: Answer
  /** `gameTitle` per `<runner>:<key>`. A missing entry answers `undefined`. */
  titles?: Record<string, Answer>
  /** The dialog's answer. Default `no`. */
  answer?: DialogAnswer
  /** `markQuitting`. Default resolves. */
  markQuitting?: Answer
  /** `killTrackedRust`. Default resolves to 1. */
  killTrackedRust?: Answer
  /** `releaseSteam`. Default resolves. */
  releaseSteam?: Answer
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

/** One log message as text, the way the links recorder renders one. */
export function renderLog(message: unknown): string {
  if (Array.isArray(message)) {
    return (message as unknown[]).map(renderLog).join(' ')
  }
  if (typeof message === 'string') return message
  if (message instanceof Error) return `Error: ${message.message}`
  return JSON.stringify(message)
}

/**
 * Defaults the goldens were recorded with, for a key whose TypeScript default changed afterwards. D-01 (98.4-05) rewrote the
 * download sentence in `quitHandler.ts`; the recording is of the original wording, and the Rust replay applies the named
 * `d01-download-text` delta to it. Deleted with this recorder (98.4-08).
 */
const RECORDED_DEFAULTS: Readonly<Record<string, string>> = {
  'gamelib:box.quit.download':
    'A download is in progress. Quitting GameLib stops it.'
}

/** The default the goldens carry for `key`: the TypeScript's own, unless it changed after the recording. */
export const recordedDefault = (key: string, fallback: string): string =>
  RECORDED_DEFAULTS[key] ?? fallback

/** The token the `t` fake returns: it names the key, the default and the params. */
export function textToken(
  key: string,
  fallback: string,
  values?: Readonly<Record<string, string>>
): string {
  return `[[t ${key} | ${fallback} | ${JSON.stringify(values ?? null)}]]`
}

/**
 * Records `effect`, then answers as `answer` says, writing the reply or the rejection into the same entry. An unscripted
 * call answers with `fallback` and says so in the entry.
 */
export function answerCall(
  effects: Record<string, unknown>[],
  effect: Record<string, unknown>,
  answer: Answer | undefined,
  fallback: unknown
): Promise<unknown> {
  effects.push(effect)
  if (answer === undefined) {
    effect.reply = plain(fallback)
    return Promise.resolve(fallback)
  }
  if ('throws' in answer) {
    effect.throws = answer.throws
    throw new Error(answer.throws)
  }
  if ('reject' in answer) {
    effect.reject = answer.reject
    return Promise.reject(new Error(answer.reject))
  }
  effect.reply = plain(answer.reply)
  return Promise.resolve(answer.reply)
}
