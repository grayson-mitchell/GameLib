/**
 * The steamlaunch shims (Phase 90.2, 90.2-23, D-23): each sends exactly one call on its `RUST_STEAMLAUNCH_*` channel
 * with the args its parameters build, and answers Rust's reply through its strict parse. A reply that fails the parse
 * rejects the shim (never a default, T-90.2-52), and a rejection from Rust propagates. The schedule test proves the
 * one-call, one-parse shape; this proves the call itself, for every shim.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as shims from '../launchShims'

function rustAnswering(reply: unknown) {
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const rust = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      calls.push({ channel, args })
      return Promise.resolve(reply)
    }
  } as unknown as RustInvokeDeps
  return { rust, calls }
}

const FLIGHT = 'fedcba9876543210fedcba9876543210'

/** Each shim: how it is called, the one `[channel, args]` it must send, and a well-formed reply it answers. */
const CASES: ReadonlyArray<{
  name: keyof typeof shims
  call: (rust: RustInvokeDeps) => Promise<unknown>
  channel: string
  args: unknown[]
  reply: unknown
}> = [
  {
    name: 'steamlaunchPlay',
    call: (rust) => shims.steamlaunchPlay(rust, '400'),
    channel: 'steamlaunch_play',
    args: [{ appId: '400' }],
    reply: true
  },
  {
    name: 'steamlaunchPlay',
    call: (rust) => shims.steamlaunchPlay(rust, '400', FLIGHT),
    channel: 'steamlaunch_play',
    args: [{ appId: '400', flightId: FLIGHT }],
    reply: {
      route: {
        kind: 'bridge',
        bottle: 'GameLibSteamBridge-400',
        retryAfterFailure: false
      },
      flightId: FLIGHT
    }
  },
  {
    name: 'steamlaunchLaunchWithoutSteamOnce',
    call: (rust) => shims.steamlaunchLaunchWithoutSteamOnce(rust, '400'),
    channel: 'steamlaunch_launch_without_steam_once',
    args: [{ appId: '400' }],
    reply: false
  },
  {
    name: 'steamlaunchStop',
    call: (rust) => shims.steamlaunchStop(rust, '400', 'before-bridge'),
    channel: 'steamlaunch_stop',
    args: [{ appId: '400', phase: 'before-bridge' }],
    reply: { stopped: null }
  },
  {
    name: 'steamlaunchStop',
    call: (rust) => shims.steamlaunchStop(rust, '400', 'after-bridge'),
    channel: 'steamlaunch_stop',
    args: [{ appId: '400', phase: 'after-bridge' }],
    reply: { outcome: { kind: 'no-folder' }, doneSent: false }
  },
  {
    name: 'steamlaunchInstall',
    call: (rust) =>
      shims.steamlaunchInstall(rust, '400', {
        path: '/Steam',
        platformToInstall: 'Windows',
        steamForceWindowsViaBottle: true
      }),
    channel: 'steamlaunch_install',
    args: [
      {
        appId: '400',
        args: {
          path: '/Steam',
          platformToInstall: 'Windows',
          steamForceWindowsViaBottle: true
        }
      }
    ],
    reply: { result: { status: 'done' }, nativeOrphan: false }
  },
  {
    name: 'steamlaunchUninstall',
    call: (rust) =>
      shims.steamlaunchUninstall(rust, '400', {
        roots: { steamRoot: '/Steam' },
        bridgeAuthoritative: false,
        knownInstalls: null,
        protectedRoots: ['/Applications']
      }),
    channel: 'steamlaunch_uninstall',
    args: [
      {
        appId: '400',
        facts: {
          roots: { steamRoot: '/Steam' },
          bridgeAuthoritative: false,
          knownInstalls: null,
          protectedRoots: ['/Applications']
        }
      }
    ],
    // 96.3-11: a bottled uninstall is Rust's `{ result }`; the bridge route is the one answer left to the TS.
    reply: { route: 'bridge', bottle: 'GameLibSteamBridge-400' }
  },
  {
    name: 'steamlaunchUpdate',
    call: (rust) => shims.steamlaunchUpdate(rust, '400', true),
    channel: 'steamlaunch_update',
    args: [{ appId: '400', unattended: true }],
    reply: { route: 'bridge', unattended: true, optInDlc: null }
  },
  {
    name: 'steamlaunchUpdate',
    call: (rust) => shims.steamlaunchUpdate(rust, '400', false, ['401']),
    channel: 'steamlaunch_update',
    args: [{ appId: '400', unattended: false, optInDlc: ['401'] }],
    reply: { route: 'bridge', unattended: false, optInDlc: ['401'] }
  },
  {
    name: 'steamlaunchRoute',
    call: (rust) => shims.steamlaunchRoute(rust, '400', 'is-native'),
    channel: 'steamlaunch_route',
    args: [{ appId: '400', op: 'is-native' }],
    reply: true
  },
  {
    name: 'steamlaunchRoute',
    call: (rust) => shims.steamlaunchRoute(rust, '400', 'bridge-route', true),
    channel: 'steamlaunch_route',
    args: [{ appId: '400', op: 'bridge-route', windowsBuildChosen: true }],
    reply: {
      route: 'not-eligible',
      reason: null,
      knownBadReason: null,
      missingSymbols: [],
      noticeRequired: false,
      stubbedInterfaces: [],
      identityFallback: false,
      userRoute: null,
      installedIn: null
    }
  },
  {
    name: 'steamlaunchDirectLaunchVerdict',
    call: (rust) => shims.steamlaunchDirectLaunchVerdict(rust, '400'),
    channel: 'steamlaunch_direct_launch_verdict',
    args: [{ appId: '400' }],
    reply: {
      kind: 'answered',
      verdict: { applies: false, reason: 'not-installed' }
    }
  },
  {
    name: 'steamlaunchEnrich',
    call: (rust) => shims.steamlaunchEnrich(rust, '400'),
    channel: 'steamlaunch_enrich',
    args: [{ appId: '400' }],
    reply: 'no-entry'
  }
]

