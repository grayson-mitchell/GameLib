/**
 * The steambridge shim and its narrower (Phase 95, 95-01): the shim sends exactly one call on its `RUST_STEAMBRIDGE_*`
 * channel and returns what Rust answered, unchanged; the narrower fails closed. The schedule test proves the one-call
 * shape; this proves the call itself, and the narrower table. 98.3-13 (2026-12-21): the install, bottle, engine-fact and
 * DRM shims and their narrowers went with the TS bridge install route; the quit wiring's hosting query is left.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as replies from '../bridgeReplies'
import * as shims from '../bridgeShims'

describe('steambridge shims (95-01)', () => {
  it('the one shim left is the hosting query', () => {
    expect(Object.keys(shims)).toEqual(['steambridgeHelperHosting'])
  })

  it('steambridgeHelperHosting sends no args and returns the reply unchanged', async () => {
    const reply = { hosting: true }
    const calls: Array<{ channel: string; args: unknown[] }> = []
    const rust = {
      requestRustInvoke: (channel: string, args: unknown[]) => {
        calls.push({ channel, args })
        return Promise.resolve(reply)
      }
    } as unknown as RustInvokeDeps
    await expect(shims.steambridgeHelperHosting(rust)).resolves.toBe(reply)
    expect(calls).toEqual([{ channel: 'steambridge_helper_hosting', args: [] }])
  })

  it('a rejection from Rust propagates unchanged', async () => {
    const err = new Error('steambridge:not-ready')
    const rust = {
      requestRustInvoke: () => Promise.reject(err)
    } as unknown as RustInvokeDeps
    await expect(shims.steambridgeHelperHosting(rust)).rejects.toBe(err)
  })
})

describe('the bridge reply narrowers (95-01)', () => {
  it('the narrower table covers every exported narrower', () => {
    expect(Object.keys(replies)).toEqual(['parseHelperHostingReply'])
  })
})

describe('parseHelperHostingReply (96-17, T-96-41)', () => {
  it('answers false only for exactly { hosting: false }', () => {
    expect(replies.parseHelperHostingReply({ hosting: false })).toBe(false)
  })

  it.each([
    ['{ hosting: true }', { hosting: true }],
    ['a falsy non-boolean', { hosting: 0 }],
    ['no hosting member', {}],
    ['null', null],
    ['undefined', undefined],
    ['an array', []],
    ['a bare false', false],
    ['a rejection', new Error('steambridge:not-ready')]
  ])('reads %s as hosting', (_label, raw) => {
    expect(replies.parseHelperHostingReply(raw)).toBe(true)
  })
})
