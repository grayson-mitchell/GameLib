/**
 * `refreshThroughRust` (Phase 90, 90-18, SC1, P-02, P-03; 98.2-14): the manager side of a Steam Refresh. The Refresh
 * itself is Rust's and is pinned there by the `refresh` goldens (the bridge launch-target backfill included, 95-11), and
 * the folders it scans and the apps in flight are Rust's too (`steam_refresh_facts`). What lives here is what the TS
 * does: the one `steamsvc_refresh` call, and the reply it returns.
 */
import { RUST_STEAMSVC_REFRESH } from 'common/types/sidecarTransport'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'
import { createTestSteamUser } from 'backend/testUtils/testSteamUser'
import * as logger from 'backend/logger'
import { refreshThroughRust } from '../refreshShim'

type Call = { channel: string; args: unknown[] }
/** A reply is the value the channel answers, or a function of the call's args (it may throw, which rejects). */
type Reply = unknown

/** A rustInvoke that answers per channel and records every call; a function reply may throw (it rejects). */
function scripted(replies: Record<string, Reply>) {
  const calls: Call[] = []
  const requestRustInvoke = (channel: string, args: unknown[]) => {
    calls.push({ channel, args })
    const reply = replies[channel]
    try {
      return Promise.resolve(
        typeof reply === 'function'
          ? (reply as (a: unknown[]) => unknown)(args)
          : reply
      )
    } catch (err) {
      return Promise.reject(err instanceof Error ? err : new Error(String(err)))
    }
  }
  return { calls, requestRustInvoke }
}

function setup(replies: Record<string, Reply>) {
  const s = scripted(replies)
  const stores = createTestStores()
  const deps = createTestManagerDeps({
    stores,
    requestRustInvoke: s.requestRustInvoke as never,
    steamUser: createTestSteamUser({
      stores,
      rustInvoke: { requestRustInvoke: s.requestRustInvoke as never }
    })
  })
  return { ...s, deps }
}

beforeEach(() => {
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('refreshThroughRust', () => {
  test('one steamsvc_refresh call with no argument; the reply is returned and nothing else is called', async () => {
    const { deps, calls } = setup({
      [RUST_STEAMSVC_REFRESH]: {
        exec: { stdout: '2 games synced', stderr: '' }
      }
    })
    // The apps in flight are Rust's to read: the TS table is not sent.
    deps.steamSession.gameSession.nativeInstallsInFlight.set('20', {} as never)

    const out = await refreshThroughRust(deps)

    expect(out).toEqual({ stdout: '2 games synced', stderr: '' })
    expect(calls).toEqual([{ channel: RUST_STEAMSVC_REFRESH, args: [] }])
  })

  test('a Refresh that did not sync answers its reason word in stderr', async () => {
    for (const stderr of [
      'deferred',
      'logon-rejected',
      'owned-apps-failed: ownedFailed',
      'sync-failed: steamlib apply refused'
    ]) {
      const exec = { stdout: '', stderr }
      const { deps } = setup({ [RUST_STEAMSVC_REFRESH]: { exec } })
      await expect(refreshThroughRust(deps)).resolves.toEqual(exec)
    }
  })

  test('a rejection from Rust propagates, and a malformed reply throws', async () => {
    const failing = setup({
      [RUST_STEAMSVC_REFRESH]: () => {
        throw new Error('steamsvc:not-ready')
      }
    })
    await expect(refreshThroughRust(failing.deps)).rejects.toThrow(
      'steamsvc:not-ready'
    )
    for (const reply of [
      undefined,
      {},
      { exec: 'x' },
      { exec: null },
      { exec: { stdout: '' } },
      { exec: { stdout: '', stderr: 1 } }
    ]) {
      const { deps } = setup({ [RUST_STEAMSVC_REFRESH]: reply })
      await expect(refreshThroughRust(deps)).rejects.toThrow('malformed reply')
    }
  })
})
