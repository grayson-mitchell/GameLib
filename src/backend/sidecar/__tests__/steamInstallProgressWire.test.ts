/**
 * `steamInstallProgress` WIRE CONTRACT (G-90.1-2, UAT 90.1 test 2): the one golden frame line Rust
 * serialises, carried through the REAL sidecar transport to the registered listener and on to the
 * `progressUpdate-<app>` event the stall watchdog re-arms on.
 *
 * WHY THIS FILE EXISTS. A `send` channel fails silently on a one-sided rename or envelope change:
 * no marker frame, no timeout, no log line. The Rust channel literal (`steaminstall_dispatch.rs`,
 * `PROGRESS_FRAME`) and the TS channel key (`sidecarInternal.ts`, `installProgressFrames.ts`) are
 * two hand-written strings, and each side's own tests ran against its own copy of the contract. A
 * rename on one side compiled, typechecked and passed every test, and starved the 8-minute stall
 * watchdog, which then aborts every Rust install that runs longer than 8 minutes.
 *
 * The contract has ONE copy: `gamelib-steaminstall/tests/fixtures/sidecar_frame/steamInstallProgress.json`.
 * The Rust test `steaminstall_dispatch_progress_frame_matches_the_sidecar_golden_line` asserts it equals
 * the request the shell builds from a real `ProgressMapper` event on `PROGRESS_FRAME`; this file writes
 * those same bytes to a real transport's stdin.
 *
 * Gates:
 *   shape  - the golden is one Rust-serialised `send` line on the schema channel.
 *   tracer - the golden, written verbatim over `createTestSidecarRpc().start` (decoder, `dispatchSend` and the
 *            strict validator in the loop) to the real listener, yields one `progressUpdate-<app>` emit, payload
 *            unchanged.
 *   pins   - the Rust const, `ShellFrontend::bus`, `send_frame_to_sidecar` and the `handlers.ts` registration,
 *            read as comment-stripped production source (with a self-test that the stripping is live).
 *   T-D    - raw stdin lines keep a real `withStallTimeout` at `INSTALL_NO_PROGRESS_TIMEOUT_MS` pending past
 *            three windows; it trips with a `StallError` once they stop.
 *   T-E    - negative controls: a renamed channel or a dropped `{ event, payload }` envelope starves it.
 *
 * Deleted with `installProgressFrames.ts` in Phase 93, per the listener's schedule row in
 * `steamServicesShimSchedule.test.ts`.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { PassThrough } from 'node:stream'

import { createBackendEvents } from 'backend/backend_events'
import type { BackendEventBus } from 'backend/backend_events'
import { createTestSidecarRpc } from 'backend/testUtils/testSidecarRpc'
import { REPO_ROOT } from 'backend/testUtils/infoPortGate'
import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import { registerSteamInstallProgressListener } from 'backend/storeManagers/steam/session/installProgressFrames'
import { createIpcRegistry } from '../ipcRegistry'

/** The schema's own key, so a rename of `steamInstallProgress` there fails tsc here. */
const TS_CHANNEL =
  'steamInstallProgress' satisfies keyof typeof sidecarInternalSendArgs

const GOLDEN_PATH = join(
  REPO_ROOT,
  'src-tauri/crates/gamelib-steaminstall/tests/fixtures/sidecar_frame/steamInstallProgress.json'
)
/** The golden as raw text: written to the transport verbatim, never re-serialised. */
const GOLDEN_TEXT = readFileSync(GOLDEN_PATH, 'utf8')

interface GoldenFrame {
  id: string
  kind: string
  channel: string
  args: { event: string; payload: { appName: string } }[]
}

const golden = (): GoldenFrame => JSON.parse(GOLDEN_TEXT) as GoldenFrame

function startTransport(events: BackendEventBus): { input: PassThrough } {
  const rpc = createTestSidecarRpc()
  const ipc = createIpcRegistry()
  registerSteamInstallProgressListener(ipc, () => ({ appRuntime: { events } }))
  const input = new PassThrough()
  const output = new PassThrough()
  // Nothing replies to a `send`; drain the stream anyway so it can never back up.
  output.resume()
  rpc.start(input, output, ipc)
  return { input }
}

const flush = async (): Promise<void> => {
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
}

afterEach(() => {
  jest.useRealTimers()
  jest.restoreAllMocks()
})

describe('the golden line', () => {
  test('the golden is one Rust-serialised send line on the schema channel', () => {
    expect(GOLDEN_TEXT.endsWith('\n')).toBe(true)
    expect(GOLDEN_TEXT.split('\n').length - 1).toBe(1)
    expect(GOLDEN_TEXT).not.toContain('\r')

    const frame = golden()
    expect(typeof frame.id).toBe('string')
    expect(frame.kind).toBe('send')
    expect(frame.channel).toBe(TS_CHANNEL)
    expect(Array.isArray(frame.args)).toBe(true)
    expect(frame.args).toHaveLength(1)
    expect(Object.keys(frame.args[0] ?? {}).sort()).toEqual([
      'event',
      'payload'
    ])
    expect(Object.keys(sidecarInternalSendArgs)).toContain(TS_CHANNEL)
  })
})

describe('the golden line through the real sidecar transport', () => {
  test('emits progressUpdate-app once, payload unchanged', async () => {
    const events = createBackendEvents()
    const emit = jest.spyOn(events, 'emit')
    const { input } = startTransport(events)

    // The golden bytes, verbatim: never re-serialised, and the listener is never called directly.
    input.write(GOLDEN_TEXT)
    await flush()

    const sent = golden().args[0]
    expect(sent).toBeDefined()
    expect(emit).toHaveBeenCalledTimes(1)
    expect(emit).toHaveBeenCalledWith(sent?.event, sent?.payload)
    expect(sent?.event).toBe(`progressUpdate-${sent?.payload.appName}`)
    input.end()
  })
})
