/**
 * The known-fix env twin that outlives the TypeScript known-fix shims (Phase 88, 88-12). The last shim,
 * `fetchRemoteKnownFixes`, went with the TS download queue (93-21) and `launchrust/knownFixes.ts` with it; the Rust queue
 * calls the op itself, and the launch-overrides channel left with 98.2-02. This file pins the overlay base env keys.
 */
import {
  KNOWN_FIX_OVERLAY_BASE_ENV_KEYS,
  overlayBaseEnv
} from 'common/knownFixOverlayCatalogue'

describe('overlayBaseEnv', () => {
  it('names the target env var and GST_PLUGIN_PATH_1_0, nothing else', () => {
    expect([...KNOWN_FIX_OVERLAY_BASE_ENV_KEYS].sort()).toEqual([
      'GST_PLUGIN_PATH',
      'GST_PLUGIN_PATH_1_0'
    ])
  })

  it('picks only the base keys that are set, never the rest of the environment (T-88-33)', () => {
    expect(
      overlayBaseEnv({
        GST_PLUGIN_PATH: '/a',
        GST_PLUGIN_PATH_1_0: undefined,
        HOME: '/Users/someone',
        STEAM_API_KEY: 'secret'
      })
    ).toEqual({ GST_PLUGIN_PATH: '/a' })
    expect(overlayBaseEnv({ GST_PLUGIN_PATH_1_0: '/b', PATH: '/bin' })).toEqual(
      { GST_PLUGIN_PATH_1_0: '/b' }
    )
    expect(overlayBaseEnv({})).toEqual({})
  })
})
