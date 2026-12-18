/**
 * Transport-shape test for the sidecar→Rust `rustInvoke` request/response channel
 * (Phase 28 Plan 01 — Task 2/3).
 *
 * Proves the TypeScript-side framing only: `requestRustInvoke()` emits a well-formed
 * `rustInvoke` frame, correlates a synthetic Rust-written response by `id`, times out on
 * silence, and refuses non-allowlisted channels without emitting a frame. There is no real
 * Rust process in Jest — every "Rust response" here is a synthetic line written directly
 * into the input `PassThrough`, simulating what `src-tauri/src/main.rs`'s reader thread
 * would write back (plan 28-02's job).
 *
 * Follows `bootstrap.test.ts`'s real-stream convention: `stream.PassThrough` pairs, no
 * mocking of `node:fs`/`electron`, `collectLines()`/`flush()` helpers copied verbatim.
 *
 * `backend/online_monitor` is mocked for the same reason `bootstrap.test.ts` mocks it
 * (fix/steam-native-install-stability, 33-05 live-gate gap): `init` now calls the real
 * `initOnlineMonitor()`, which reads `net.isOnline()` from `electron` -- absent on this file's
 * default Jest automock (`src/backend/__mocks__/electron.ts`). See `bootstrap.test.ts`'s
 * header for the full rationale; `onlineMonitorWiring.test.ts` is the dedicated suite that
 * exercises the real, unmocked wiring.
 */

import { defined } from 'backend/testUtils/indexed'
import { PassThrough } from 'node:stream'
import { bootFresh } from './helpers/sidecarHarness'

// On a macOS host the boot's Rosetta probe runs through the scripted context runner (66.2-11);
// answer it as installed so the boot emits no Rosetta dialog frame into the frames under test.
// The boot's steamcm_configure is left unanswered, so the boot restore that waits on it never
// emits a frame into those either.
const BOOT_OPTS = {
  answerSteamCmConfigure: false,
  context: {
    script: [
      {
        cmd: 'arch',
        argv: ['-x86_64', '/usr/sbin/sysctl', 'sysctl.proc_translated'],
        result: { stdout: 'sysctl.proc_translated: 1' },
        repeat: true
      }
    ]
  }
}
import {
  RUST_KEYRING_GET,
  RUST_MAIN_WINDOW_HIDE,
  RUST_SAFETY_CHECK_REMOVAL,
  RUST_SAFETY_REMOVE_TREE,
  type RustInvokeChannel
} from 'common/types/sidecarTransport'

/** Buffers newline-delimited output from a PassThrough into discrete lines. */
function collectLines(stream: PassThrough): string[] {
  const lines: string[] = []
  let buffer = ''
  stream.on('data', (chunk: Buffer | string) => {
    buffer += chunk.toString()
    let newlineIndex = buffer.indexOf('\n')
    while (newlineIndex !== -1) {
      lines.push(buffer.slice(0, newlineIndex))
      buffer = buffer.slice(newlineIndex + 1)
      newlineIndex = buffer.indexOf('\n')
    }
  })
  return lines
}

/**
 * The boot's own `steamlib_snapshot` pull (89-15, D-13), `legendary_library_snapshot` pull (91.1-17, D-23) and
 * `gog_library_snapshot` pull (92.1-06, D-14) and `nile_library_snapshot` pull (92.3-07, D-14): rustInvoke
 * frames the boot writes by itself, not ones the test sent, so the frames counted below leave them out.
 */
const isBootPull = (line: string): boolean =>
  line.includes('"channel":"steamlib_snapshot"') ||
  line.includes('"channel":"legendary_library_snapshot"') ||
  line.includes('"channel":"gog_library_snapshot"') ||
  line.includes('"channel":"nile_library_snapshot"')

/** Waits a couple of microtask/macrotask turns for async invoke handlers to resolve. */
async function flush(): Promise<void> {
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
}

