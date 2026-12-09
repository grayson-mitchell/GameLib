/**
 * The update-state module (Phase 89-19, D-31): what Rust decides is pinned by the owner's goldens (`golden/updates`), not
 * here. What is left is one mirror read, `getLastKnownSteamUpdateState`, which the badge's pull and the auto-update
 * marker use.
 *
 * 90.1-26 (2026-12-04): the needs-PICS, observe and set-estimate shims went with `updateDetection.ts`. 95.3-18: the
 * invalidate shim and its reply-applying helper went after 95.3-17 removed their last caller, and their four cases with
 * them (the owner's reply handling is Rust's now). This one case is new: it pins the read that stays.
 */
import { createSteamLibraryState } from '../../state'
import type { SteamUpdateState } from '../updateTypes'
import { getLastKnownSteamUpdateState } from '../updateShims'

const stale = (appId = '730', target = '200'): SteamUpdateState => ({
  appId,
  kind: 'bridge',
  state: 'stale',
  installedBuild: '100',
  targetBuild: target,
  branch: 'public',
  checkedAt: 1000
})

describe('getLastKnownSteamUpdateState', () => {
  test('reads the state the mirror holds for the app, and undefined for an app it holds none for', () => {
    const steamSession = { libraryState: createSteamLibraryState() }
    steamSession.libraryState.library.applyUpdateReply(5, '730', stale())

    expect(getLastKnownSteamUpdateState({ steamSession }, '730')).toEqual(
      stale()
    )
    expect(
      getLastKnownSteamUpdateState({ steamSession }, '440')
    ).toBeUndefined()
  })
})
