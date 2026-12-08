/**
 * The steambridge shims and narrowers (Phase 95, 95-01): each shim sends exactly one call on its `RUST_STEAMBRIDGE_*`
 * channel with the args its parameters build and returns what Rust answered, unchanged; each narrower fails closed. The
 * schedule test proves the one-call shape; this proves the call itself, and the narrower table.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as logger from 'backend/logger'
import * as replies from '../bridgeReplies'
import * as shims from '../bridgeShims'

function rustReturning(reply: unknown) {
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const rust = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      calls.push({ channel, args })
      return Promise.resolve(reply)
    }
  } as unknown as RustInvokeDeps
  return { rust, calls }
}

/** Each shim: how it is called, and the one `[channel, args]` it must send. */
const CASES: ReadonlyArray<{
  name: keyof typeof shims
  call: (rust: RustInvokeDeps) => Promise<unknown>
  channel: string
  args: unknown[]
}> = [
  {
    name: 'steambridgeResolveLaunchExe',
    call: (rust) =>
      shims.steambridgeResolveLaunchExe(rust, {
        appId: '200510',
        offline: true
      }),
    channel: 'steambridge_resolve_launch_exe',
    args: [{ appId: '200510', offline: true }]
  }
]

describe('steambridge shims (95-01)', () => {
  it('the case table covers every exported shim', () => {
    expect(CASES.map((c) => c.name).sort()).toEqual(Object.keys(shims).sort())
  })

  for (const c of CASES) {
    it(`${c.name} sends its args on ${c.channel} and returns the reply unchanged`, async () => {
      const reply = { marker: c.name }
      const { rust, calls } = rustReturning(reply)
      await expect(c.call(rust)).resolves.toBe(reply)
      expect(calls).toEqual([{ channel: c.channel, args: c.args }])
    })
  }

  it('a rejection from Rust propagates unchanged', async () => {
    const err = new Error('steambridge:not-ready')
    const rust = {
      requestRustInvoke: () => Promise.reject(err)
    } as unknown as RustInvokeDeps
    for (const c of CASES) {
      await expect(c.call(rust)).rejects.toBe(err)
    }
  })
})

describe('parseResolveLaunchExeReply (95-01)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  it('the narrower table covers every exported narrower', () => {
    expect(Object.keys(replies)).toEqual(['parseResolveLaunchExeReply'])
  })

  it('reads the executable path out of { exe }, dropping unknown members, with no warning', () => {
    expect(
      replies.parseResolveLaunchExeReply({ exe: '/b/steamapps/common/G/g.exe' })
    ).toBe('/b/steamapps/common/G/g.exe')
    expect(
      replies.parseResolveLaunchExeReply({ exe: '/g.exe', extra: 1 })
    ).toBe('/g.exe')
    expect(warn).not.toHaveBeenCalled()
  })

  it.each([
    ['{ exe: null }', { exe: null }],
    ['an empty exe', { exe: '' }],
    ['a non-string exe', { exe: 7 }],
    ['no exe member', {}],
    ['an array', ['/g.exe']],
    ['a bare string', '/g.exe'],
    ['null', null],
    ['undefined', undefined],
    ['a rejection', new Error('steambridge:not-ready')]
  ])('fails closed to undefined with one warning on %s', (_label, raw) => {
    expect(replies.parseResolveLaunchExeReply(raw)).toBeUndefined()
    expect(warn).toHaveBeenCalledTimes(1)
  })
})
