/**
 * The recorder of the Phase 98.4 `links` goldens (98.4-01).
 *
 * The test beside it drives the real TypeScript `handleProtocol` (`backend/protocol.ts`) over recording fakes for every
 * collaborator and records every call it made, in order, under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/links/<case>.json`; the Rust link port (98.4-03) is held to those
 * recordings. No golden is typed by hand: `GAMELIB_WRITE_LINKS_GOLDEN=1` writes them from the TypeScript, and every other
 * run compares. Temporary: it goes with the TypeScript it records (98.4-08).
 *
 * This file imports no product module the deletion schedules count: the test beside it does.
 *
 * Two-profile rule: nothing here reads a profile, touches the network or spawns. Every collaborator is a fake the case
 * scripts, and an unscripted call rejects by name. There is no real-profile arm: a recording must not depend on what the
 * operator has installed.
 *
 * Texts are recorded as keys: the `i18next.t` fake returns a token naming the key, the default and the params, so a golden
 * holds which sentences were asked for with which values (never catalogue wording), the `gamelib_app::mac32` shape.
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

export const FAMILY = 'links'

/** `GAMELIB_WRITE_LINKS_GOLDEN=1` writes the goldens, anything else compares. */
export function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode: process.env.GAMELIB_WRITE_LINKS_GOLDEN === '1' ? 'write' : 'compare'
  }
}

export type RunnerName = 'legendary' | 'gog' | 'nile' | 'sideload' | 'steam'

/** A scripted answer of one call: it resolves to `reply`, or rejects with `reject` as its message. */
export type Answer = { reply: unknown } | { reject: string }

/** One game of the fake library. */
export interface LibraryGame {
  title: string
  installed: boolean
  /** The install path; absent means the game has an install with no path. */
  installPath?: string
  /** `false`: the game has no `install` member at all. Default true. */
  hasInstall?: boolean
}

/** A scripted answer of the dialog: the pressed index, or a dismissal (the caller receives its `cancelId`). */
export type DialogAnswer = number | 'dismiss'

export interface CaseSpec {
  name: string
  /** The argv the handler receives. */
  argv: string[]
  /** Load `protocol.ts` with `--no-gui` on `process.argv` (`isCLINoGui` is a module constant). */
  noGui?: boolean
  /** Whether the renderer reported ready. Default true. */
  frontendReady?: boolean
  /** What `process.uptime()` reads, in seconds. Default 600. */
  uptime?: number
  /** `hideWindowOnProtocolLaunch`; absent leaves the setting out. */
  hideOnProtocolLaunch?: boolean
  /** `ignoreGameUpdates` of every game's settings. */
  ignoreGameUpdates?: boolean
  /** The library, by runner and app name. */
  library?: Partial<Record<RunnerName, Record<string, LibraryGame>>>
  /** The answers of the message boxes, in order. */
  dialog?: DialogAnswer[]
  /** What `inAppDialogRaiseCount` reads, call by call; the last value repeats. Default zero. */
  raiseCounts?: number[]
  /** `launcher.launchEventCallback`. Default `{ status: 'done' }`. */
  launch?: Answer
  /** What the Steam router's `launch` answers. Default true. */
  steamLaunch?: boolean
  /** `refreshInstalled` per runner. Default resolves. */
  refresh?: Partial<Record<'gog' | 'legendary', Answer>>
}

export interface Golden {
  case: string
  input: Record<string, unknown>
  effects: Record<string, unknown>[]
  settle: 'resolved' | { rejected: string }
  returned: unknown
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
  if (message instanceof URLSearchParams) return `?${message.toString()}`
  return JSON.stringify(message)
}

/**
 * The token the `i18next.t` fake returns for a call: it names the key, the default and the params, so a golden holds
 * which sentence was asked for and with which values.
 */
export function textToken(key: string, second: unknown): string {
  let fallback: unknown = second
  let params: unknown = null
  if (typeof second === 'object' && second !== null) {
    const options = second as { defaultValue?: unknown; replace?: unknown }
    fallback = options.defaultValue
    params = options.replace ?? null
  }
  return `[[t ${key} | ${String(fallback)} | ${JSON.stringify(params)}]]`
}