describe('sidecar->Rust rustInvoke channel (transport shape, Rust side stubbed)', () => {
  afterEach(() => {
    jest.useRealTimers()
  })

  // Behavior 1: requestRustInvoke() writes exactly one well-formed rustInvoke frame.
  it('writes a single well-formed rustInvoke frame for an allowlisted channel', async () => {
    const { input, output, services } = bootFresh(BOOT_OPTS)
    const lines = collectLines(output)
    const { requestRustInvoke } = services.host

    const promise = requestRustInvoke(RUST_KEYRING_GET, [])
    await flush()

    const rustInvokeLines = lines.filter(
      (line) => line.includes('"kind":"rustInvoke"') && !isBootPull(line)
    )
    expect(rustInvokeLines).toHaveLength(1)
    const parsed = JSON.parse(defined(rustInvokeLines[0], 'rustInvoke line'))
    expect(parsed.kind).toBe('rustInvoke')
    expect(parsed.channel).toBe('keyring_get')
    expect(Array.isArray(parsed.args)).toBe(true)
    expect(typeof parsed.id).toBe('string')
    expect(parsed.id.length).toBeGreaterThan(0)

    // Settle the pending promise so no timer/rejection leaks past this test.
    input.write(
      `${JSON.stringify({ id: parsed.id, ok: true, result: null })}\n`
    )
    await expect(promise).resolves.toBeNull()
  })

  // Behavior 2: a synthetic {ok:true} response resolves the returned Promise.
  it('resolves the returned Promise when a matching {ok:true} response arrives', async () => {
    const { input, output, services } = bootFresh(BOOT_OPTS)
    const lines = collectLines(output)
    const { requestRustInvoke } = services.host

    const promise = requestRustInvoke(RUST_KEYRING_GET, [])
    await flush()

    const rustInvokeLine = lines.find((line) =>
      line.includes('"kind":"rustInvoke"')
    )
    const { id } = JSON.parse(rustInvokeLine as string)

    input.write(`${JSON.stringify({ id, ok: true, result: 'hunter2' })}\n`)

    await expect(promise).resolves.toBe('hunter2')
  })

  // Behavior 3: a synthetic {ok:false} response rejects the returned Promise.
  it('rejects the returned Promise when a matching {ok:false} response arrives', async () => {
    const { input, output, services } = bootFresh(BOOT_OPTS)
    const lines = collectLines(output)
    const { requestRustInvoke } = services.host

    const promise = requestRustInvoke(RUST_KEYRING_GET, [])
    await flush()

    const rustInvokeLine = lines.find((line) =>
      line.includes('"kind":"rustInvoke"')
    )
    const { id } = JSON.parse(rustInvokeLine as string)

    input.write(
      `${JSON.stringify({ id, ok: false, error: 'keyring:unavailable' })}\n`
    )

    await expect(promise).rejects.toThrow('keyring:unavailable')
  })

  // Behavior 4: a response frame whose id matches nothing outstanding is dropped silently,
  // and is NOT routed to an invoke/send handler.
  it('drops an unmatched response id without throwing and without dispatching it', async () => {
    const { input, output } = bootFresh(BOOT_OPTS)
    const lines = collectLines(output)

    expect(() => {
      input.write(
        `${JSON.stringify({ id: 'no-such-pending-id', ok: true, result: 'ignored' })}\n`
      )
    }).not.toThrow()

    await flush()

    // No response frame should have been echoed back for the unmatched id, and nothing
    // should have crashed the sidecar (no thrown exception reaching this test).
    const echoed = lines.find((line) => line.includes('no-such-pending-id'))
    expect(echoed).toBeUndefined()
  })

  // Behavior 5: normal inbound 'invoke' direction still round-trips after the rustInvoke changes.
  it('still round-trips an ordinary inbound invoke frame (no regression)', async () => {
    const { input, output } = bootFresh(BOOT_OPTS)
    const lines = collectLines(output)

    input.write(
      `${JSON.stringify({ id: 'health-check-1', kind: 'invoke', channel: 'health', args: [] })}\n`
    )
    await flush()

    const responseLine = lines.find((line) =>
      line.includes('"id":"health-check-1"')
    )
    expect(responseLine).toBeDefined()
    expect(JSON.parse(responseLine as string)).toEqual({
      id: 'health-check-1',
      ok: true,
      result: 'ok'
    })
  })

  // Behavior 6 (T-28-03b direction guard): an inbound frame with kind: 'rustInvoke' sent FROM
  // the shell INTO the sidecar must be rejected, not dispatched to any handler.
  it('rejects an inbound rustInvoke frame from the shell (direction guard)', async () => {
    const { input, output } = bootFresh(BOOT_OPTS)
    const lines = collectLines(output)

    input.write(
      `${JSON.stringify({
        id: 'malicious-rustinvoke-1',
        kind: 'rustInvoke',
        channel: 'keyring_get',
        args: []
      })}\n`
    )
    await flush()

    const echoed = lines.find((line) => line.includes('malicious-rustinvoke-1'))
    expect(echoed).toBeUndefined()
  })

  // Behavior 7 (T-28-03 allowlist): a channel not in RUST_INVOKE_CHANNELS rejects immediately
  // and writes NO frame to the output stream.
  it('rejects a non-allowlisted channel immediately without emitting a frame', async () => {
    const { output, services } = bootFresh(BOOT_OPTS)
    const lines = collectLines(output)
    const { requestRustInvoke } = services.host

    await expect(
      requestRustInvoke('rm -rf /' as RustInvokeChannel, [])
    ).rejects.toThrow()

    await flush()

    const rustInvokeLines = lines.filter(
      (line) => line.includes('"kind":"rustInvoke"') && !isBootPull(line)
    )
    expect(rustInvokeLines).toHaveLength(0)
  })

  // Behavior 8: an unanswered requestRustInvoke rejects after the 60s timeout.
  it('rejects with a timeout message after 60s when unanswered', async () => {
    jest.useFakeTimers()
    const { services } = bootFresh(BOOT_OPTS)
    const { requestRustInvoke } = services.host

    const promise = requestRustInvoke(RUST_KEYRING_GET, [])
    const assertion = expect(promise).rejects.toThrow('timed out')

    jest.advanceTimersByTime(60_000)

    await assertion
  })

  // Behavior 9 (34.4.1 gap cycle 2 plan 26, F-9 observability half): the generic RPC timeout
  // message NAMES the channel that timed out, so a keyring_get stall is distinguishable from a
  // cookie/dialog arm's stall from the log line alone -- proven for two distinct channels (not
  // just keyring_get) so a future regression that hardcodes one channel's name into the message
  // text, or drops the interpolation entirely, is caught either way.
  it('names the timed-out channel in the rejection message, distinguishing keyring_get from another channel', async () => {
    jest.useFakeTimers()
    const { services } = bootFresh(BOOT_OPTS)
    const { requestRustInvoke } = services.host

    const keyringPromise = requestRustInvoke(RUST_KEYRING_GET, [])
    const keyringAssertion = expect(keyringPromise).rejects.toThrow(
      'rustInvoke timed out after 60000ms: keyring_get'
    )
    // 98-13: the second channel was `clipboard_read_text` until that channel left the wire; any live bounded one proves the same.
    const hidePromise = requestRustInvoke(RUST_MAIN_WINDOW_HIDE, [])
    const hideAssertion = expect(hidePromise).rejects.toThrow(
      'rustInvoke timed out after 60000ms: main_window_hide'
    )

    jest.advanceTimersByTime(60_000)

    await keyringAssertion
    await hideAssertion
  })

  // Phase 82 WR-03: a long guarded delete must not be cut off at 60 s and reported failed while
  // Rust keeps deleting. The read-only check keeps the bound.
  it('leaves safety_remove_tree unbounded while safety_check_removal still times out at 60s', async () => {
    jest.useFakeTimers()
    const { services } = bootFresh(BOOT_OPTS)
    const { requestRustInvoke } = services.host
    const body = {
      targets: [
        {
          id: 'a',
          path: '/g/a',
          kind: 'game-install' as const,
          trustRoot: '/g'
        }
      ],
      knownInstalls: null,
      protectedRoots: ['/home']
    }
    const request: [typeof body] = [body]

    let removeSettled = false
    const remove = requestRustInvoke(RUST_SAFETY_REMOVE_TREE, request)
    remove.then(
      () => (removeSettled = true),
      () => (removeSettled = true)
    )
    const check = requestRustInvoke(RUST_SAFETY_CHECK_REMOVAL, request)
    const checkAssertion = expect(check).rejects.toThrow(
      'rustInvoke timed out after 60000ms: safety_check_removal'
    )

    jest.advanceTimersByTime(60_000)

    await checkAssertion
    expect(removeSettled).toBe(false)
  })
})
