/**
 * The update shims (Phase 89-19, D-03 group 3, D-24, D-31): what Rust decides is pinned by the owner's goldens
 * (`golden/updates`), not here. These tests prove the surviving shim sends the right channel and args, that the mirror
 * holds the reply when an awaited shim resolves, that an older reply cannot undo a newer one, and that a malformed reply
 * is logged and not applied.
 *
 * 90.1-26 (2026-12-04): `steamlibUpdateNeedsPics`, `steamlibUpdateObserve` and `steamlibUpdateSetEstimate` are deleted
 * with their one caller, `updateDetection.ts` (the detection pass and the estimate are `gamelib-steaminstall`'s, which
 * calls the owner in-process). The reply handling they shared (`callAndApplyUpdate`) is pinned here through
 * `steamlibUpdateInvalidate`, its last caller.
 */
import { RUST_STEAMLIB_UPDATE_INVALIDATE } from 'common/types/sidecarTransport'
import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import * as logger from 'backend/logger'
import { createSteamLibraryState } from '../../state'
import type { SteamUpdateState } from '../updateTypes'
import { steamlibUpdateInvalidate } from '../updateShims'

let logWarningSpy: jest.SpyInstance

beforeEach(() => {
  logWarningSpy = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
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

describe('steamlibUpdateInvalidate', () => {
  test('sends the app and the mirror drops the state when it resolves', async () => {
    const { fake, mirror, deps } = setup()
    mirror.applyUpdateReply(5, '730', stale())
    fake.reply(RUST_STEAMLIB_UPDATE_INVALIDATE, () => ({
      rev: 6,
      appId: '730',
      state: null
    }))

    await steamlibUpdateInvalidate(deps, '730')

    expect(fake.calls).toEqual([
      { channel: RUST_STEAMLIB_UPDATE_INVALIDATE, args: [{ appId: '730' }] }
    ])
    expect(mirror.updateState('730')).toBeUndefined()
  })

  test('an older reply cannot undo a newer one, and a newer one replaces it', async () => {
    const { fake, mirror, deps } = setup()
    mirror.applyUpdateReply(9, '730', stale('730', '300'))
    fake.reply(RUST_STEAMLIB_UPDATE_INVALIDATE, () => ({
      rev: 4,
      appId: '730',
      state: null
    }))
    await steamlibUpdateInvalidate(deps, '730')
    expect(mirror.updateState('730')?.targetBuild).toBe('300')
    fake.reply(RUST_STEAMLIB_UPDATE_INVALIDATE, () => ({
      rev: 12,
      appId: '730',
      state: null
    }))
    await steamlibUpdateInvalidate(deps, '730')
    expect(mirror.updateState('730')).toBeUndefined()
  })

  test('a reply that is not { rev, appId, state } is logged by channel and not applied', async () => {
    const { fake, mirror, deps } = setup()
    mirror.applyUpdateReply(5, '730', stale())
    fake.reply(RUST_STEAMLIB_UPDATE_INVALIDATE, () => ({ rev: 6, entry: null }))
    expect(await steamlibUpdateInvalidate(deps, '730')).toBeNull()
    expect(mirror.updateState('730')).toEqual(stale())
    expect(logWarningSpy).toHaveBeenCalledWith(
      expect.stringContaining(RUST_STEAMLIB_UPDATE_INVALIDATE),
      expect.anything()
    )
  })

  test('a rejection from the owner propagates and applies nothing', async () => {
    const { fake, mirror, deps } = setup()
    mirror.applyUpdateReply(5, '730', stale())
    fake.reply(RUST_STEAMLIB_UPDATE_INVALIDATE, () =>
      Promise.reject(new Error('owner down'))
    )
    await expect(steamlibUpdateInvalidate(deps, '730')).rejects.toThrow(
      'owner down'
    )
    expect(mirror.updateState('730')).toEqual(stale())
  })
})
