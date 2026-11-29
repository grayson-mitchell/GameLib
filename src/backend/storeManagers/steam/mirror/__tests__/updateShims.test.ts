/**
 * The update shims (Phase 89-19, D-03 group 3, D-24, D-31): what Rust decides from an observation is pinned by the owner's
 * goldens (`golden/updates`), not here. These tests prove each shim sends the right channel and args, that the mirror holds
 * the reply when an awaited shim resolves, that an older reply cannot undo a newer one, and that a malformed reply is
 * logged and not applied.
 */
import {
  RUST_STEAMLIB_UPDATE_INVALIDATE,
  RUST_STEAMLIB_UPDATE_NEEDS_PICS,
  RUST_STEAMLIB_UPDATE_OBSERVE,
  RUST_STEAMLIB_UPDATE_SET_ESTIMATE
} from 'common/types/sidecarTransport'
import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import { logWarning } from 'backend/logger'
import { createSteamLibraryState } from '../../state'
import type { SteamUpdateState } from '../../updateDetection'
import {
  steamlibUpdateInvalidate,
  steamlibUpdateNeedsPics,
  steamlibUpdateObserve,
  steamlibUpdateSetEstimate,
  type SteamUpdateObservation
} from '../updateShims'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_t, k) => String(k) })
}))

const obs = (appId = '730'): SteamUpdateObservation => ({
  appId,
  kind: 'bridge',
  candidate: {
    steamappsDir: '/steamapps',
    buildid: '100',
    stateFlags: 4,
    bytesToDownload: 0,
    bytesDownloaded: 0,
    scheduledAutoUpdate: 0
  },
  pics: { outcome: 'notAsked' },
  steamNotRunning: false,
  force: false,
  nowMs: 1000
})

const stale = (appId = '730', target = '200'): SteamUpdateState => ({
  appId,
  kind: 'bridge',
  state: 'stale',
  installedBuild: '100',
  targetBuild: target,
  branch: 'public',
  checkedAt: 1000
})

const setup = () => {
  const fake = createSteamLibShimFake()
  const steamSession = { libraryState: createSteamLibraryState() }
  return {
    fake,
    mirror: steamSession.libraryState.library,
    deps: { requestRustInvoke: fake.requestRustInvoke, steamSession }
  }
}

describe('steamlibUpdateObserve', () => {
  test('sends one steamlib_update_observe call and the mirror holds the answer when it resolves', async () => {
    const { fake, mirror, deps } = setup()
    fake.reply(RUST_STEAMLIB_UPDATE_OBSERVE, () => ({
      rev: 5,
      appId: '730',
      state: stale()
    }))

    const state = await steamlibUpdateObserve(deps, obs())

    expect(fake.calls).toEqual([
      { channel: RUST_STEAMLIB_UPDATE_OBSERVE, args: [obs()] }
    ])
    expect(state).toEqual(stale())
    expect(mirror.updateState('730')).toEqual(stale())
  })

  test('an older reply cannot undo a newer one, and a newer one replaces it', async () => {
    const { fake, mirror, deps } = setup()
    fake.reply(RUST_STEAMLIB_UPDATE_OBSERVE, () => ({
      rev: 9,
      appId: '730',
      state: stale('730', '300')
    }))
    await steamlibUpdateObserve(deps, obs())
    fake.reply(RUST_STEAMLIB_UPDATE_OBSERVE, () => ({
      rev: 4,
      appId: '730',
      state: stale('730', '200')
    }))
    await steamlibUpdateObserve(deps, obs())
    expect(mirror.updateState('730')?.targetBuild).toBe('300')
    fake.reply(RUST_STEAMLIB_UPDATE_OBSERVE, () => ({
      rev: 12,
      appId: '730',
      state: stale('730', '400')
    }))
    await steamlibUpdateObserve(deps, obs())
    expect(mirror.updateState('730')?.targetBuild).toBe('400')
  })

  test('a reply that is not { rev, appId, state } is logged by channel and not applied', async () => {
    const { fake, mirror, deps } = setup()
    fake.reply(RUST_STEAMLIB_UPDATE_OBSERVE, () => ({ rev: 1, entry: null }))
    expect(await steamlibUpdateObserve(deps, obs())).toBeNull()
    expect(mirror.updateState('730')).toBeUndefined()
    expect(logWarning).toHaveBeenCalledWith(
      expect.stringContaining(RUST_STEAMLIB_UPDATE_OBSERVE),
      expect.anything()
    )
  })

  test('a rejection from the owner propagates and applies nothing', async () => {
    const { fake, mirror, deps } = setup()
    fake.reply(RUST_STEAMLIB_UPDATE_OBSERVE, () =>
      Promise.reject(new Error('owner down'))
    )
    await expect(steamlibUpdateObserve(deps, obs())).rejects.toThrow(
      'owner down'
    )
    expect(mirror.updateState('730')).toBeUndefined()
  })
})

