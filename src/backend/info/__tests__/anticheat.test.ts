import { gameAnticheatInfo } from '../anticheat'
import { RUST_INFO_ANTICHEAT_INFO } from 'common/types/sidecarTransport'
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/** A fake transport that records the channel and arguments and answers with `answer` or a rejection. */
function fakeDeps(answer: unknown = undefined): {
  deps: RustInvokeDeps
  calls: unknown[][]
} {
  const calls: unknown[][] = []
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    calls.push([channel, args])
    return answer instanceof Error
      ? Promise.reject(answer)
      : Promise.resolve(answer)
  }) as unknown as RustInvokeDeps['requestRustInvoke']
  return { deps: { requestRustInvoke }, calls }
}

describe('gameAnticheatInfo shim', () => {
  it('sends exactly RUST_INFO_ANTICHEAT_INFO with the namespace and resolves the answer', async () => {
    const entry = { title: 'Quail', status: 'Denied' }
    const { deps, calls } = fakeDeps(entry)
    await expect(gameAnticheatInfo(deps, 'quailns')).resolves.toEqual(entry)
    expect(calls).toEqual([
      [RUST_INFO_ANTICHEAT_INFO, [{ appNamespace: 'quailns' }]]
    ])
  })

  it('passes an undefined namespace through for Rust to answer null', async () => {
    const { deps, calls } = fakeDeps(null)
    await expect(gameAnticheatInfo(deps, undefined)).resolves.toBeNull()
    expect(calls).toEqual([
      [RUST_INFO_ANTICHEAT_INFO, [{ appNamespace: undefined }]]
    ])
  })
})

describe('the shim arguments satisfy the Rust invoke schemas', () => {
  it('accepts what each shim sends and rejects an unknown field', () => {
    expect(
      rustInvokeArgs[RUST_INFO_ANTICHEAT_INFO].safeParse([
        { appNamespace: 'quailns' }
      ]).success
    ).toBe(true)
    expect(
      rustInvokeArgs[RUST_INFO_ANTICHEAT_INFO].safeParse([{ other: 1 }]).success
    ).toBe(false)
  })
})
