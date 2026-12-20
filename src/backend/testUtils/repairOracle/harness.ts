/**
 * The recorder of the Phase 98.3 `repair` goldens (98.3-08).
 *
 * The test beside it drives the real TypeScript `dispatch.repair` over the real routers' `repair` members and records
 * every call it made, in order, under `src-tauri/crates/gamelib-app/tests/fixtures/golden/repair/<case>.json`;
 * `gamelib_app::repair` is held to those recordings. No golden is typed by hand: `GAMELIB_WRITE_REPAIR_GOLDEN=1` writes
 * them from the TypeScript, and every other run compares. Temporary: it goes with the TypeScript it records, later in
 * this plan.
 *
 * This file imports no product module the deletion schedules count: the test beside it does.
 *
 * Two-profile rule: isolated only. Every case runs on a fresh `createFakeHomeProfile()`, the Rust side is scripted per
 * case (an unscripted channel rejects by name) and nothing is spawned. There is no real-profile arm: a recording must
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

export const FAMILY = 'repair'

/** `GAMELIB_WRITE_REPAIR_GOLDEN=1` writes the goldens, anything else compares. */
export function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode: process.env.GAMELIB_WRITE_REPAIR_GOLDEN === '1' ? 'write' : 'compare'
  }
}

/** A scripted answer of one call: it resolves to `reply`, or rejects with `reject` as its message. */
export type Answer = { reply: unknown } | { reject: string }

export interface CaseSpec {
  name: string
  runner: 'gog' | 'legendary' | 'nile' | 'sideload' | 'steam'
  /** Default: a plain id for the runner. */
  appName?: string
  /** Default true. */
  online?: boolean
  /** The host notification service throws. */
  notifyThrows?: boolean
  /** The store's `<runner>_repair` call. */
  store?: Answer
  /** The title has its own ready bridge bottle holding its manifest. */
  bridgeBottle?: boolean
  /** What `steampoll_acf_read_update` answers for the native install; `null` when there is no manifest. */
  acf?: Record<string, unknown> | null
  /** What the bridge verify driver answers. */
  verify?: Answer
  /** The `steaminstall_validate` call. */
  validate?: Answer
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
