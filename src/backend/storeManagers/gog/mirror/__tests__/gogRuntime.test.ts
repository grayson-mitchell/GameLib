/**
 * 66.4-10 and 92.1-16: the GOG runtime holds per-instance state, and the only state left is the read-only mirror of
 * Rust's GOG library. Two runtimes share no mirror, and the runtime is `{ mirror }` and nothing else (the library maps,
 * presence keep-alive, resume baselines and credential cache are deleted with the TypeScript manager). Construction
 * takes nothing and arms no timer.
 */
import { createGogRuntime } from '../../gogRuntime'
import { GogLibraryMirror } from '../GogLibraryMirror'

describe('createGogRuntime', () => {
  it('is exactly { mirror }, an empty mirror', () => {
    const runtime = createGogRuntime()
    expect(Object.keys(runtime)).toEqual(['mirror'])
    expect(runtime.mirror).toBeInstanceOf(GogLibraryMirror)
    expect(runtime.mirror.games()).toEqual([])
  })

  it('two runtimes share no mirror', () => {
    const a = createGogRuntime()
    const b = createGogRuntime()
    expect(a.mirror).not.toBe(b.mirror)
  })
})
