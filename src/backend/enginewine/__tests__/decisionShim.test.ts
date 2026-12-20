/**
 * The CrossOver bin-dir lookup shim (87-55), the last shim of `enginewine/decision.ts` (98.3-13 deleted the two engine
 * decision shims). Its shape is pinned by `engineWineShimSchedule.test.ts`; this file pins what crosses and what comes
 * back untouched.
 */
import { RUST_ENGINE_CX_RESOLVE_BIN_DIR } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { resolveCrossoverBinDir } from '../decision'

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

describe('resolveCrossoverBinDir', () => {
  it('sends the hinted wine binaries as one object and resolves the reply untouched', async () => {
    const deps = fakeTransport('/Applications/CrossOver.app/bin')
    const request = { hintWineBins: ['/cx/bin/wine'] }
    await expect(resolveCrossoverBinDir(deps, request)).resolves.toBe(
      '/Applications/CrossOver.app/bin'
    )
    expect(deps.calls).toEqual([[RUST_ENGINE_CX_RESOLVE_BIN_DIR, [request]]])
  })

  it('resolves null for "not installed" without interpreting it', async () => {
    await expect(
      resolveCrossoverBinDir(fakeTransport(null), {})
    ).resolves.toBeNull()
  })
})