describe('steamlaunch shims', () => {
  it('a case covers every shim', () => {
    expect([...new Set(CASES.map((c) => c.name))].sort()).toEqual(
      Object.keys(shims).sort()
    )
  })

  it('a route read answers the type of its op', async () => {
    const { rust } = rustAnswering(false)
    // Compile-time: the is-native read is a boolean, not the union of every read.
    const native: boolean = await shims.steamlaunchRoute(rust, '1', 'is-native')
    expect(native).toBe(false)
  })

  it.each(CASES.map((c) => [c.name, c.channel, c]))(
    '%s sends one call on %s and answers the parsed reply',
    async (_name, _channel, c) => {
      const { rust, calls } = rustAnswering(c.reply)
      await expect(c.call(rust)).resolves.toEqual(c.reply)
      expect(calls).toEqual([{ channel: c.channel, args: c.args }])
    }
  )

  it.each(CASES.map((c) => [c.name, c]))(
    '%s rejects a reply that fails its parse, naming its op',
    async (_name, c) => {
      const { rust } = rustAnswering({ unexpected: 'shape' })
      // A route read names its read after the op (`steamlaunch_route is-native: ...`).
      await expect(c.call(rust)).rejects.toThrow(
        new RegExp(
          `^${c.channel}( [a-z-]+)?: the reply does not have the documented shape$`
        )
      )
    }
  )

  it.each(CASES.map((c) => [c.name, c]))(
    '%s lets a rejection from Rust propagate',
    async (_name, c) => {
      const rust = {
        requestRustInvoke: () =>
          Promise.reject(new Error('steamlaunch:not-ready'))
      } as unknown as RustInvokeDeps
      await expect(c.call(rust)).rejects.toThrow('steamlaunch:not-ready')
    }
  )
})
