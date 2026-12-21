/**
 * The recorder of the Phase 98.4 `oauth_capture` goldens (98.4-02).
 *
 * The test beside it drives the real TypeScript `matchOAuthRedirect` and `captureOAuthLogin`
 * (`backend/sidecar/oauthLoginCapture.ts`) and the `oauthCaptureLogin` handler's validation
 * (`oauthLoginFlowRegistration.ts`) over a recording login-window seam and a fake clock, and records every call the run made,
 * in order, under `src-tauri/crates/gamelib-app/tests/fixtures/golden/oauth_capture/<case>.json`; the Rust capture port
 * (98.4-04) is held to those recordings. No golden is typed by hand: `GAMELIB_WRITE_OAUTH_CAPTURE_GOLDEN=1` writes them from
 * the TypeScript, and every other run compares. Temporary: it goes with the TypeScript it records (98.4-10).
 *
 * This file imports no product module the deletion schedules count: the test beside it does.
 *
 * Two-profile rule: nothing here reads a profile, touches the network or spawns. The seam is a fake the case scripts and an
 * unscripted call rejects by name. There is no real-profile arm: a recording must not depend on what the operator has
 * installed. Every code and token in a case is a synthetic fixture value (`fixture`), and no log line of any case may carry a
 * code or a full URL (T-98.4-02).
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

export const FAMILY = 'oauth_capture'

/** `GAMELIB_WRITE_OAUTH_CAPTURE_GOLDEN=1` writes the goldens, anything else compares. */
export function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode:
      process.env.GAMELIB_WRITE_OAUTH_CAPTURE_GOLDEN === '1'
        ? 'write'
        : 'compare'
  }
}

export type Runner = 'legendary' | 'gog' | 'nile'

/** One navigation event the fake seam hands back. */
export interface NavEvent {
  event: 'started' | 'finished' | 'closed'
  url: string
}

/** A scripted reply of one `takeEvents` call: its events, or a rejection (a plain string when `plain`), after `delayMs`. */
export type TakeReply =
  | { events: NavEvent[]; delayMs?: number }
  | { reject: string; plain?: boolean; delayMs?: number }

export interface PollSpec {
  name: string
  runner: Runner
  url?: string
  /** The load of `oauthLoginCapture.ts`: its `isMac` is a module constant, so the platform is set for the load. */
  platform?: 'darwin' | 'win32' | 'linux'
  /** Environment variables set for the run (the `GAMELIB_OAUTH_UA_<RUNNER>` override). */
  env?: Record<string, string>
  /** The `{ deadlineMs, pollMs }` options; absent passes none. */
  options?: { deadlineMs?: number; pollMs?: number }
  /** The `open` answer: a label, or a rejection (a plain string when `plain`), after `delayMs`. */
  open?:
    | { label: string; delayMs?: number }
    | { reject: string; plain?: boolean }
  /** The `takeEvents` replies, in order; once spent it answers an empty list. */
  takes?: TakeReply[]
  /** The `close` answer: absent resolves true. */
  close?: { reject: string }
  /** The clock steps, in milliseconds, each followed by a drain of the promise queue. */
  advance: number[]
}

export interface ValidateSpec {
  name: string
  /** The handler's args after the event. */
  args: unknown[]
  /** `getOrThrow` throws this message (no seam installed). */
  seamThrows?: string
  takes?: TakeReply[]
  advance?: number[]
}

export interface Golden {
  case: string
  input: Record<string, unknown>
  effects: Record<string, unknown>[]
  returned: unknown
  [extra: string]: unknown
}

/** A JSON copy, so a recording never holds a live object. */
export const plain = <T>(value: T): T =>
  value === undefined ? (null as T) : (JSON.parse(JSON.stringify(value)) as T)

export const messageOf = (error: unknown): string =>
  error instanceof Error ? error.message : String(error)

/** One log message as text: a string as is, a list joined by spaces, an error by its message, an object as JSON. */
export function renderLog(message: unknown): string {
  if (Array.isArray(message)) {
    return (message as unknown[]).map(renderLog).join(' ')
  }
  if (typeof message === 'string') return message
  if (message instanceof Error) return `Error: ${message.message}`
  return JSON.stringify(message)
}
