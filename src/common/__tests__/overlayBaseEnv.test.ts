// The base env keys a known-fix overlay reads: only those two, never the rest of the environment.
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
