/**
 * The recorder for the Phase 98 store-embed goldens (98-07).
 *
 * An oracle test drives the REAL `registerStoreEmbedFlows` (`backend/sidecar/storeEmbedFlowRegistration.ts`) over a fake
 * ipc registry and a scripted `requestRustInvoke`, one renderer call per case, and records what it did as a golden under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/store_embed/<case>.json`. The Rust repack and reply code
 * (`gamelib_app::store_embed`) is held to those bytes by `tests/golden_store_embed.rs`. No expected value is typed by
 * hand: `GAMELIB_WRITE_STORE_EMBED_GOLDEN=1` writes the goldens from the TypeScript (write mode exists in the TS oracle
 * only), and the default mode compares against them, so a hand edit of a golden fails the compare run.
 * `deltas.json` is written by a person: it names a deliberate Rust difference with its reason.
 *
 * The recorder is deleted with the registration it drives (98-07, Task 3); the goldens and the Rust replay stay.
 *
 * Fixture layout (the shape of the connectivity family):
 *   golden/store_embed/<case>.json   `{ description, channel, args, rust, rustCalls, reply, failure }`
 *   golden/store_embed/MANIFEST.json `{ count, floor }`
 *   golden/store_embed/deltas.json   case id -> a documented Rust-side difference
 *
 * `args` are the renderer's positional args as they cross the wire (a JSON round trip, so a positional `undefined`
 * is `null`). `rust` scripts what Rust answers (`{ ok }` or `{ error }`). `rustCalls` is what the TypeScript sent to
 * Rust (channel and args, as JSON: a key whose value is `undefined` is absent, exactly as on the wire). `reply` is
 * what the renderer's handler answered (`null` for a send), and `failure` the message the TypeScript logged for the
 * failure, or `null`. A malformed Rust answer that the TypeScript echoes into a message is scripted with its keys sorted
 * (see the test's `ok()`), the order `serde_json` prints them in.
 */
import { join } from 'path'
import { bindLogTransport, flushLogForwarder, LogPrefix } from 'backend/logger'
import { createIpcRegistry } from 'backend/sidecar/ipcRegistry'
import { registerStoreEmbedFlows } from 'backend/sidecar/storeEmbedFlowRegistration'
import { createStoreEmbedSeam } from 'backend/store/storeEmbedSeam'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'
import type { LogFrame } from 'common/types/sidecarTransport'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'store_embed'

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

/** `GAMELIB_WRITE_STORE_EMBED_GOLDEN=1` writes the goldens, anything else compares. */
function storeEmbedGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_STORE_EMBED_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

/** What the scripted Rust answers to the one call a case makes. */
export type RustScript = { ok: unknown } | { error: string }

export interface StoreEmbedCase {
  /** The golden's file name: a plain name. */
  id: string
  description: string
  /** The renderer channel (`storeEmbedOpen`, ...). */
  channel: string
  /** The renderer's positional args, as written for the TypeScript call (a JSON round trip makes them wire args). */
  args: unknown[]
  rust: RustScript
}

interface RustCall {
  channel: string
  args: unknown
}

interface StoreEmbedGolden {
  description: string
  channel: string
  args: unknown
  rust: RustScript
  rustCalls: RustCall[]
  /** The handler's answer; `null` for the send channel. */
  reply: unknown
  /** The message the TypeScript logged for the failure of this call, or `null`. */
  failure: string | null
}

/** The general-log frames the logger hands the bound transport (the send arm logs through the file logger). */
const frames: LogFrame[] = []
let transportBound = false

function bindCaptureTransport(): void {
  if (transportBound) return
  transportBound = true
  bindLogTransport({
    send(frame, onWritten) {
      frames.push(frame)
      onWritten()
      return true
    },
    onReady() {
      // Never backed up.
    }
  })
}

