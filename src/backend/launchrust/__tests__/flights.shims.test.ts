/**
 * The launch single-flight's surviving shim (Phase 88.3, 88.3-18, D-04, SC4): `launchrust/flights.ts`'s `launchFlightEnd`. The
 * shape of the shim and the phase that deletes it are pinned by `engineWineShimSchedule.test.ts`; this file pins the channel and
 * the argument that crosses (it passes the same zod schema the sidecar checks before the frame is written). 90.2-25 deleted the
 * `begin` and `wait` shims and the `createRustLaunchFlights` glue with their last callers, and their tests with them: the table's
 * semantics are Rust's own tests (`gamelib-launch`).
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import { RUST_LAUNCH_FLIGHT_END } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import { launchFlightEnd } from '../flights'

type Sent = { channel: string; args: unknown[] }

function recordingDeps(reply: unknown): { deps: RustInvokeDeps; sent: Sent[] } {
  const sent: Sent[] = []
  const recording = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      sent.push({ channel, args })
      return reply instanceof Error
        ? Promise.reject(reply)
        : Promise.resolve(reply)
    }
  } as unknown as RustInvokeDeps
  return { deps: recording, sent }
}

describe('the flight end shim', () => {
  it('launchFlightEnd sends exactly [RUST_LAUNCH_FLIGHT_END, [flight]] and answers untouched', async () => {
    const { deps: d, sent } = recordingDeps(true)
    const flight = { flightId: 'ab', result: false }
    await expect(launchFlightEnd(d, flight)).resolves.toBe(true)
    expect(sent).toEqual([{ channel: RUST_LAUNCH_FLIGHT_END, args: [flight] }])
    expect(RUST_LAUNCH_FLIGHT_END).toBe('launch_flight_end')
  })

  it('sends an argument that passes the schema the sidecar checks before the frame is written', () => {
    expect(
      rustInvokeArgs[RUST_LAUNCH_FLIGHT_END].safeParse([
        { flightId: 'ab', result: { rejected: true } }
      ]).success
    ).toBe(true)
    expect(rustInvokeArgs[RUST_LAUNCH_FLIGHT_END].safeParse([{}]).success).toBe(
      false
    )
  })

  it("rejects with the call's own error when it could not be made", async () => {
    const { deps: d } = recordingDeps(new Error('launch_flight_end:not-ready'))
    await expect(
      launchFlightEnd(d, { flightId: 'ab', result: null })
    ).rejects.toThrow('launch_flight_end:not-ready')
  })
})
