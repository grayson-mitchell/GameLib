/**
 * The recorder for the Phase 98.2 clear-cache goldens (98.2-23).
 *
 * It drives the REAL registered `clearCache` listener over fakes (the Rust transport, the two Amazon caches, the online
 * monitor, the renderer push and the dialog's two sinks) and records `{ input, effects, logs }` per case under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/clear_cache/<case>.json`. `effects` is every observable call in
 * order. `logs` is every warning, sorted: the TypeScript logged a failed clear from a promise handler, so its place
 * among the effects is not a behaviour. The Rust port (`gamelib_app::clear_cache`) is held to those bytes by
 * `tests/golden_clear_cache.rs`. No expected value is typed by hand: `GAMELIB_WRITE_CLEAR_CACHE_GOLDEN=1` writes the
 * goldens from the TypeScript, and the default mode compares against them.
 *
 * Nothing here touches a filesystem (but the goldens), a process or the network: every store and the transport are fakes.
 */
import { join } from 'path'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'clear_cache'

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

/** The Rust requests the clear makes, and the word each is recorded as. */
const CLEARS: Record<string, string> = {
  info_wiki_cache_clear: 'wiki',
  gog_clear_cache: 'gog',
  legendary_clear_cache: 'epic'
}

/** The one request that is not a clear. */
const CLEANUP = 'legendary_cleanup'

export type Rejecting = 'wiki' | 'gog' | 'epic' | 'cleanup'

export interface ClearCacheCase {
  id: string
  /** The listener's arguments, as the renderer sent them. */
  args: (boolean | undefined)[]
  /** Whether the app is online when the listener runs. */
  online: boolean
  /** The requests that reject. */
  rejects?: Rejecting[]
}

export interface ClearCacheGolden {
  input: { args: unknown[]; online: boolean; rejects: Rejecting[] }
  effects: Record<string, unknown>[]
  logs: { message: unknown; error?: string }[]
}

type Listener = (event: unknown, ...args: unknown[]) => void

/**
 * What the test injects: the listener's registration and the log and text spies. The registration is imported there,
 * because the registration census counts who imports it and a non-test file here would read as a new caller.
 */
export interface Wiring {
  register: (deps: never) => void
  /** Hands every warning the listener writes to `sink`. */
  captureWarnings: (sink: (message: unknown) => void) => void
}

const errorText = (error: unknown): string =>
  error instanceof Error ? error.message : String(error)

/** Lets every pending promise handler run: a request settles one turn later, then the push waits on all of them. */
async function settle(): Promise<void> {
  for (let turn = 0; turn < 4; turn++) {
    await new Promise((resolve) => setImmediate(resolve))
  }
}

export interface ClearCacheRun {
  golden: ClearCacheGolden
  /** The number of clears that had settled when the push was made, and the number that were asked for. */
  settledAtPush: number | undefined
  clearsAsked: number
}

export async function runClearCacheCase(
  testCase: ClearCacheCase,
  wiring: Wiring
): Promise<ClearCacheRun> {
  const rejects = testCase.rejects ?? []
  const effects: Record<string, unknown>[] = []
  const logs: ClearCacheGolden['logs'] = []
  let settled = 0
  let clearsAsked = 0
  let settledAtPush: number | undefined
  let whenOnline: (() => void) | undefined

  wiring.captureWarnings((message) => {
    // The TypeScript logs either one string or `[text, error]`.
    const [text, error] = Array.isArray(message) ? message : [message]
    logs.push({
      message: text,
      ...(error === undefined ? {} : { error: errorText(error) })
    })
  })

  const requestRustInvoke = (channel: string, args: unknown[]) => {
    const clear = CLEARS[channel]
    if (clear !== undefined) {
      clearsAsked++
      effects.push({ clear, args: structuredClone(args) })
    } else if (channel === CLEANUP) {
      effects.push({ cleanup: true })
    } else {
      effects.push({ unexpected: channel })
    }
    const word = clear ?? 'cleanup'
    // The answer comes a turn later, so a push that did not wait for it would be recorded before it settled.
    return new Promise((resolve, reject) => {
      setImmediate(() => {
        if (clear !== undefined) settled++
        if (rejects.includes(word as Rejecting)) {
          reject(new Error(`${channel} failed`))
        } else {
          resolve(null)
        }
      })
    })
  }

  const listeners: Record<string, Listener> = {}
  wiring.register({
    ipc: {
      on: (channel: string, listener: Listener) => {
        listeners[channel] = listener
      }
    },
    requestRustInvoke,
    stores: {
      nile: {
        installStore: {
          clear: () => effects.push({ clear: 'amazon-install-info' })
        },
        libraryStore: {
          clear: () => effects.push({ clear: 'amazon-library' }),
          get: () => [],
          set: () => effects.push({ unexpected: 'nile library write' })
        }
      }
    },
    onlineMonitor: {
      runOnceWhenOnline: (callback: () => void) => {
        effects.push({ waitOnline: true })
        if (testCase.online) callback()
        else whenOnline = callback
      }
    },
    appState: { raiseMainWindowForInAppDialog: () => undefined },
    dialogs: {},
    sendFrontendMessage: (channel: string, ...args: unknown[]) => {
      // The fifth argument is the dialog's ack id, which this dialog has none of.
      effects.push({ [channel]: args.filter((arg) => arg !== undefined) })
      return true
    },
    pushFrontendMessage: (channel: string, ...args: unknown[]) => {
      settledAtPush = settled
      effects.push({ push: channel, args })
    }
  } as never)

  const clearCache = listeners['clearCache']
  if (!clearCache) throw new Error('clearCache was not registered')

  clearCache(undefined, ...testCase.args)
  await settle()

  if (whenOnline) {
    effects.push({ online: true })
    whenOnline()
    await settle()
  }

  return {
    golden: {
      input: {
        // JSON has no `undefined`: an absent argument is recorded as `null`, which the listener treats the same way.
        args: testCase.args.map((arg) => arg ?? null),
        online: testCase.online,
        rejects
      },
      effects,
      logs: logs.sort((a, b) =>
        String(a.message).localeCompare(String(b.message))
      )
    },
    settledAtPush,
    clearsAsked
  }
}

/** `GAMELIB_WRITE_CLEAR_CACHE_GOLDEN=1` writes the goldens, anything else compares. */
function clearCacheGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_CLEAR_CACHE_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

const options = () => ({ root: FIXTURES_ROOT, mode: clearCacheGoldenMode() })

export function writeOrCompareClearCacheGolden(
  id: string,
  golden: ClearCacheGolden
): void {
  writeOrCompareGolden(FAMILY, id, golden, options())
}

export function syncClearCacheManifest(
  ids: readonly string[],
  floor: number
): void {
  syncManifest(FAMILY, ids, floor, options())
}

export function assertClearCacheManifest(
  ids: readonly string[],
  floor: number
): void {
  assertManifest(FAMILY, ids, floor, options())
}