/** The Backend-prefixed lines the logger wrote since the last drain. */
async function drainBackendLogs(): Promise<string[]> {
  await flushLogForwarder()
  const lines: string[] = []
  for (const frame of frames.splice(0)) {
    for (const batch of frame.batch) {
      for (const entry of batch.entries) {
        if (!('line' in entry)) continue
        if (entry.line.prefix !== LogPrefix.Backend) continue
        lines.push(entry.line.msg)
      }
    }
  }
  return lines
}

/** The send arm's failure log line starts like this; what follows is the thrown message. */
const SEND_FAILURE_PREFIX =
  '[storeEmbedFlowRegistration] storeEmbedSetBounds failed: '

const flush = () => new Promise<void>((resolve) => setImmediate(resolve))

/** Runs one case on a fresh registration and returns the golden it records. */
export async function runStoreEmbedCase(
  testCase: StoreEmbedCase
): Promise<StoreEmbedGolden> {
  bindCaptureTransport()
  await drainBackendLogs()
  const rustCalls: RustCall[] = []
  const warnings: string[] = []
  const warn = jest.spyOn(console, 'warn').mockImplementation((...parts) => {
    // The handle arms log their failure with `console.warn(prefix, message)`.
    warnings.push(String(parts[1]))
  })
  try {
    const ipc = createIpcRegistry()
    registerStoreEmbedFlows({
      ipc,
      storeEmbed: createStoreEmbedSeam(),
      requestRustInvoke: ((channel: string, args: unknown[]) => {
        // JSON round trip: the wire drops a key whose value is `undefined`.
        rustCalls.push({
          channel,
          args: JSON.parse(JSON.stringify(args)) as unknown
        })
        const rust = testCase.rust
        return 'error' in rust
          ? Promise.reject(new Error(rust.error))
          : Promise.resolve(rust.ok)
      }) as never
    })

    // The renderer's args cross the wire as JSON.
    const wireArgs = JSON.parse(JSON.stringify(testCase.args)) as unknown[]
    let reply: unknown = null
    let failure: string | null = null
    const handler = ipc.getHandler(testCase.channel)
    if (handler) {
      reply = await (
        handler as (event: unknown, ...args: unknown[]) => Promise<unknown>
      )({}, ...wireArgs)
      await flush()
      failure = warnings[0] ?? null
    } else {
      const listener = ipc.getListeners(testCase.channel)[0]
      if (!listener) throw new Error(`no ipc entry for ${testCase.channel}`)
      ;(listener as (event: unknown, ...args: unknown[]) => void)(
        {},
        ...wireArgs
      )
      await flush()
      const logs = await drainBackendLogs()
      const line = logs.find((text) => text.includes(SEND_FAILURE_PREFIX))
      if (line) {
        failure = line.slice(
          line.indexOf(SEND_FAILURE_PREFIX) + SEND_FAILURE_PREFIX.length
        )
      }
    }
    return {
      description: testCase.description,
      channel: testCase.channel,
      args: wireArgs,
      rust: testCase.rust,
      rustCalls,
      reply,
      failure
    }
  } finally {
    warn.mockRestore()
  }
}

/** Write mode records the golden; compare mode asserts the committed text equals what the TypeScript does now. */
export function writeOrCompareStoreEmbedGolden(
  id: string,
  golden: StoreEmbedGolden
): void {
  writeOrCompareGolden(FAMILY, id, golden, {
    root: FIXTURES_ROOT,
    mode: storeEmbedGoldenMode()
  })
}

/** Write mode: records `{ count, floor }` and drops goldens no case produces. Compare mode does nothing. */
export function syncStoreEmbedManifest(
  caseIds: readonly string[],
  defaultFloor: number
): void {
  syncManifest(FAMILY, caseIds, defaultFloor, {
    root: FIXTURES_ROOT,
    mode: storeEmbedGoldenMode()
  })
}

/** The vacuous-pass guard: the case list is at or above `minFloor` and the folder holds one golden per case. */
export function assertStoreEmbedManifest(
  caseIds: readonly string[],
  minFloor: number
): void {
  assertManifest(FAMILY, caseIds, minFloor, {
    root: FIXTURES_ROOT,
    mode: storeEmbedGoldenMode()
  })
}
