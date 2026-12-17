/**
 * `steamInstallProgress` WIRE CONTRACT (G-90.1-2, UAT 90.1 test 2): the one golden frame line Rust
 * serialises, carried through the REAL sidecar transport to the registered listener and on to the
 * `progressUpdate-<app>` event on the sidecar's bus. The TS stall watchdog that re-armed on the event is deleted
 * (93-21); what is left to prove until the frame goes is the wire itself.
 *
 * WHY THIS FILE EXISTS. A `send` channel fails silently on a one-sided rename or envelope change:
 * no marker frame, no timeout, no log line. The Rust channel literal (`steaminstall_dispatch.rs`,
 * `PROGRESS_FRAME`) and the TS channel key (`sidecarInternal.ts`, `installProgressFrames.ts`) are
 * two hand-written strings, and each side's own tests ran against its own copy of the contract. A
 * rename on one side compiled, typechecked and passed every test, and delivered nothing.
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
 *   T-D    - raw stdin lines with advancing values each reach the event once.
 *   T-E    - negative controls: a renamed channel or a dropped `{ event, payload }` envelope reaches nothing.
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
import {
  readTauriShellProductionFile,
  readTopLevelFnBody
} from 'backend/testUtils/tauriShellSource'
import {
  normalizeSourceWhitespace,
  stripSourceComments,
  stripTrailingLineComment,
  stripTrailingLineCommentTs
} from 'backend/testUtils/stripSourceComments'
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

// ---- Cross-side pins, on comment-stripped PRODUCTION source ----

/**
 * Two-stage Rust strip (`steamFocusRefreshWire.test.ts`'s recipe) over a shell file with its test modules
 * cut, so neither a doc comment nor this plan's own Rust test can satisfy a pin.
 */
function loadRustCode(relPath: string): string {
  return stripSourceComments(readTauriShellProductionFile(relPath))
    .split('\n')
    .filter((line) => !line.trim().startsWith('//'))
    .map(stripTrailingLineComment)
    .join('\n')
}

/** The same two-stage strip for a TS file under the repo root. */
function loadTsCode(relPath: string): string {
  return stripSourceComments(readFileSync(join(REPO_ROOT, relPath), 'utf8'))
    .split('\n')
    .filter((line) => !line.trim().startsWith('//'))
    .map(stripTrailingLineCommentTs)
    .join('\n')
}

const DISPATCH_RS = 'steaminstall_dispatch.rs'

describe('cross-side pins', () => {
  test('self-test: the stripping is live (a doc-comment-only phrase does not survive it)', () => {
    // "The sidecar listener is 90.1-20" exists only in PROGRESS_FRAME's `///` doc.
    expect(readTauriShellProductionFile(DISPATCH_RS)).toContain(
      'The sidecar listener is 90.1-20'
    )
    expect(loadRustCode(DISPATCH_RS)).not.toContain(
      'The sidecar listener is 90.1-20'
    )
  })

  test('T-A: the Rust PROGRESS_FRAME const carries the schema channel, exactly once', () => {
    const decl = `pub(crate) const PROGRESS_FRAME: &str = "${TS_CHANNEL}";`
    const code = loadRustCode(DISPATCH_RS)
    expect(code.split(decl).length - 1).toBe(1)
  })

  test('T-B producer: ShellFrontend::bus sends the progress frame on PROGRESS_FRAME', () => {
    const lines = loadRustCode(DISPATCH_RS).split('\n')
    const start = lines.indexOf('impl Frontend for ShellFrontend {')
    expect(start).toBeGreaterThan(-1)
    const end = lines.indexOf('}', start)
    expect(end).toBeGreaterThan(start)
    const block = normalizeSourceWhitespace(lines.slice(start, end).join('\n'))
    expect(block).toContain('fn bus(&self, event: &str, payload: Value)')
    expect(block).toContain('engine_dispatch::send_frame_to_sidecar(')
    expect(block).toContain('PROGRESS_FRAME,')
    // G-95.2-5 (95.2-18): the bus frames only a progress advance, through `sidecar_progress_frame`, which builds the
    // frame with `progress_frame_payload` (pinned below).
    expect(block).toContain('sidecar_progress_frame(event, payload)')
    const code = normalizeSourceWhitespace(loadRustCode(DISPATCH_RS))
    expect(code).toContain(
      'advance.then(|| progress_frame_payload(event, payload))'
    )
  })

  test('T-B envelope: send_frame_to_sidecar writes a kind "send" frame on the channel it is given', () => {
    const body = normalizeSourceWhitespace(
      readTopLevelFnBody(
        loadRustCode('engine_dispatch.rs'),
        'send_frame_to_sidecar'
      )
    )
    expect(body).toContain('kind: "send"')
    expect(body).toContain('channel: channel.to_string()')
    expect(body).toContain('state.write_frame(&frame)')
  })

  test('T-B consumer: handlers.ts registers the listener on the registry the transport dispatches from', () => {
    const code = normalizeSourceWhitespace(
      loadTsCode('src/backend/sidecar/handlers.ts')
    )
    expect(code).toContain('const ipc = deps.services.host.ipc')
    expect(code).toContain(
      'registerSteamInstallProgressListener(ipc, () => ({ appRuntime: deps.services.appRuntime }))'
    )
  })
})

// ---- T-D / T-E: raw stdin lines ----

interface MutableFrame {
  id: string
  channel: string
  args: { payload: { progress: { percent: number; bytes: string } } }[]
}

/**
 * The i-th line of an install, derived from the golden: every key and the envelope come from it, and only the
 * values that advance (`percent`, `bytes`) change. `over` mutates the parsed frame (a one-sided rename, an envelope
 * change) before it is serialised.
 */
function lineFromGolden(
  i: number,
  over?: (frame: MutableFrame) => void
): string {
  const frame = JSON.parse(GOLDEN_TEXT) as MutableFrame
  frame.id = `wire-${i}`
  const progress = frame.args[0]?.payload.progress
  if (progress) {
    progress.percent = 25 + 10 * i
    progress.bytes = `${i} GiB`
  }
  over?.(frame)
  return `${JSON.stringify(frame)}\n`
}

/** The real listener over the real transport, with what it put on the app's progress event. */
function startListening(): { input: PassThrough; emitted: unknown[] } {
  const appName = golden().args[0]?.payload.appName ?? ''
  const events = createBackendEvents()
  const emitted: unknown[] = []
  events.on(`progressUpdate-${appName}`, (payload) => emitted.push(payload))
  const { input } = startTransport(events)
  return { input, emitted }
}

describe('raw stdin lines', () => {
  test('T-D: every advancing frame reaches progressUpdate-<app> once', async () => {
    const { input, emitted } = startListening()

    for (let i = 1; i <= 4; i++) {
      input.write(lineFromGolden(i))
      await flush()
    }
    expect(emitted).toHaveLength(4)
    input.end()
  })

  test.each([
    [
      'a one-sided channel rename',
      (frame: MutableFrame) => {
        frame.channel = `${TS_CHANNEL}Renamed`
      }
    ],
    [
      'an envelope change (the { event, payload } wrapper dropped)',
      (frame: MutableFrame) => {
        frame.args = [frame.args[0]?.payload] as unknown as MutableFrame['args']
      }
    ]
  ])('T-E: %s reaches no listener', async (_name, over) => {
    const { input, emitted } = startListening()

    input.write(lineFromGolden(1, over))
    await flush()

    expect(emitted).toHaveLength(0)
    input.end()
  })
})
