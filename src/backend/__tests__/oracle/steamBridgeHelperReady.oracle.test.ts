/**
 * The native helper's readiness machine oracle (Phase 96-05, D-02, SC2): the `helper_ready` golden family the
 * Rust `helper/ready.rs` owner is held to (record before port, 95.3 Pitfall 1).
 *
 * Drives the real `ensureLaunchHelperReady` (the one helper-readiness seam of a bridged Play: the wait notice,
 * the offline-by-choice read, the other-session guard and `ensureBridgeHelperReady`) over a scripted
 * long-lived runner, a scripted `node:net` socket and the harness's scripted Rust host (`helperRig.ts`). No
 * process is spawned and no socket is opened: a helper is a timeline of stderr chunks a case wrote, a probe
 * connection is a list of answers, and time is jest's modern fake timers advanced one timer at a time, so
 * every poll, probe and wait fires at its exact virtual time.
 *
 * Each `ensure` step records the answer (`{ status, ready, port?, secret?, error? }`), every probe
 * connection's decoded frames and what the script answered, the helper registry and each handle's kills and
 * unregisters after the step, and the `backend/logger` lines it produced. The harness's own step record adds
 * the `steamBridgeSetupRequired` and `steamRequestNotice` frames (`emits`), every Rust call (`rust`: the pin
 * resolve, the notice seq), every `steam://` open (`opens`), every spawn (`spawns`: the long-lived helper with
 * its cwd, env KEYS and the chunk timeline it was scripted to produce, and the other-session helper run) and
 * the virtual time (`atMs`).
 *
 * Values bound to the machine or to a run never reach a golden (T-96-05, T-96-10): the registry's `spawnEnv`
 * is a fixed synthetic object (never `process.env`), the env is recorded as KEYS only, and the per-spawn
 * secret, the helper path and the state dir are `<secret>`, `<HELPER>` and `<STATE>` wherever they appear,
 * the secret in a decoded HELLO arg included.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust);
 * the default run recomputes and compares byte for byte.
 */
import { Socket } from 'node:net'
import { BRIDGE_SECRET_ENV } from 'backend/storeManagers/steam/bridge/protocol'
import {
  DEFAULT_STEAM_WAIT_SCHEDULE,
  createBridgeHelperRegistry
} from 'backend/storeManagers/steam/bridge/helperRegistry'
import { createSteamApiPinResolver } from 'backend/storeManagers/steam/bridge/steamApiPin'
import { ensureLaunchHelperReady } from 'backend/storeManagers/steam/gameBridgeLaunch'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'
import {
  RUST_STEAM_API_PIN_RESOLVE,
  RUST_STEAMPOLL_NEXT_NOTICE_SEQ
} from 'common/types/sidecarTransport'
import {
  advanceUntilSettled,
  answerWith,
  captureHelperLogs,
  createScriptedHelperRunner,
  createScriptedSocketFactory,
  flushMicrotasks,
  normaliseHelperSpawn,
  runChunkTimeline,
  scrubHelperText,
  type HelperSpawnRecord,
  type SocketConnectionScript,
  type TimelineItem
} from 'backend/testUtils/steamBridgeOracle/helperRig'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

// The probe's `new Socket()` returns the case's scripted connection (set per case in `runCase`).
jest.mock('node:net', () => ({ Socket: jest.fn() }))

// Only the fixed synthetic paths are faked; every other `mkdirSync` (the harness's fake HOME) is real, and the
// other-session guard finds the helper binary at the fixed path.
jest.mock('node:fs', () => {
  const actual = jest.requireActual<typeof import('node:fs')>('node:fs')
  return {
    ...actual,
    mkdirSync: (path: unknown, options: unknown) => {
      if (typeof path === 'string' && path.startsWith('/fixed/')) {
        return undefined
      }
      return (actual.mkdirSync as (p: unknown, o: unknown) => unknown)(
        path,
        options
      )
    },
    existsSync: (path: unknown) =>
      typeof path === 'string' && path.startsWith('/fixed/')
        ? true
        : actual.existsSync(path as string)
  }
})

const FAMILY = 'helper_ready'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded
 * count is the floor; 96-08 raises it when it adds the Steam-wait, offline, other-session, reuse, pin and
 * concurrency arms.
 */
