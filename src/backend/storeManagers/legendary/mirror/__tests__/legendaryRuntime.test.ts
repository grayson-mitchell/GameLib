/**
 * 66.4-11 and 91.2-14: the Legendary runtime holds per-instance state, and the only state left is the read-only mirror of
 * Rust's Epic library. Two runtimes share no mirror, and the runtime is `{ mirror }` and nothing else (the TypeScript
 * library state is deleted with the manager).
 */
import { createLegendaryRuntime } from '../../legendaryRuntime'
import { LegendaryLibraryMirror } from '../LegendaryLibraryMirror'

describe('createLegendaryRuntime', () => {
  it('is exactly { mirror }, an empty mirror', () => {
    const runtime = createLegendaryRuntime()
    expect(Object.keys(runtime)).toEqual(['mirror'])
    expect(runtime.mirror).toBeInstanceOf(LegendaryLibraryMirror)
  })

  it('two runtimes share no mirror', () => {
    const a = createLegendaryRuntime()
    const b = createLegendaryRuntime()
    expect(a.mirror).not.toBe(b.mirror)
  })
})
