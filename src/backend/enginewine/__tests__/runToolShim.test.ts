/**
 * The tool-run shims (Phase 87, 87-55, D-03, Pitfall 10): each is one typed call carrying exactly what the caller
 * resolved. The shape of both is pinned by `engineWineShimSchedule.test.ts`; this file pins what crosses and what comes
 * back untouched.
 */
import { RUST_ENGINE_CANCEL } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { cancelRunTool } from '../runTool'

function fakeTransport(answer: unknown): RustInvokeDeps & {
  calls: Array<[string, unknown[]]>
} {
  const calls: Array<[string, unknown[]]> = []
  return {
    calls,
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      calls.push([channel, args])
      return Promise.resolve(answer)
    }) as unknown as RustInvokeDeps['requestRustInvoke']
  }
}

describe('cancelRunTool', () => {
  it('sends the cancel id as one object and resolves whether a run was in flight', async () => {
    const deps = fakeTransport(true)
    await expect(cancelRunTool(deps, 'rt-1')).resolves.toBe(true)
    expect(deps.calls).toEqual([[RUST_ENGINE_CANCEL, [{ cancelId: 'rt-1' }]]])
  })
})