const HELPER_READY_FLOOR = 12

const HELPER_PATH = '/fixed/bin/steam-bridge-helper'
const STATE_DIR = '/fixed/state/steam-bridge'
const PINNED_DYLIB = '/fixed/pin/libsteam_api.dylib'

const A = '206060'
const STAMP = '[2026-10-17T00:00:00Z]'

/** The helper's own stderr lines, byte for byte (bridge_helper.c's `logts` format). */
const listen = (port: number, appId = A, mode = 'full'): string =>
  `${STAMP} LISTEN 127.0.0.1:${port} appid=${appId} mode=${mode}\n`
const ready = (init: string, appId = A): string =>
  `${STAMP} READY  init=${init} appid=${appId}\n`

const err = (chunk: string): TimelineItem => ({ pipe: 'stderr', chunk })

/**
 * A full-mode helper whose InitFlat failed with `errText`: LISTEN, the INIT failure line (the one
 * `bridge_helper.c`'s `init_steam_api_once` logs) and `READY init=failed`.
 */
const initFailedHelper = (
  errText: string,
  port = 64321,
  appId = A
): HelperScript => [
  {
    afterMs: 0,
    items: [
      err(listen(port, appId)),
      err(
        `${STAMP} INIT   InitFlat failed r=1 err=${errText} appid=${appId} (is Steam running + signed in?) -- serving the identity only\n`
      ),
      err(ready('failed', appId))
    ]
  }
]

const STEAM_NOT_RUNNING_TEXT =
  'Could not determine Steam client install directory'

/** What one spawned helper does, relative to its own spawn: items pushed `afterMs` after the spawn. */
type HelperScript = Array<{ afterMs: number; items: TimelineItem[] }>

/** A full-mode helper that reports LISTEN and READY at once. */
const healthyHelper = (port = 64321, appId = A): HelperScript => [
  {
    afterMs: 0,
    items: [err(listen(port, appId)), err(ready('ok', appId))]
  }
]

const STEAM_ID_HEX = Buffer.from('76561198000000001').toString('hex')

/** One probe connection: HEALTH ok, HELLO ok, WHOAMI ok with a SteamID64. */
const probeOk: SocketConnectionScript = [
  answerWith(0),
  answerWith(0),
  answerWith(0, STEAM_ID_HEX)
]

/** The other-session helper's one result line, for a signed-in Steam that has no other session playing. */
const OTHER_SESSION_CLEAR = {
  stdout: '{"result":"ok","loggedOn":1,"otherSessionPlaying":0}\n',
  stderr: '',
  code: 0
}

type Step =
  | { op: 'ensure'; offline?: boolean }
  | { op: 'stop' }
  | { op: 'hasLive' }

interface ReadyCase {
  id: string
  tag: GateTag
  appId?: string
  /** One script per helper spawn, in spawn order. */
  helpers: HelperScript[]
  /** One script per probe connection, in connection order. */
  connections: SocketConnectionScript[]
  /** Stands in for every connection past `connections` (an empty list never answers a frame). */
  restConnection?: SocketConnectionScript
  steps: Step[]
}

const ID = (name: string): string => `helper_ready--${name}`

const ensure = (offline?: boolean): Step => ({
  op: 'ensure',
  ...(offline === undefined ? {} : { offline })
})

/** The identity-only (480) fallback helper: LISTEN with `mode=identity` and READY, both for appid 480. */
const identityHelper = (port = 64400): HelperScript => [
  {
    afterMs: 0,
    items: [err(listen(port, '480', 'identity')), err(ready('ok', '480'))]
  }
]

const whoamiRefused = answerWith(1)

/** A WHOAMI that answers STATUS_ERR with the one-byte reason (WHOAMI_ERR_REASON_*). */
const whoamiReason = (reason: number): ReturnType<typeof answerWith> =>
  answerWith(1, reason.toString(16).padStart(2, '0'))

