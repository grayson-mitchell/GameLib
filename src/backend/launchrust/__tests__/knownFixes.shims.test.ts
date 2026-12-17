/**
 * The known-fix channel and env twin that outlive the TypeScript known-fix shims (Phase 88, 88-12). The last shim,
 * `fetchRemoteKnownFixes`, went with the TS download queue (93-21) and `launchrust/knownFixes.ts` with it; the Rust queue
 * calls the op itself. This file pins the launch-overrides channel's argument schema and the overlay base env keys.
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import { RUST_KNOWNFIX_LAUNCH_OVERRIDES } from 'common/types/sidecarTransport'
import {
  KNOWN_FIX_OVERLAY_BASE_ENV_KEYS,
  overlayBaseEnv
} from 'common/knownFixOverlayCatalogue'

// The `readKnownFixLaunchOverrides` shim was deleted in 92.3-20 with its last caller (the TS Amazon launch); the channel stays: Rust's launch
// funnel and the sidecar's schema check still carry it, so its argument schema stays pinned here.
describe('the knownfix_launch_overrides channel', () => {
  it('is named knownfix_launch_overrides', () => {
    expect(RUST_KNOWNFIX_LAUNCH_OVERRIDES).toBe('knownfix_launch_overrides')
  })

  it('has a channel schema that refuses a wrong runner, an unknown key and a wrong arity', () => {
    const schema = rustInvokeArgs[RUST_KNOWNFIX_LAUNCH_OVERRIDES]
    const ok = { appName: 'a', runner: 'gog', installPath: null }
    expect(schema.safeParse([ok]).success).toBe(true)
    expect(schema.safeParse([{ ...ok, runner: 'epic' }]).success).toBe(false)
    expect(schema.safeParse([{ ...ok, extra: 1 }]).success).toBe(false)
    expect(schema.safeParse([ok, ok]).success).toBe(false)
    expect(schema.safeParse([]).success).toBe(false)
  })
})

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
