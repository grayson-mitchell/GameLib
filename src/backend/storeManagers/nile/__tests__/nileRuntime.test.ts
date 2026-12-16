/**
 * The Nile runtime holds per-instance state: the empty library mirror (92.3-07). Two runtimes share nothing. The login-data
 * single-flight this file once tested went with the TypeScript nile manager (92.3-18).
 */
import { createNileRuntime } from '../nileRuntime'

describe('createNileRuntime mirror (92.3-07)', () => {
  it('builds an empty library mirror per runtime, sharing nothing', () => {
    const a = createNileRuntime()
    const b = createNileRuntime()
    expect(a.mirror.rev()).toBe(-1)
    expect(a.mirror.games()).toEqual([])
    expect(a.mirror).not.toBe(b.mirror)
  })

  it('exposes the mirror and nothing else', () => {
    expect(Object.keys(createNileRuntime())).toEqual(['mirror'])
  })
})