const CASES: ReadyCase[] = [
  {
    id: ID('ready-on-first-probe'),
    tag: 'none',
    helpers: [healthyHelper()],
    connections: [probeOk],
    steps: [ensure()]
  },
  // The full helper's WHOAMI is refused (empty STATUS_ERR): the full helper is stopped and a 480 helper,
  // spawned for the same appId, answers.
  {
    id: ID('fallback-identity-after-full-whoami-fails'),
    tag: 'none',
    helpers: [healthyHelper(), identityHelper()],
    connections: [
      [answerWith(0), answerWith(0), whoamiRefused],
      [answerWith(0), answerWith(0), answerWith(0, STEAM_ID_HEX)]
    ],
    steps: [ensure()]
  },
  // Both are refused: exactly one `not-inited` setup frame, and the failed 480 entry stays registered.
  {
    id: ID('not-inited-full-and-fallback'),
    tag: 'none',
    helpers: [healthyHelper(), identityHelper()],
    connections: [
      [answerWith(0), answerWith(0), whoamiRefused],
      [answerWith(0), answerWith(0), whoamiRefused]
    ],
    steps: [ensure()]
  },
  // A helper that never reports LISTEN: no `port` in the answer, the setup frame says `unreachable`.
  {
    id: ID('unreachable-no-listen'),
    tag: 'none',
    helpers: [[]],
    connections: [],
    steps: [ensure()]
  },
  // Six polls of 250 ms, each connection accepted and never answered.
  {
    id: ID('unreachable-health-never-answers'),
    tag: 'none',
    helpers: [healthyHelper()],
    connections: [],
    restConnection: [],
    steps: [ensure()]
  },
  // HELLO refused: an auth fault is unreachable, never `not-inited`, so no fallback is tried (WR-03).
  {
    id: ID('hello-refused-is-unreachable'),
    tag: 'none',
    helpers: [healthyHelper()],
    connections: [[answerWith(0), answerWith(1)]],
    steps: [ensure()]
  },
  // WHOAMI reason 0x02 (accessor missing): the helper is stopped and there is no 480 fallback.
  {
    id: ID('accessor-missing-is-steam-client-updated'),
    tag: 'none',
    helpers: [healthyHelper()],
    connections: [[answerWith(0), answerWith(0), whoamiReason(0x02)]],
    steps: [ensure()]
  },
  // LISTEN and no READY: the wait ends at 20,000 ms, the timeout is logged and the probe goes ahead.
  {
    id: ID('no-ready-within-20s-probes-anyway'),
    tag: 'none',
    helpers: [[{ afterMs: 0, items: [err(listen(64321))] }]],
    connections: [probeOk],
    steps: [ensure()]
  },
  // The helper reports LISTEN, then exits before READY: unreachable, with the port that was known.
  {
    id: ID('helper-exits-before-ready'),
    tag: 'none',
    helpers: [
      [
        { afterMs: 0, items: [err(listen(64321))] },
        {
          afterMs: 100,
          items: [{ exit: { code: 1, signal: null } }, { close: true }]
        }
      ]
    ],
    connections: [],
    steps: [ensure()]
  },
  // The first WHOAMI is not answered within 1,500 ms (not an answered "not inited"): the next poll answers.
  {
    id: ID('whoami-timeout-then-ready'),
    tag: 'none',
    helpers: [healthyHelper()],
    connections: [[answerWith(0), answerWith(0), 'silent'], probeOk],
    steps: [ensure()]
  },
  // A non-numeric appId is refused up front: no spawn, no connection, the rejection is logged.
  {
    id: ID('non-numeric-appid'),
    tag: 'none',
    appId: '20a',
    helpers: [],
    connections: [],
    steps: [ensure()]
  },
  // Steam is not running: the first two helpers' InitFlat fail with the quit-Steam text, so each is a hold.
  // One `steam://open/main`, the begin notice, a respawn every 3,000 virtual ms, and the third helper is
  // ready; the end notice follows the begin notice with a newer seq.
  {
    id: ID('steam-not-running-hold-then-ready'),
    tag: 'helper-steam-wait',
    helpers: [
      initFailedHelper(STEAM_NOT_RUNNING_TEXT),
      initFailedHelper(STEAM_NOT_RUNNING_TEXT),
      healthyHelper()
    ],
    connections: [probeOk],
    steps: [ensure()]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** A plain, JSON-safe copy (`undefined` becomes `null`). */
const plain = (value: unknown): unknown =>
  value === undefined ? null : (JSON.parse(JSON.stringify(value)) as unknown)

async function runCase(
  p: SteamBridgeOracleProfile,
  def: ReadyCase
): Promise<GoldenStep[]> {
  // Fake `setTimeout`, `clearTimeout` and `Date` (the harness pinned `Date` only): every wait in the machine
  // is a virtual-time wait. Ticks, immediates and microtasks stay real so the scripted answers still land.
  jest.useFakeTimers({
    now: Date.now(),
    doNotFake: [
      'hrtime',
      'nextTick',
      'performance',
      'queueMicrotask',
      'requestAnimationFrame',
      'cancelAnimationFrame',
      'requestIdleCallback',
      'cancelIdleCallback',
      'setImmediate',
      'clearImmediate',
      'setInterval',
      'clearInterval'
    ]
  })
  // The other-session guard reads the platform and one env switch directly; pin both so a Linux CI run and
  // a developer's shell answer the same as the recording machine.
  const platformDescriptor = Object.getOwnPropertyDescriptor(
    process,
    'platform'
  ) as PropertyDescriptor
  Object.defineProperty(process, 'platform', {
    ...platformDescriptor,
    value: 'darwin'
  })
  const savedSwitch = process.env.GAMELIB_STEAM_OTHER_SESSION_CHECK
  delete process.env.GAMELIB_STEAM_OTHER_SESSION_CHECK

  try {
    const appId = def.appId ?? A
    const logs = captureHelperLogs()
    const secrets = new Set<string>()
    const scrub = <T>(value: T): T => {
      let text = JSON.stringify(value) ?? 'null'
      for (const secret of secrets) {
        text = scrubHelperText(text, {
          helperPath: HELPER_PATH,
          stateDir: STATE_DIR,
          secret
        })
      }
      text = scrubHelperText(text, {
        helperPath: HELPER_PATH,
        stateDir: STATE_DIR,
        secret: ''
      })
      return JSON.parse(text) as T
    }

    p.scriptRust(RUST_STEAM_API_PIN_RESOLVE, {
      source: 'cached',
      path: PINNED_DYLIB
    })
    // The Rust notice counter: every call answers the next integer, so an end notice is newer than its begin.
    let noticeSeq = 0
    p.scriptRust(RUST_STEAMPOLL_NEXT_NOTICE_SEQ, () => {
      noticeSeq += 1
      return noticeSeq
    })

    const rig = createScriptedHelperRunner(
      (record: HelperSpawnRecord) => {
        const secret = record.env[BRIDGE_SECRET_ENV]
        if (secret) secrets.add(secret)
        const index = rig.spawns.length - 1
        const script = def.helpers[index]
        if (script === undefined) {
          throw new Error(`unscripted helper spawn #${index}`)
        }
        const normalised = normaliseHelperSpawn(record, {
          helperPath: HELPER_PATH,
          stateDir: STATE_DIR,
          secret: secret ?? ''
        })
        const handle = rig.handles[index]
        if (handle === undefined) throw new Error('spawn without a handle')
        // The chunks the helper will produce, each at its own virtual time after the spawn.
        for (const { afterMs, items } of script) {
          setTimeout(() => {
            void runChunkTimeline(handle, items)
          }, afterMs)
        }
        p.scriptSpawn({
          ...(normalised.reply as Record<string, unknown>),
          spawnedAtMs: p.atMs(),
          timeline: script
        })
        void p.runHelper(normalised.argv)
      },
      (call) => {
        // The other-session helper run: one scripted answer, and it is a recorded spawn like the helper's own.
        p.scriptSpawn(OTHER_SESSION_CLEAR)
        return p.runHelper(
          [scrub(call.file), ...call.args],
          call.timeoutMs ?? undefined
        ) as Promise<typeof OTHER_SESSION_CLEAR>
      }
    )

    const sockets = createScriptedSocketFactory(def.connections, {
      secrets,
      ...(def.restConnection === undefined ? {} : { rest: def.restConnection })
    })
    const MockedSocket = Socket as unknown as jest.Mock
    MockedSocket.mockReset()
    MockedSocket.mockImplementation(() => sockets.create())

    const registry = createBridgeHelperRegistry({
      steamWaitSchedule: DEFAULT_STEAM_WAIT_SCHEDULE,
      helperPath: () => HELPER_PATH,
      // A fixed synthetic env, never `process.env` (T-96-05).
      spawnEnv: () => ({ PATH: '/usr/bin' }),
      resolveSteamApiDylib: createSteamApiPinResolver({
        requestRustInvoke: p.requestRustInvoke,
        isMac: true
      })
    })

    const deps = {
      runner: rig.runner,
      openExternal: { openExternal: (url: string) => p.openExternal(url) },
      bridgeHelpers: registry,
      paths: {
        steamBridgeHelperStateDir: STATE_DIR,
        steamBridgeHelperPath: HELPER_PATH,
        userHome: p.home
      },
      sendFrontendMessage: (channel: string, ...args: unknown[]) =>
        p.sendFrontendMessage(channel, ...args),
      requestRustInvoke: p.requestRustInvoke,
      steamSession: {
        libraryState: {
          library: new Map([[appId, { title: 'Oracle Game' }]])
        }
      },
      steamInstallRuntime: { noticeSeq: { last: 0 } }
    }
    const steamGame = { appId, deps } as unknown as SteamGameHandle

    const registryState = () =>
      [...registry.helpers.values()].map((entry) => ({
        appId: entry.appId,
        identityOnly: entry.identityOnly,
        port: entry.port,
        initOutcome: entry.initOutcome,
        initError: entry.initError
      }))
    const handleStates = () =>
      rig.handles.map((h, index) => ({
        index,
        id: h.id,
        kills: h.kills,
        unregisters: h.unregisters()
      }))
    const takeLogs = () => scrub(logs.take())

    const steps: GoldenStep[] = []
    for (const step of def.steps) {
      switch (step.op) {
        case 'ensure': {
          const { value: answer } = await advanceUntilSettled(
            ensureLaunchHelperReady(steamGame, step.offline ?? false)
          )
          // The launch does not wait on the end notice (`void waitNotice.end()`): let it land.
          for (let i = 0; i < 3; i += 1) await flushMicrotasks()
          steps.push(
            recordStep(
              p,
              'ensure',
              { appId, offline: step.offline ?? false },
              {
                answer: scrub(answer),
                frames: scrub(sockets.take()),
                helpers: scrub(registryState()),
                handles: handleStates(),
                logs: takeLogs()
              }
            )
          )
          break
        }
        case 'stop': {
          registry.stop(appId)
          steps.push(
            recordStep(
              p,
              'stop',
              { appId },
              { handles: handleStates(), logs: takeLogs() }
            )
          )
          break
        }
        case 'hasLive': {
          steps.push(
            recordStep(p, 'hasLive', {}, { value: registry.hasLive() })
          )
          break
        }
      }
    }
    // T-96-10: the secret is 64 lowercase hex, and no recorded byte holds it, as text or as ASCII hex.
    const recorded = JSON.stringify(steps)
    for (const secret of secrets) {
      expect(secret).toMatch(/^[0-9a-f]{64}$/)
      expect(recorded).not.toContain(secret)
      expect(recorded).not.toContain(
        Buffer.from(secret, 'ascii').toString('hex')
      )
    }
    expect(recorded).not.toMatch(/"[0-9a-f]{64}"/)
    expect(recorded).not.toContain(STATE_DIR)
    expect(recorded).not.toContain(HELPER_PATH)
    return steps.map((s) => plain(s) as GoldenStep)
  } finally {
    Object.defineProperty(process, 'platform', platformDescriptor)
    if (savedSwitch === undefined) {
      delete process.env.GAMELIB_STEAM_OTHER_SESSION_CHECK
    } else {
      process.env.GAMELIB_STEAM_OTHER_SESSION_CHECK = savedSwitch
    }
  }
}

describe('steam bridge oracle: helper_ready', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const steps = await runCase(p, def)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, { family: FAMILY, case: def.id, tag: def.tag, steps }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, HELPER_READY_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, HELPER_READY_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, HELPER_READY_FLOOR)
  })
})
