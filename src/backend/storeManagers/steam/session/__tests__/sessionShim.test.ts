/**
 * `createSteamSessionShim` (Phase 90, 90-16, P-01): the surviving TS face of the Steam session. Each case drives the
 * shim over a scripted `rustInvoke` (no module mock): the call it sends and the lease table it keeps are what is
 * asserted. The session policy itself (token, logon, verdict, fences) is Rust's and is not under test here.
 */
import * as logger from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { createTestStores } from 'backend/testUtils/testServices'
import { createSteamSessionShim } from '../sessionShim'

type Call = { channel: string; args: unknown[] }

/**
 * A rustInvoke that answers per channel from `replies` and records every call. A function reply may throw or reject;
 * `script` swaps the replies between steps of a replay.
 */
function scripted(initial: Record<string, unknown>) {
  let replies = initial
  const calls: Call[] = []
  const rustInvoke = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      calls.push({ channel, args })
      const reply = replies[channel]
      try {
        return Promise.resolve(
          typeof reply === 'function'
            ? (reply as (a: unknown[]) => unknown)(args)
            : reply
        )
      } catch (err) {
        return Promise.reject(
          err instanceof Error ? err : new Error(String(err))
        )
      }
    }
  } as unknown as RustInvokeDeps
  const sent = (channel: string): Call[] =>
    calls.filter((c) => c.channel === channel)
  const script = (next: Record<string, unknown>): void => {
    replies = next
  }
  return { rustInvoke, calls, sent, script }
}

const STEAM_ID = '76561190000000001'
const grant = (leaseId: number, steamId = STEAM_ID) => ({
  ok: true,
  leaseId,
  steamId,
  licenses: [{ package_id: 10 }]
})

function makeShim(replies: Parameters<typeof scripted>[0]) {
  const s = scripted(replies)
  const stores = createTestStores()
  const shim = createSteamSessionShim({ rustInvoke: s.rustInvoke, stores })
  return { ...s, shim, stores }
}