describe('steamlibUpdateInvalidate', () => {
  test('sends the app and the mirror drops the state when it resolves', async () => {
    const { fake, mirror, deps } = setup()
    fake.reply(RUST_STEAMLIB_UPDATE_OBSERVE, () => ({
      rev: 5,
      appId: '730',
      state: stale()
    }))
    await steamlibUpdateObserve(deps, obs())
    fake.reply(RUST_STEAMLIB_UPDATE_INVALIDATE, () => ({
      rev: 6,
      appId: '730',
      state: null
    }))

    await steamlibUpdateInvalidate(deps, '730')

    expect(fake.callsOn(RUST_STEAMLIB_UPDATE_INVALIDATE)).toEqual([
      { channel: RUST_STEAMLIB_UPDATE_INVALIDATE, args: [{ appId: '730' }] }
    ])
    expect(mirror.updateState('730')).toBeUndefined()
  })
})

describe('steamlibUpdateSetEstimate', () => {
  test('sends the app and the estimate and the mirror holds the state the owner answers', async () => {
    const { fake, mirror, deps } = setup()
    const estimate = {
      targetBuild: '200',
      downloadBytes: 10,
      peakBytes: 20,
      oldManifestAvailable: true,
      computedAt: 5
    }
    fake.reply(RUST_STEAMLIB_UPDATE_SET_ESTIMATE, () => ({
      rev: 7,
      appId: '730',
      state: { ...stale(), estimate }
    }))

    await steamlibUpdateSetEstimate(deps, '730', estimate)

    expect(fake.calls).toEqual([
      {
        channel: RUST_STEAMLIB_UPDATE_SET_ESTIMATE,
        args: [{ appId: '730', estimate }]
      }
    ])
    expect(mirror.updateState('730')?.estimate).toEqual(estimate)
  })
})

describe('steamlibUpdateNeedsPics', () => {
  test('sends the observation and answers the owner boolean, applying nothing', async () => {
    const { fake, mirror, deps } = setup()
    fake.reply(RUST_STEAMLIB_UPDATE_NEEDS_PICS, () => ({ needsPics: false }))
    expect(await steamlibUpdateNeedsPics(deps, obs())).toBe(false)
    fake.reply(RUST_STEAMLIB_UPDATE_NEEDS_PICS, () => ({ needsPics: true }))
    expect(await steamlibUpdateNeedsPics(deps, obs())).toBe(true)
    expect(fake.callsOn(RUST_STEAMLIB_UPDATE_NEEDS_PICS)).toEqual([
      { channel: RUST_STEAMLIB_UPDATE_NEEDS_PICS, args: [obs()] },
      { channel: RUST_STEAMLIB_UPDATE_NEEDS_PICS, args: [obs()] }
    ])
    expect(mirror.updateState('730')).toBeUndefined()
  })

  test('an answer that is not { needsPics } is taken as "ask PICS"', async () => {
    const { fake, deps } = setup()
    fake.reply(RUST_STEAMLIB_UPDATE_NEEDS_PICS, () => ({ rev: 1 }))
    expect(await steamlibUpdateNeedsPics(deps, obs())).toBe(true)
  })
})
