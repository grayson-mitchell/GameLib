/**
 * The launch funnel transport shim (Phase 88.3, 88.3-10, D-01, D-04, D-25): `launchrust/funnel.ts`. The shape of the shim and the
 * phase that deletes it are pinned by `engineWineShimSchedule.test.ts`; this file pins the channel and the arguments that cross,
 * that the arguments pass the same zod schema the sidecar checks before the frame is written, and the narrowing of the answer.
 * (98.4-08: the Launcher member over it, and its tracer cases, went with the TS store managers.)
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import { RUST_LAUNCH_READOPTED_ANNOUNCE } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import { announceReadoptedGames } from '../funnel'

type Sent = { channel: string; args: unknown[] }

function recordingDeps(reply: unknown): {
  deps: RustInvokeDeps
  sent: Sent[]
} {
  const sent: Sent[] = []
  const deps = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      sent.push({ channel, args })
      return reply instanceof Error
        ? Promise.reject(reply)
        : Promise.resolve(reply)
    }
  } as unknown as RustInvokeDeps
  return { deps, sent }
}

describe('announceReadoptedGames', () => {
  it('sends exactly [RUST_LAUNCH_READOPTED_ANNOUNCE, []] and answers the count untouched', async () => {
    const { deps, sent } = recordingDeps(1)

    await expect(announceReadoptedGames(deps)).resolves.toBe(1)

    expect(sent).toEqual([
      { channel: RUST_LAUNCH_READOPTED_ANNOUNCE, args: [] }
    ])
    expect(RUST_LAUNCH_READOPTED_ANNOUNCE).toBe('launch_readopted_announce')
  })

  it('sends arguments that pass the schema the sidecar checks before the frame is written', () => {
    expect(
      rustInvokeArgs[RUST_LAUNCH_READOPTED_ANNOUNCE].safeParse([]).success
    ).toBe(true)
    expect(
      rustInvokeArgs[RUST_LAUNCH_READOPTED_ANNOUNCE].safeParse([{}]).success
    ).toBe(false)
  })

  it("rejects with the call's own error when the shell is not ready", async () => {
    const { deps } = recordingDeps(
      new Error('launch_readopted_announce:not-ready')
    )

    await expect(announceReadoptedGames(deps)).rejects.toThrow(
      'launch_readopted_announce:not-ready'
    )
  })
})