beforeEach(() => {
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logDebug').mockImplementation(() => undefined)
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('createSteamSessionShim.acquireAuthenticated', () => {
  it('makes one steamsvc_session_acquire call and returns a client bound to the reply lease', async () => {
    const { shim, calls } = makeShim({
      steamsvc_session_acquire: grant(7)
    })
    const lease = await shim.acquireAuthenticated({
      reason: 'user-install',
      appName: 'appX'
    })
    expect(calls).toEqual([
      {
        channel: 'steamsvc_session_acquire',
        args: [{ reason: 'user-install', appName: 'appX' }]
      }
    ])
    if (!lease.ok) throw new Error('expected a lease')
    expect(lease.client.steamID?.getSteamID64()).toBe(STEAM_ID)
    expect(lease.client.licenses).toEqual([{ package_id: 10 }])
  })

  it('sends no token: the call carries the reason and appName only', async () => {
    const { shim, calls } = makeShim({ steamsvc_session_acquire: grant(7) })
    await shim.acquireAuthenticated({ reason: 'login' })
    expect(JSON.stringify(calls)).not.toMatch(/token/i)
  })

  it('an unreadable licence list stays null (unknown, never "owns nothing")', async () => {
    const { shim } = makeShim({
      steamsvc_session_acquire: { ...grant(7), licenses: null }
    })
    const lease = await shim.acquireAuthenticated({ reason: 'user-install' })
    if (!lease.ok) throw new Error('expected a lease')
    expect(lease.client.licenses).toBeNull()
  })

  it('a refusal returns its reason and holds no lease', async () => {
    const { shim, sent } = makeShim({
      steamsvc_session_acquire: { ok: false, refusal: 'token-absent' }
    })
    await expect(
      shim.acquireAuthenticated({ reason: 'user-refresh' })
    ).resolves.toEqual({ ok: false, reason: 'token-absent' })
    expect(sent('steamcm_session_release')).toEqual([])
  })

  it('a refusal with no refusal field is client-not-ready', async () => {
    const { shim } = makeShim({ steamsvc_session_acquire: { ok: false } })
    await expect(
      shim.acquireAuthenticated({ reason: 'user-refresh' })
    ).resolves.toEqual({ ok: false, reason: 'client-not-ready' })
  })

  it('a logon-rejected refusal is returned as logon-rejected, whatever failure Rust names beside it, and holds no lease', async () => {
    const { shim } = makeShim({
      steamsvc_session_acquire: {
        ok: false,
        refusal: 'logon-rejected',
        logonFailure: { kind: 'AccessDenied', eresult: 15 }
      }
    })
    await expect(
      shim.acquireAuthenticated({ reason: 'user-refresh' })
    ).resolves.toEqual({ ok: false, reason: 'logon-rejected' })
  })

  it('a rejected transport call is client-not-ready, logged by error name only', async () => {
    const warn = jest.spyOn(logger, 'logWarning')
    const { shim } = makeShim({
      steamsvc_session_acquire: () => {
        throw new TypeError('secret detail that must not be logged')
      }
    })
    await expect(
      shim.acquireAuthenticated({ reason: 'user-install' })
    ).resolves.toEqual({ ok: false, reason: 'client-not-ready' })
    const logged = JSON.stringify(warn.mock.calls)
    expect(logged).toContain('TypeError')
    expect(logged).not.toContain('secret detail')
  })

  it('a malformed ok reply is client-not-ready and holds no lease', async () => {
    const { shim } = makeShim({
      steamsvc_session_acquire: { ok: true, leaseId: 'one' }
    })
    await expect(
      shim.acquireAuthenticated({ reason: 'user-install' })
    ).resolves.toEqual({ ok: false, reason: 'client-not-ready' })
  })

  it('release sends one steamcm_session_release even when called twice, and drops the lease', async () => {
    const { shim, sent } = makeShim({
      steamsvc_session_acquire: grant(7),
      steamcm_session_release: { ok: true }
    })
    const lease = await shim.acquireAuthenticated({ reason: 'user-install' })
    if (!lease.ok) throw new Error('expected a lease')
    lease.release()
    lease.release()
    expect(sent('steamcm_session_release')).toEqual([
      { channel: 'steamcm_session_release', args: [{ leaseId: 7 }] }
    ])
  })

  it('a failed release is a warning by error name, not a throw', async () => {
    const warn = jest.spyOn(logger, 'logWarning')
    const { shim } = makeShim({
      steamsvc_session_acquire: grant(7),
      steamcm_session_release: () => {
        throw new RangeError('lease detail')
      }
    })
    const lease = await shim.acquireAuthenticated({ reason: 'user-install' })
    if (!lease.ok) throw new Error('expected a lease')
    lease.release()
    await new Promise((resolve) => setImmediate(resolve))
    const logged = JSON.stringify(warn.mock.calls)
    expect(logged).toContain('RangeError')
    expect(logged).not.toContain('lease detail')
  })
})

describe('createSteamSessionShim config mirror reads and probe', () => {
  it('isLoggedIn reads the config mirror synchronously', () => {
    const { shim, stores } = makeShim({})
    stores.steam.configStore.delete('isLoggedIn')
    expect(shim.isLoggedIn()).toBe(false)
    stores.steam.configStore.set('isLoggedIn', true)
    expect(shim.isLoggedIn()).toBe(true)
    stores.steam.configStore.delete('isLoggedIn')
  })

  it('probeCredentialPresence is the one steamsvc_probe_credential answer, anything else unknown', async () => {
    for (const answer of ['healthy', 'expired', 'unknown']) {
      const { shim, calls } = makeShim({ steamsvc_probe_credential: answer })
      await expect(shim.probeCredentialPresence()).resolves.toBe(answer)
      expect(calls).toEqual([
        { channel: 'steamsvc_probe_credential', args: [] }
      ])
    }
    const { shim } = makeShim({ steamsvc_probe_credential: 'garbage' })
    await expect(shim.probeCredentialPresence()).resolves.toBe('unknown')
  })
})

describe('createSteamSessionShim teardown', () => {
  it('dropLeases forgets every lease and sends nothing', async () => {
    const { shim, sent } = makeShim({ steamsvc_session_acquire: grant(1) })
    await shim.acquireAuthenticated({ reason: 'user-install' })
    shim.dropLeases()
    expect(sent('steamcm_session_release')).toEqual([])
  })

  it('releaseForShutdown drops the leases with no IPC', async () => {
    const { shim, calls } = makeShim({ steamsvc_session_acquire: grant(1) })
    await shim.acquireAuthenticated({ reason: 'user-install' })
    const before = calls.length
    await expect(shim.releaseForShutdown()).resolves.toBeUndefined()
    expect(calls).toHaveLength(before)
  })
})
