/**
 * `createSteamSessionShim` (Phase 90, 90-16, P-01): the surviving TS face of the Steam session. Each case drives the
 * shim over a scripted `rustInvoke` (no module mock): the call it sends and the lease table it keeps are what is
 * asserted. The session policy itself (token, logon, verdict, fences) is Rust's and is not under test here.
 */
import * as logger from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { createTestStores } from 'backend/testUtils/testServices'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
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
    expect(shim.getClient()).toBeNull()
    expect(shim.getLogonFailure()).toBeNull()
    expect(sent('steamcm_session_release')).toEqual([])
  })

  it('a refusal with no refusal field is client-not-ready', async () => {
    const { shim } = makeShim({ steamsvc_session_acquire: { ok: false } })
    await expect(
      shim.acquireAuthenticated({ reason: 'user-refresh' })
    ).resolves.toEqual({ ok: false, reason: 'client-not-ready' })
  })

  it('a logon-rejected refusal is remembered as the logon failure, and the next acquire clears it', async () => {
    let next: unknown = {
      ok: false,
      refusal: 'logon-rejected',
      logonFailure: { kind: 'AccessDenied', eresult: 15 }
    }
    const { shim } = makeShim({ steamsvc_session_acquire: () => next })
    await shim.acquireAuthenticated({ reason: 'user-refresh' })
    expect(shim.getLogonFailure()).toEqual({
      message: 'AccessDenied',
      eresult: 15
    })
    next = grant(1)
    await shim.acquireAuthenticated({ reason: 'user-refresh' })
    expect(shim.getLogonFailure()).toBeNull()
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
    expect(shim.getClient()).toBeNull()
  })

  it('release sends one steamcm_session_release even when called twice, and drops the lease', async () => {
    const { shim, sent } = makeShim({
      steamsvc_session_acquire: grant(7),
      steamcm_session_release: { ok: true }
    })
    const lease = await shim.acquireAuthenticated({ reason: 'user-install' })
    if (!lease.ok) throw new Error('expected a lease')
    expect(shim.getClient()).not.toBeNull()
    lease.release()
    lease.release()
    expect(sent('steamcm_session_release')).toEqual([
      { channel: 'steamcm_session_release', args: [{ leaseId: 7 }] }
    ])
    expect(shim.getClient()).toBeNull()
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

describe('createSteamSessionShim.acquireOpenAuthenticated', () => {
  it('is null when Rust holds no open session, and holds no lease', async () => {
    const { shim, calls } = makeShim({
      steamsvc_session_acquire_open: { ok: false }
    })
    await expect(shim.acquireOpenAuthenticated('prescreen')).resolves.toBeNull()
    expect(calls).toEqual([
      {
        channel: 'steamsvc_session_acquire_open',
        args: [{ reason: 'prescreen' }]
      }
    ])
    expect(shim.getClient()).toBeNull()
  })

  it('reuses an open session: a lease-bound client, the reuse line, and one release', async () => {
    const info = jest.spyOn(logger, 'logInfo')
    const { shim, sent } = makeShim({
      steamsvc_session_acquire_open: grant(3),
      steamcm_session_release: { ok: true }
    })
    const lease = await shim.acquireOpenAuthenticated('user-install')
    if (!lease) throw new Error('expected a lease')
    expect(lease.client.steamID?.getSteamID64()).toBe(STEAM_ID)
    expect(info.mock.calls.map((c) => c[0])).toContain(
      '[Steam] CM session reused mode=authenticated reason=user-install'
    )
    lease.release()
    lease.release()
    expect(sent('steamcm_session_release')).toHaveLength(1)
  })

  it('is null when the transport rejects', async () => {
    const { shim } = makeShim({
      steamsvc_session_acquire_open: () => {
        throw new Error('down')
      }
    })
    await expect(shim.acquireOpenAuthenticated('prescreen')).resolves.toBeNull()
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

  it('getPersistedSteamId64 is the numeric userData.steamId, else undefined', () => {
    const { shim, stores } = makeShim({})
    stores.steam.configStore.delete('userData')
    expect(shim.getPersistedSteamId64()).toBeUndefined()
    stores.steam.configStore.set('userData', {
      username: 'u',
      steamId: STEAM_ID
    })
    expect(shim.getPersistedSteamId64()).toBe(STEAM_ID)
    stores.steam.configStore.set('userData', {
      username: 'u',
      steamId: 'not-a-number'
    })
    expect(shim.getPersistedSteamId64()).toBeUndefined()
    stores.steam.configStore.delete('userData')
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
    expect(shim.getClient()).not.toBeNull()
    shim.dropLeases()
    expect(shim.getClient()).toBeNull()
    expect(sent('steamcm_session_release')).toEqual([])
  })

  it('releaseForShutdown drops the leases with no IPC', async () => {
    const { shim, calls } = makeShim({ steamsvc_session_acquire: grant(1) })
    await shim.acquireAuthenticated({ reason: 'user-install' })
    const before = calls.length
    await expect(shim.releaseForShutdown()).resolves.toBeUndefined()
    expect(calls).toHaveLength(before)
    expect(shim.getClient()).toBeNull()
  })
})

// The two lease-table golden cases (79 C1/CR-01), recorded against the TypeScript SteamUser. The shim answers an
// acquire from one steamsvc call, so each recorded acquire (steamcm_session_acquire + steamcm_licenses) is replayed as
// the one steamsvc_session_acquire reply that carries both; every other leg is replayed unchanged.
const GOLDEN_DIR = join(
  __dirname,
  '../../../../../../src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/session'
)

type GoldenLeg = {
  channel: string
  args: unknown[]
  reply: Record<string, unknown> & { result?: unknown }
}
type GoldenStep = {
  op: string
  input: { reason?: string; lease?: number; apps?: number[] }
  result: Record<string, unknown>
  rust: GoldenLeg[]
}

const golden = (name: string): GoldenStep[] =>
  (
    JSON.parse(readFileSync(join(GOLDEN_DIR, `${name}.json`), 'utf-8')) as {
      steps: GoldenStep[]
    }
  ).steps

describe('createSteamSessionShim replays the lease-table goldens', () => {
  async function replay(name: string): Promise<void> {
    const { shim, calls, script } = makeShim({})
    const releases = new Map<number, () => void>()
    let lastLeaseId = 0
    let lastLive: ReturnType<typeof shim.getClient> = null
    for (const step of golden(name)) {
      const before = calls.length
      if (step.op === 'acquireAuthenticated') {
        const acquire = step.rust.find(
          (l) => l.channel === 'steamcm_session_acquire'
        )
        const licences = step.rust.find((l) => l.channel === 'steamcm_licenses')
        if (!acquire || !licences) throw new Error('golden step lacks a leg')
        script({
          steamsvc_session_acquire: {
            ok: true,
            leaseId: acquire.reply.leaseId,
            steamId: acquire.reply.steamId,
            licenses: licences.reply.result
          },
          steamcm_session_release: { ok: true }
        })
        const lease = await shim.acquireAuthenticated({
          reason: step.input.reason as 'user-install'
        })
        if (!lease.ok) throw new Error('expected a lease')
        expect(calls.slice(before)).toEqual([
          {
            channel: 'steamsvc_session_acquire',
            args: [{ reason: step.input.reason }]
          }
        ])
        expect({
          ok: true,
          steamId: lease.client.steamID?.getSteamID64(),
          licenses: lease.client.licenses
        }).toEqual(step.result)
        lastLeaseId = acquire.reply.leaseId as number
        releases.set(lastLeaseId, lease.release)
        lastLive = shim.getClient()
      } else if (step.op === 'getClient') {
        const held = shim.getClient()
        const got = held
          ? {
              held: true,
              steamId: held.steamID?.getSteamID64(),
              licenses: held.licenses
            }
          : { held: false }
        expect(got).toEqual(step.result)
        expect(step.rust).toEqual([])
      } else if (step.op === 'liveClient.getProductInfo') {
        const leg = step.rust[0]
        if (!leg) throw new Error('golden step lacks a leg')
        script({ steamcm_product_info: leg.reply })
        const live = shim.getClient()
        if (!live) throw new Error('expected a live client')
        await live.getProductInfo(step.input.apps ?? [], [])
        expect(calls.slice(before)).toEqual([
          { channel: leg.channel, args: leg.args }
        ])
      } else if (step.op === 'release') {
        const id = step.input.lease ?? lastLeaseId
        const release = releases.get(id)
        if (!release) throw new Error(`no lease ${id}`)
        script({ steamcm_session_release: { ok: true } })
        release()
        expect(
          calls.slice(before).map((c) => ({ channel: c.channel, args: c.args }))
        ).toEqual(step.rust.map((l) => ({ channel: l.channel, args: l.args })))
      } else if (step.op === 'staleLiveClient.getProductInfo') {
        if (!lastLive) throw new Error('no live client was captured')
        const err = await lastLive
          .getProductInfo(step.input.apps ?? [], [])
          .then(
            () => null,
            (e: unknown) => e as Error & { steamcmKind?: string }
          )
        expect({
          rejected: true,
          message: err?.message,
          steamcmKind: err?.steamcmKind
        }).toEqual(step.result)
        expect(calls.slice(before)).toEqual([])
      } else {
        throw new Error(`unhandled golden op ${step.op}`)
      }
    }
  }

  it('session--two-leases-latest-wins: the latest held lease serves a call, and falls back when it is released', async () => {
    await replay('session--two-leases-latest-wins')
  })

  it('session--no-lease-unknown: a stale live client fails leaseUnknown and sends nothing', async () => {
    await replay('session--no-lease-unknown')
  })
})
