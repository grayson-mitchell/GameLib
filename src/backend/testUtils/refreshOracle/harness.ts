/**
 * The recorder for the Phase 98.2 refresh goldens (98.2-15).
 *
 * It drives the REAL registered `refreshLibrary` handler over fake managers and records `{ input, effects, answer }` per
 * case under `src-tauri/crates/gamelib-app/tests/fixtures/golden/refresh/<case>.json`. `effects` is every observable call
 * in order: the trigger note and the Humble recompute (each as the Rust request the real TypeScript made), each store's
 * refresh and each log line. The Rust port (`gamelib_app::refresh`) is held to those bytes by
 * `tests/golden_refresh.rs`. No expected value is typed by hand: `GAMELIB_WRITE_REFRESH_GOLDEN=1` writes the goldens
 * from the TypeScript, and the default mode compares against them.
 *
 * Nothing here touches a filesystem, a process or the network: the managers and the Rust transport are fakes.
 */
import { join } from 'path'
import type { Runner } from 'common/types'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'refresh'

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

/** The boot's manager order (`createStoreManagers`): the order the all-runners branch starts them in. */
export const RUNNER_ORDER: readonly Runner[] = [
  'sideload',
  'gog',
  'legendary',
  'nile',
  'steam'
]

export interface RefreshCase {
  id: string
  /** The handler's arguments, as the renderer sent them. */
  args: (string | null | undefined)[]
  /** The stores whose refresh rejects. */
  rejects?: Runner[]
  /** The Humble recompute rejects. */
  humbleRejects?: boolean
}

export interface RefreshGolden {
  input: {
    args: unknown[]
    rejects: Runner[]
    humbleRejects: boolean
  }
  effects: Record<string, unknown>[]
  answer: { resolved: true } | { rejected: string }
}

type Handler = (event: unknown, ...args: unknown[]) => Promise<unknown>

/**
 * What the test injects: the handler's registration, the auth-trigger shim and the log spies. The registration and the
 * shim are imported there, because the registration and shim censuses count who imports them and a non-test file here
 * would read as a new caller.
 */
export interface Wiring {
  register: (deps: never) => void
  createAuthTrigger: (rust: RustInvokeDeps) => unknown
  /** Hands every log line the handler writes to `sink`. */
  captureLog: (
    sink: (level: 'info' | 'warning', message: unknown, prefix: unknown) => void
  ) => void
}

const errorText = (error: unknown): string =>
  error instanceof Error ? error.message : String(error)

export async function runRefreshCase(
  testCase: RefreshCase,
  wiring: Wiring
): Promise<RefreshGolden> {
  const rejects = testCase.rejects ?? []
  const humbleRejects = testCase.humbleRejects ?? false
  const effects: Record<string, unknown>[] = []

  wiring.captureLog((level, message, prefix) => {
    // The handler logs either one string or `[text, error]`.
    const [text, error] = Array.isArray(message) ? message : [message]
    effects.push({
      log: level,
      prefix,
      message: text,
      ...(error === undefined ? {} : { error: errorText(error) })
    })
  })

  const rust = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      effects.push({ rust: channel, args: structuredClone(args) })
      if (channel === 'humble_recompute_ownership' && humbleRejects) {
        return Promise.reject(new Error(`${channel} failed`))
      }
      return Promise.resolve(
        channel === 'humble_recompute_ownership' ? null : {}
      )
    }
  } as unknown as RustInvokeDeps

  const library = Object.fromEntries(
    RUNNER_ORDER.map((runner) => [
      runner,
      {
        refresh: () => {
          effects.push({ refresh: runner })
          return rejects.includes(runner)
            ? Promise.reject(new Error(`${runner} refresh failed`))
            : Promise.resolve(null)
        }
      }
    ])
  )

  const handlers: Record<string, Handler> = {}
  wiring.register({
    ipc: {
      handle: (channel: string, handler: Handler) => {
        handlers[channel] = handler
      },
      on: () => undefined
    },
    managers: { library },
    steamSession: { authTrigger: wiring.createAuthTrigger(rust) },
    humble: rust
  } as never)

  const refreshLibrary = handlers['refreshLibrary']
  if (!refreshLibrary) throw new Error('refreshLibrary was not registered')

  let answer: RefreshGolden['answer'] = { resolved: true }
  try {
    await refreshLibrary(undefined, ...testCase.args)
  } catch (error) {
    answer = { rejected: errorText(error) }
  }

  return {
    input: {
      // JSON has no `undefined`: an absent argument is recorded as `null`, which the handler treats the same way.
      args: testCase.args.map((arg) => arg ?? null),
      rejects,
      humbleRejects
    },
    effects,
    answer
  }
}

/** `GAMELIB_WRITE_REFRESH_GOLDEN=1` writes the goldens, anything else compares. */
function refreshGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_REFRESH_GOLDEN === '1' ? 'write' : 'compare'
}

const options = () => ({ root: FIXTURES_ROOT, mode: refreshGoldenMode() })

export function writeOrCompareRefreshGolden(
  id: string,
  golden: RefreshGolden
): void {
  writeOrCompareGolden(FAMILY, id, golden, options())
}

export function syncRefreshManifest(
  ids: readonly string[],
  floor: number
): void {
  syncManifest(FAMILY, ids, floor, options())
}

export function assertRefreshManifest(
  ids: readonly string[],
  floor: number
): void {
  assertManifest(FAMILY, ids, floor, options())
}
