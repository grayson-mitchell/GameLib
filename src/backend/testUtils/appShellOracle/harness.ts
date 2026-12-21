/**
 * The recorder of the Phase 98.4 `app_shell` goldens (98.4-02).
 *
 * The test beside it drives the real TypeScript app-shell registration (`backend/sidecar/appShellFlowRegistration.ts`: the
 * `frontendReady` handler and the three invoke handles `getLoginBackground`, `getCurrentChangelog` and `getLatestReleases`)
 * over recording fakes for every collaborator and records every call it made, in order, under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/app_shell/<case>.json`; the Rust port (98.4-09) is held to those
 * recordings. No golden is typed by hand: `GAMELIB_WRITE_APP_SHELL_GOLDEN=1` writes them from the TypeScript, and every other
 * run compares. Temporary: it goes with the TypeScript it records (98.4-09).
 *
 * This file imports no product module the deletion schedules count: the test beside it does.
 *
 * Two-profile rule: nothing here reads a profile, touches the network or spawns. The one real filesystem use is a temp
 * directory the recorder writes a few-byte fixture image and a fixture changelog into (never a real picture), removed after
 * each case. There is no real-profile arm: a recording must not depend on what the operator has installed.
 *
 * Texts are recorded as keys: the `i18next.t` fake returns a token naming the key, the default and the params, so a golden
 * holds which sentences were asked for with which values (never catalogue wording). An error in a log line is recorded as its
 * class and code, never its text (the text of a parse error moves between Node versions and a filesystem error names a path).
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

export const FAMILY = 'app_shell'

/** `GAMELIB_WRITE_APP_SHELL_GOLDEN=1` writes the goldens, anything else compares. */
export function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode:
      process.env.GAMELIB_WRITE_APP_SHELL_GOLDEN === '1' ? 'write' : 'compare'
  }
}

/** A scripted answer of a Rust request: it resolves `resolve`, rejects with `reject` as its message, or throws `throws`. */
export type RustAnswer =
  | { resolve: unknown }
  | { reject: string }
  | { throws: string }

/** The process-level facts the module constants read at import: each key is one isolated load. */
export type LoadKey =
  | 'linux'
  | 'linux-nogui'
  | 'linux-snap'
  | 'linux-snap-nogui'
  | 'win32'
  | 'win32-nogui'
  | 'darwin'

/** What the Windows VC redist probe's process answers. */
export interface VcProbe {
  /** Lines naming `Microsoft Visual C++ 2022`. */
  matching?: number
  /** Lines naming another product (they are not counted). */
  other?: number
  code?: number | null
  timedOut?: boolean
  stderr?: string
  /** The runner throws this message. */
  throws?: string
  /** How long the probe took on the pinned clock. Default 1234. */
  probeMs?: number
}

export interface ShellSpec {
  name: string
  load: LoadKey
  /** How many times the renderer delivers `frontendReady`. Default 1. */
  calls?: number
  /** `showSnapWarning` in the config store; absent leaves the key unset (the default `true` applies). */
  showSnapWarning?: boolean
  /** `skipVcRuntime` in the config store; absent leaves it unset. */
  skipVcRuntime?: boolean
  vc?: VcProbe
  /** The answer of the readopted-games announce. Default resolves 3. */
  announce?: RustAnswer
  /** The answer of the read-only stores notice. Default resolves null. */
  notice?: RustAnswer
  /** `sendFrontendMessage` throws this message (the dialog falls back to a message box). */
  sendThrows?: string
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

/** An error from any realm (a filesystem error is not an `instanceof Error` of the test's realm). */
function isError(value: unknown): value is Error {
  return (
    value instanceof Error ||
    Object.prototype.toString.call(value) === '[object Error]'
  )
}

/** An error as its class and filesystem code only (see the file header). */
function errorShape(error: Error): string {
  const code = (error as { code?: unknown }).code
  return typeof code === 'string' ? `${error.name} ${code}` : error.name
}

/** One log message as text: a string as is, a list joined by spaces, an error by its class and code, an object as JSON. */
export function renderLog(message: unknown): string {
  if (Array.isArray(message)) {
    return (message as unknown[]).map(renderLog).join(' ')
  }
  if (typeof message === 'string') return message
  if (isError(message)) return `Error: ${errorShape(message)}`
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
    const { defaultValue, replace, ...rest } = second as {
      defaultValue?: unknown
      replace?: unknown
    }
    fallback = defaultValue
    params = replace ?? (Object.keys(rest).length > 0 ? rest : null)
  }
  return `[[t ${key} | ${String(fallback)} | ${JSON.stringify(params)}]]`
}
