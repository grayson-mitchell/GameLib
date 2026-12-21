/**
 * The recorder of the Phase 98.4 `boot_jobs` goldens (98.4-02).
 *
 * The test beside it drives the real TypeScript boot jobs that move to Rust over recording fakes and records every call they
 * made, in order, under `src-tauri/crates/gamelib-app/tests/fixtures/golden/boot_jobs/<case>.json`: the releases fetch with
 * its two listeners (the anticheat decision in `sidecar/bootstrap.ts`, the wine call in `sidecar/wineReleasesListener.ts`),
 * the store-user reconcile, the Rosetta probe, the boot facts line and the asset-root check. The Rust port (98.4-11) is held
 * to those recordings. No golden is typed by hand: `GAMELIB_WRITE_BOOT_JOBS_GOLDEN=1` writes them from the TypeScript, and
 * every other run compares. Temporary: it goes with the TypeScript it records (98.4-11).
 *
 * This file imports no product module the deletion schedules count: the test beside it does.
 *
 * Two-profile rule: nothing here reads a profile, touches the network or spawns. HTTP is a spy that answers from the case,
 * the machine facts (`os`, platform, arch) are pinned, and the one real filesystem use is a temp directory the asset-root
 * cases lay empty files into, removed after each case and masked as `<tmp>` in every recorded line. There is no real-profile
 * arm: a recording must not depend on what the operator has installed (T-98.4-03).
 *
 * Texts are recorded as keys: the `i18next.t` fake returns a token naming the key, the default and the params. An error in a
 * log line is recorded as its class and code, never its text.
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

export const FAMILY = 'boot_jobs'

/** `GAMELIB_WRITE_BOOT_JOBS_GOLDEN=1` writes the goldens, anything else compares. */
export function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode:
      process.env.GAMELIB_WRITE_BOOT_JOBS_GOLDEN === '1' ? 'write' : 'compare'
  }
}

/** A scripted answer of a Rust request: it resolves `resolve`, rejects with `reject` as its message, or throws `throws`. */
export type RustAnswer =
  | { resolve: unknown }
  | { reject: string }
  | { throws: string }

/** The platform of one load of `sidecar/bootstrap.ts` (`isMac` is a module constant read at import). */
export type Platform = 'linux' | 'darwin' | 'win32'

/** Whether the online monitor runs a callback at once or holds it until the case says the network is back. */
type OnlineMode = 'immediate' | 'deferred'

export interface ReleasesSpec {
  name: string
  load: Platform
  online?: OnlineMode
  /** The releases file the GET returns, or a rejection. Default: both hashes set. */
  get?: { data: unknown } | { reject: string }
  /** `info_anticheat_status`'s answer. Default `{ needed: false }`. */
  status?: RustAnswer
  /** `info_anticheat_download`'s answer. Default `{ written: true }`. */
  download?: RustAnswer
  /** `wine_releases_info_ready`'s answer. Default resolves null. */
  wine?: RustAnswer
  /** Bring the network back after the first drain (a `deferred` case). */
  goOnline?: boolean
  /** `runOnceWhenOnline` throws this message on its first call. */
  monitorThrows?: string
}

export interface ReconcileSpec {
  name: string
  online?: OnlineMode
  /** `legendary_is_logged_in`'s answer. */
  answer: RustAnswer
  goOnline?: boolean
  /** `configStore.delete` throws this message. */
  deleteThrows?: string
  /** `runOnceWhenOnline` throws this message. */
  monitorThrows?: string
}

export interface RosettaSpec {
  name: string
  load: Platform
  /** What the `arch -x86_64 sysctl` probe does. */
  probe: { code: number | null; timedOut?: boolean } | { throws: string }
  /** `i18nReady` rejects with this message. */
  i18nRejects?: string
  /** `showMessageBox` rejects with this message. */
  dialogRejects?: string
}

export interface FactsSpec {
  name: string
  load: Platform
  arch: string
  release: string
  /** The CPU model of each core; none means no CPU is reported. */
  cpus: string[]
  /** Total memory in bytes. */
  memoryBytes: number
}

export interface AssetRootSpec {
  name: string
  load: Platform
  arch?: string
  /** `GAMELIB_APP_ROOT` is set to the app root (else unset). */
  appRootEnv?: boolean
  /** The public directory exists. Default true. */
  publicDir?: boolean
  /** The runner binaries present under `bin/x64/<platform>/`. Default all four. */
  present?: string[]
  /** The runner binaries present under `bin/<arch>/<platform>/` (for a non-x64 arch). */
  presentNative?: string[]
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
