/**
 * The recorder of the Phase 98.4 `oauth_capture` goldens (98.4-02): see `../harness.ts`. No `jest.mock`; the seam is a fake
 * the case scripts and the clock is jest's modern fake timers. `GAMELIB_WRITE_OAUTH_CAPTURE_GOLDEN=1` writes the goldens, a
 * plain run compares.
 */
import * as capture from 'backend/sidecar/oauthLoginCapture'
import * as logger from 'backend/logger'
import { registerOAuthLoginFlows } from 'backend/sidecar/oauthLoginFlowRegistration'
import type { LoginWindowSeam } from 'backend/login/loginWindowSeam'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import {
  FAMILY,
  goldenOptions,
  messageOf,
  plain,
  renderLog,
  type Golden,
  type NavEvent,
  type PollSpec,
  type Runner,
  type TakeReply,
  type ValidateSpec
} from '../harness'

/** The fewest cases the family may hold (the crate test carries the same number: `OAUTH_CAPTURE_CASE_FLOOR`). */
const FLOOR = 101

type Loaded = { capture: typeof capture; logger: typeof logger }

/** The modules as the default registry loads them (the host platform). */
const DEFAULT: Loaded = { capture, logger }

/**
 * `isMac` is a module constant read from `process.platform` at import, so each platform loads `oauthLoginCapture.ts` (and the
 * logger it logs through) in an isolated registry with `process.platform` set for that load and restored after.
 */
function loadFor(platform: NodeJS.Platform): Loaded {
  const original = Object.getOwnPropertyDescriptor(process, 'platform')
  Object.defineProperty(process, 'platform', {
    value: platform,
    configurable: true
  })
  try {
    let loaded: Loaded | undefined
    jest.isolateModules(() => {
      /* eslint-disable @typescript-eslint/no-require-imports */
      loaded = {
        capture: require('backend/sidecar/oauthLoginCapture') as typeof capture,
        logger: require('backend/logger') as typeof logger
      }
      /* eslint-enable @typescript-eslint/no-require-imports */
    })
    if (!loaded) throw new Error('the isolated registry did not load')
    return loaded
  } finally {
    if (original) Object.defineProperty(process, 'platform', original)
  }
}

const BY_PLATFORM: Record<'darwin' | 'win32' | 'linux', Loaded> = {
  darwin: loadFor('darwin'),
  win32: loadFor('win32'),
  linux: loadFor('linux')
}

// ----- the matcher cases ----------------------------------------------------------------------------------------------

interface MatchSpec {
  name: string
  runner: Runner
  url: string
}

const NILE_OK =
  'https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code=fixture'

const MATCH_CASES: MatchSpec[] = [
  // ----- legendary: localhost plus a non-empty `code` -----
  {
    name: 'match-legendary-match',
    runner: 'legendary',
    url: 'http://localhost:8080/?code=fixture'
  },
  {
    name: 'match-legendary-match-no-port',
    runner: 'legendary',
    url: 'http://localhost/callback?code=fixture'
  },
  {
    name: 'match-legendary-match-https',
    runner: 'legendary',
    url: 'https://localhost/?code=fixture'
  },
  {
    name: 'match-legendary-extra-params',
    runner: 'legendary',
    url: 'http://localhost:8080/?state=s&code=fixture&x=1'
  },
  {
    name: 'match-legendary-wrong-host',
    runner: 'legendary',
    url: 'http://example.com/?code=fixture'
  },
  {
    name: 'match-legendary-wrong-host-loopback-ip',
    runner: 'legendary',
    url: 'http://127.0.0.1:8080/?code=fixture'
  },
  {
    name: 'match-legendary-host-suffix-trick',
    runner: 'legendary',
    url: 'http://localhost.evil.example/?code=fixture'
  },
  {
    name: 'match-legendary-missing-code',
    runner: 'legendary',
    url: 'http://localhost:8080/?state=s'
  },
  {
    name: 'match-legendary-empty-code',
    runner: 'legendary',
    url: 'http://localhost:8080/?code='
  },
  {
    name: 'match-legendary-no-query',
    runner: 'legendary',
    url: 'http://localhost:8080/'
  },
  {
    name: 'match-legendary-code-in-fragment-only',
    runner: 'legendary',
    url: 'http://localhost:8080/#code=fixture'
  },
  {
    name: 'match-legendary-malformed-url',
    runner: 'legendary',
    url: 'not a url'
  },
  { name: 'match-legendary-empty-url', runner: 'legendary', url: '' },
  // ----- gog: embed.gog.com/on_login_success plus a non-empty `code` -----
  {
    name: 'match-gog-match',
    runner: 'gog',
    url: 'https://embed.gog.com/on_login_success?code=fixture'
  },
  {
    name: 'match-gog-match-extra-params',
    runner: 'gog',
    url: 'https://embed.gog.com/on_login_success?origin=client&code=fixture'
  },
  {
    name: 'match-gog-match-http',
    runner: 'gog',
    url: 'http://embed.gog.com/on_login_success?code=fixture'
  },
  {
    name: 'match-gog-wrong-host',
    runner: 'gog',
    url: 'https://auth.gog.com/on_login_success?code=fixture'
  },
  {
    name: 'match-gog-wrong-path',
    runner: 'gog',
    url: 'https://embed.gog.com/other?code=fixture'
  },
  {
    name: 'match-gog-path-trailing-slash',
    runner: 'gog',
    url: 'https://embed.gog.com/on_login_success/?code=fixture'
  },
  {
    name: 'match-gog-path-in-query-only',
    runner: 'gog',
    url: 'https://embed.gog.com/?next=/on_login_success&code=fixture'
  },
  {
    name: 'match-gog-host-suffix-trick',
    runner: 'gog',
    url: 'https://embed.gog.com.evil.example/on_login_success?code=fixture'
  },
  {
    name: 'match-gog-userinfo-trick',
    runner: 'gog',
    url: 'https://embed.gog.com@evil.example/on_login_success?code=fixture'
  },
  {
    name: 'match-gog-missing-code',
    runner: 'gog',
    url: 'https://embed.gog.com/on_login_success'
  },
  {
    name: 'match-gog-empty-code',
    runner: 'gog',
    url: 'https://embed.gog.com/on_login_success?code='
  },
  { name: 'match-gog-malformed-url', runner: 'gog', url: '://nope' },
  // ----- nile: www.amazon.com plus a non-empty `openid.oa2.authorization_code` -----
  { name: 'match-nile-match', runner: 'nile', url: NILE_OK },
  {
    name: 'match-nile-match-extra-params',
    runner: 'nile',
    url: 'https://www.amazon.com/ap/maplanding?openid.mode=id_res&openid.oa2.authorization_code=fixture&x=1'
  },
  {
    name: 'match-nile-wrong-host-with-code-warns',
    runner: 'nile',
    url: 'https://www.amazon.co.uk/ap/maplanding?openid.oa2.authorization_code=fixture'
  },
  {
    name: 'match-nile-wrong-host-with-code-and-port-warns',
    runner: 'nile',
    url: 'https://amazon.example:8443/cb?openid.oa2.authorization_code=fixture'
  },
  {
    name: 'match-nile-wrong-host-without-code-silent',
    runner: 'nile',
    url: 'https://www.amazon.co.uk/ap/maplanding?x=1'
  },
  {
    name: 'match-nile-wrong-host-plain-code-param-silent',
    runner: 'nile',
    url: 'https://www.amazon.co.uk/ap/maplanding?code=fixture'
  },
  {
    name: 'match-nile-right-host-plain-code-param',
    runner: 'nile',
    url: 'https://www.amazon.com/ap/maplanding?code=fixture'
  },
  {
    name: 'match-nile-missing-code',
    runner: 'nile',
    url: 'https://www.amazon.com/ap/maplanding?openid.mode=id_res'
  },
  {
    name: 'match-nile-empty-code',
    runner: 'nile',
    url: 'https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code='
  },
  {
    name: 'match-nile-malformed-url',
    runner: 'nile',
    url: 'www.amazon.com/no-scheme'
  },
  // ----- a runner that slips past the type -----
  {
    name: 'match-unknown-runner-is-null',
    runner: 'steam' as unknown as Runner,
    url: 'http://localhost:8080/?code=fixture'
  }
]

type LogLine = { level: 'info' | 'warning'; message: string; at?: number }

/** Spies the registry's two log calls into `sink` (the real ones write to the log file). */
function spyLogs(
  loaded: Loaded,
  sink: (line: LogLine) => void,
  clock?: () => number
) {
  const stamp = (level: LogLine['level'], message: unknown) =>
    sink({
      level,
      message: renderLog(message),
      ...(clock ? { at: clock() } : {})
    })
  return [
    jest
      .spyOn(loaded.logger, 'logInfo')
      .mockImplementation((message: unknown) => stamp('info', message)),
    jest
      .spyOn(loaded.logger, 'logWarning')
      .mockImplementation((message: unknown) => stamp('warning', message))
  ]
}

function recordMatch(spec: MatchSpec): Golden {
  const lines: LogLine[] = []
  const spies = spyLogs(DEFAULT, (line) => lines.push(line))
  try {
    const match = DEFAULT.capture.matchOAuthRedirect(spec.runner, spec.url)
    return {
      case: spec.name,
      input: { runner: spec.runner, url: spec.url },
      effects: lines.map((line) => ({ log: line })),
      returned: plain(match)
    }
  } finally {
    for (const spy of spies) spy.mockRestore()
  }
}

// ----- the poll machine -------------------------------------------------------------------------------------------------

const CAPTURED = (url: string): NavEvent => ({ event: 'finished', url })
const OK_LEGENDARY = 'http://localhost:8080/?code=fixture'
const OK_GOG = 'https://embed.gog.com/on_login_success?code=fixture'
const LOGIN_URL = 'https://login.example.test/start'
const GOG_LOGIN = 'https://auth.gog.example/auth'
const CLOSED: NavEvent = { event: 'closed', url: '' }

const poll = (spec: Omit<PollSpec, 'url'> & { url?: string }): PollSpec => spec

const POLL_CASES: PollSpec[] = [
  // ----- captured -----
  poll({
    name: 'poll-captured-legendary-first-poll',
    runner: 'legendary',
    takes: [{ events: [CAPTURED(OK_LEGENDARY)] }],
    advance: [500]
  }),
  poll({
    name: 'poll-captured-gog',
    runner: 'gog',
    url: GOG_LOGIN,
    takes: [
      {
        events: [
          { event: 'started', url: 'https://embed.gog.com/on_login_success' },
          CAPTURED(OK_GOG)
        ]
      }
    ],
    advance: [500]
  }),
  poll({
    name: 'poll-captured-nile',
    runner: 'nile',
    takes: [{ events: [CAPTURED(NILE_OK)] }],
    advance: [500]
  }),
  poll({
    name: 'poll-captured-after-empty-polls',
    runner: 'legendary',
    takes: [
      { events: [] },
      { events: [] },
      { events: [CAPTURED(OK_LEGENDARY)] }
    ],
    advance: [500, 500, 500, 500]
  }),
  poll({
    name: 'poll-captured-with-custom-poll-interval',
    runner: 'legendary',
    options: { pollMs: 100 },
    takes: [{ events: [] }, { events: [CAPTURED(OK_LEGENDARY)] }],
    advance: [100, 100, 100]
  }),
  poll({
    name: 'poll-first-poll-runs-at-open-not-after-an-interval',
    runner: 'legendary',
    takes: [{ events: [CAPTURED(OK_LEGENDARY)] }],
    advance: [499]
  }),
  // ----- the events of one batch -----
  poll({
    name: 'poll-events-drained-in-order',
    runner: 'legendary',
    takes: [
      {
        events: [
          { event: 'started', url: 'https://login.example.test/a' },
          { event: 'finished', url: 'https://login.example.test/b' },
          { event: 'finished', url: 'https://other.example.test/c' },
          CAPTURED(OK_LEGENDARY),
          CAPTURED('http://localhost:9999/?code=second')
        ]
      }
    ],
    advance: [500]
  }),
  poll({
    name: 'poll-nav-host-logged-once-per-host',
    runner: 'legendary',
    takes: [
      { events: [{ event: 'finished', url: 'https://login.example.test/a' }] },
      {
        events: [
          { event: 'finished', url: 'https://login.example.test/b?x=1' },
          { event: 'finished', url: 'https://login.example.test/c' }
        ]
      },
      { events: [{ event: 'finished', url: 'https://sso.example.test/d' }] },
      { events: [{ event: 'finished', url: 'https://login.example.test/e' }] }
    ],
    advance: [500, 500, 500, 500]
  }),
  poll({
    name: 'poll-unparseable-url-logs-placeholder',
    runner: 'legendary',
    takes: [
      { events: [{ event: 'finished', url: 'about:blank' }] },
      { events: [{ event: 'finished', url: 'not a url' }] },
      { events: [CAPTURED(OK_LEGENDARY)] }
    ],
    advance: [500, 500, 500]
  }),
  poll({
    name: 'poll-match-first-in-batch-wins-over-a-close',
    runner: 'legendary',
    takes: [{ events: [CAPTURED(OK_LEGENDARY), CLOSED] }],
    advance: [500]
  }),
  poll({
    name: 'poll-close-first-in-batch-wins-over-a-match',
    runner: 'legendary',
    takes: [{ events: [CLOSED, CAPTURED(OK_LEGENDARY)] }],
    advance: [500]
  }),
  poll({
    name: 'poll-nile-origin-mismatch-warns-then-keeps-polling',
    runner: 'nile',
    takes: [
      {
        events: [
          {
            event: 'finished',
            url: 'https://www.amazon.co.uk/ap/maplanding?openid.oa2.authorization_code=fixture'
          }
        ]
      },
      { events: [CAPTURED(NILE_OK)] }
    ],
    advance: [500, 500]
  }),
  poll({
    name: 'poll-non-matching-events-keep-the-capture-open',
    runner: 'legendary',
    takes: [
      { events: [{ event: 'finished', url: 'https://login.example.test/a' }] },
      { events: [{ event: 'finished', url: 'https://login.example.test/b' }] }
    ],
    advance: [500, 500]
  }),
  // ----- the window closes -----
  poll({
    name: 'poll-window-closed-cancels',
    runner: 'legendary',
    takes: [{ events: [CLOSED] }],
    advance: [500]
  }),
  poll({
    name: 'poll-window-closed-after-navigation',
    runner: 'gog',
    url: GOG_LOGIN,
    takes: [
      { events: [{ event: 'finished', url: 'https://login.example.test/a' }] },
      { events: [CLOSED] }
    ],
    advance: [500, 500]
  }),
  poll({
    name: 'poll-window-closed-logs-no-navigation-host',
    runner: 'nile',
    takes: [{ events: [CLOSED] }],
    advance: [500]
  }),
  // ----- the deadline -----
  poll({
    name: 'poll-deadline-times-out-and-closes',
    runner: 'legendary',
    options: { deadlineMs: 2000, pollMs: 500 },
    takes: [],
    advance: [500, 500, 500, 500, 500]
  }),
  poll({
    name: 'poll-default-deadline-is-300000-ms',
    runner: 'legendary',
    options: { pollMs: 10_000_000 },
    advance: [299_999, 1]
  }),
  poll({
    name: 'poll-default-deadline-is-not-reached-early',
    runner: 'legendary',
    options: { pollMs: 10_000_000 },
    advance: [299_999]
  }),
  poll({
    name: 'poll-deadline-before-open-resolves-closes-the-orphan',
    runner: 'legendary',
    options: { deadlineMs: 1000, pollMs: 500 },
    open: { label: 'oauth-capture-late', delayMs: 2000 },
    advance: [1000, 1000]
  }),
  poll({
    name: 'poll-deadline-before-open-resolves-orphan-close-fails',
    runner: 'legendary',
    options: { deadlineMs: 1000, pollMs: 500 },
    open: { label: 'oauth-capture-late', delayMs: 2000 },
    close: { reject: 'window gone' },
    advance: [1000, 1000]
  }),
  // ----- errors -----
  poll({
    name: 'poll-open-error-resolves-an-error-outcome',
    runner: 'legendary',
    open: { reject: 'webview refused to open' },
    advance: [500]
  }),
  poll({
    name: 'poll-open-error-with-a-non-error-value',
    runner: 'gog',
    url: GOG_LOGIN,
    open: { reject: 'plain open failure', plain: true },
    advance: [500]
  }),
  poll({
    name: 'poll-take-events-error-resolves-an-error-outcome',
    runner: 'legendary',
    takes: [{ reject: 'queue unavailable' }],
    advance: [500]
  }),
  poll({
    name: 'poll-take-events-error-with-a-non-error-value',
    runner: 'nile',
    takes: [{ reject: 'plain take failure', plain: true }],
    advance: [500]
  }),
  poll({
    name: 'poll-close-failure-keeps-the-captured-outcome',
    runner: 'legendary',
    takes: [{ events: [CAPTURED(OK_LEGENDARY)] }],
    close: { reject: 'close refused' },
    advance: [500]
  }),
  poll({
    name: 'poll-close-failure-keeps-the-cancelled-outcome',
    runner: 'legendary',
    takes: [{ events: [CLOSED] }],
    close: { reject: 'close refused' },
    advance: [500]
  }),
  // ----- settling once -----
  poll({
    name: 'poll-captured-then-deadline-is-not-a-second-settle',
    runner: 'legendary',
    options: { deadlineMs: 1200, pollMs: 500 },
    takes: [{ events: [CAPTURED(OK_LEGENDARY)] }],
    advance: [500, 1000]
  }),
  poll({
    name: 'poll-window-closed-exactly-once-after-a-capture',
    runner: 'gog',
    url: GOG_LOGIN,
    takes: [{ events: [CAPTURED(OK_GOG)] }],
    advance: [500, 500, 500]
  }),
  poll({
    name: 'poll-late-capture-after-the-deadline-is-ignored',
    runner: 'legendary',
    options: { deadlineMs: 600, pollMs: 500 },
    takes: [{ events: [CAPTURED(OK_LEGENDARY)], delayMs: 700 }],
    advance: [500, 100, 700]
  }),
  poll({
    name: 'poll-late-error-after-the-deadline-is-ignored',
    runner: 'legendary',
    options: { deadlineMs: 600, pollMs: 500 },
    takes: [{ reject: 'too late', delayMs: 700 }],
    advance: [500, 100, 700]
  }),
  poll({
    name: 'poll-slow-take-events-skips-the-overlapping-ticks',
    runner: 'legendary',
    takes: [
      { events: [], delayMs: 1200 },
      { events: [CAPTURED(OK_LEGENDARY)] }
    ],
    advance: [500, 500, 500, 500, 500]
  }),
  // ----- the user agents, per OS -----
  ...(['darwin', 'win32', 'linux'] as const).flatMap((platform) =>
    (['legendary', 'gog', 'nile'] as const).map((runner) =>
      poll({
        name: `ua-${platform}-${runner}`,
        runner,
        platform,
        options: { deadlineMs: 600, pollMs: 500 },
        advance: [600]
      })
    )
  ),
  // ----- the GAMELIB_OAUTH_UA_<RUNNER> override (the length is logged, never the value) -----
  poll({
    name: 'ua-override-legendary',
    runner: 'legendary',
    env: { GAMELIB_OAUTH_UA_LEGENDARY: 'fixture-agent/1.0' },
    options: { deadlineMs: 600, pollMs: 500 },
    advance: [600]
  }),
  poll({
    name: 'ua-override-gog-on-darwin',
    runner: 'gog',
    platform: 'darwin',
    env: { GAMELIB_OAUTH_UA_GOG: 'fixture-agent/2.0 (gog)' },
    options: { deadlineMs: 600, pollMs: 500 },
    advance: [600]
  }),
  poll({
    name: 'ua-override-nile',
    runner: 'nile',
    env: { GAMELIB_OAUTH_UA_NILE: 'x' },
    options: { deadlineMs: 600, pollMs: 500 },
    advance: [600]
  }),
  poll({
    name: 'ua-override-value-keeps-its-whitespace',
    runner: 'legendary',
    env: { GAMELIB_OAUTH_UA_LEGENDARY: '  padded agent  ' },
    options: { deadlineMs: 600, pollMs: 500 },
    advance: [600]
  }),
  poll({
    name: 'ua-override-whitespace-only-uses-the-default',
    runner: 'gog',
    env: { GAMELIB_OAUTH_UA_GOG: '   ' },
    options: { deadlineMs: 600, pollMs: 500 },
    advance: [600]
  }),
  poll({
    name: 'ua-override-empty-uses-the-default',
    runner: 'nile',
    env: { GAMELIB_OAUTH_UA_NILE: '' },
    options: { deadlineMs: 600, pollMs: 500 },
    advance: [600]
  }),
  poll({
    name: 'ua-override-of-another-runner-is-ignored',
    runner: 'legendary',
    env: { GAMELIB_OAUTH_UA_GOG: 'fixture-agent/3.0' },
    options: { deadlineMs: 600, pollMs: 500 },
    advance: [600]
  })
]

/** The synthetic environment variables a case may set, cleared before and restored after each case. */
const UA_ENV_KEYS = [
  'GAMELIB_OAUTH_UA_LEGENDARY',
  'GAMELIB_OAUTH_UA_GOG',
  'GAMELIB_OAUTH_UA_NILE'
]

interface SeamScript {
  effects: Record<string, unknown>[]
  now: () => number
  open?: PollSpec['open']
  takes: TakeReply[]
  close?: PollSpec['close']
}

const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms))

function failure(reject: string, plainValue?: boolean): unknown {
  return plainValue ? reject : new Error(reject)
}

/** The fake seam: every call is a recorded effect; an unscripted cookie call rejects by name. */
function makeSeam(script: SeamScript): LoginWindowSeam {
  const unscripted = (name: string) => () =>
    Promise.reject(new Error(`unscripted seam call: ${name}`))
  return {
    open: async (url, options) => {
      script.effects.push({
        at: script.now(),
        open: { url, visible: options.visible, userAgent: options.userAgent }
      })
      const open = script.open ?? { label: 'oauth-capture-0' }
      if ('reject' in open) {
        throw failure(open.reject, open.plain)
      }
      if (open.delayMs) await sleep(open.delayMs)
      return open.label
    },
    takeEvents: async (label) => {
      script.effects.push({ at: script.now(), takeEvents: label })
      const reply = script.takes.shift() ?? { events: [] }
      if (reply.delayMs) await sleep(reply.delayMs)
      if ('reject' in reply) throw failure(reply.reject, reply.plain)
      return reply.events
    },
    close: (label) => {
      script.effects.push({ at: script.now(), close: label })
      return script.close
        ? Promise.reject(new Error(script.close.reject))
        : Promise.resolve(true)
    },
    cookies: unscripted('cookies'),
    cookiesForDomain: unscripted('cookiesForDomain'),
    clearCookies: unscripted('clearCookies'),
    clearStorage: unscripted('clearStorage')
  } as LoginWindowSeam
}

async function recordPoll(spec: PollSpec): Promise<Golden> {
  const loaded = spec.platform ? BY_PLATFORM[spec.platform] : BY_PLATFORM.linux
  const saved: Record<string, string | undefined> = {}
  for (const key of UA_ENV_KEYS) {
    saved[key] = process.env[key]
    delete process.env[key]
  }
  Object.assign(process.env, spec.env ?? {})
  jest.useFakeTimers({ doNotFake: ['setImmediate'] })
  const start = Date.now()
  const now = () => Date.now() - start
  const effects: Record<string, unknown>[] = []
  const spies = spyLogs(loaded, (line) => effects.push({ log: line }), now)
  const script: SeamScript = {
    effects,
    now,
    open: spec.open,
    takes: [...(spec.takes ?? [])],
    close: spec.close
  }
  const seam = makeSeam(script)
  try {
    let outcome: unknown = 'pending'
    const promise = loaded.capture.captureOAuthLogin(
      { loginWindowSeam: { getOrThrow: () => seam } },
      spec.runner,
      spec.url ?? LOGIN_URL,
      spec.options
    )
    void promise.then((value) => {
      outcome = value
      effects.push({ at: now(), settled: plain(value) })
    })
    for (const step of spec.advance) {
      await jest.advanceTimersByTimeAsync(step)
    }
    return {
      case: spec.name,
      input: plain({
        runner: spec.runner,
        url: spec.url ?? LOGIN_URL,
        platform: spec.platform ?? 'linux',
        env: spec.env ?? {},
        options: spec.options ?? null,
        open: spec.open ?? { label: 'oauth-capture-0' },
        takes: spec.takes ?? [],
        close: spec.close ?? null,
        advance: spec.advance
      }),
      effects: plain(effects),
      returned: plain(outcome),
      timersLeft: jest.getTimerCount()
    }
  } finally {
    jest.clearAllTimers()
    jest.useRealTimers()
    for (const spy of spies) spy.mockRestore()
    for (const key of UA_ENV_KEYS) {
      if (saved[key] === undefined) delete process.env[key]
      else process.env[key] = saved[key]
    }
  }
}

// ----- the handler's validation ------------------------------------------------------------------------------------------

const VALIDATE_CASES: ValidateSpec[] = [
  {
    name: 'validate-unknown-runner',
    args: [{ runner: 'steam', url: 'https://login.example.test/' }]
  },
  {
    name: 'validate-runner-missing',
    args: [{ url: 'https://login.example.test/' }]
  },
  { name: 'validate-no-params-at-all', args: [] },
  {
    name: 'validate-runner-not-a-string',
    args: [{ runner: 42, url: 'https://login.example.test/' }]
  },
  {
    name: 'validate-runner-empty-string',
    args: [{ runner: '', url: 'https://login.example.test/' }]
  },
  {
    name: 'validate-runner-is-checked-before-the-url',
    args: [{ runner: 'steam', url: 'http://insecure.example.test/' }]
  },
  {
    name: 'validate-url-http',
    args: [{ runner: 'legendary', url: 'http://login.example.test/' }]
  },
  { name: 'validate-url-empty', args: [{ runner: 'gog', url: '' }] },
  { name: 'validate-url-missing', args: [{ runner: 'nile' }] },
  { name: 'validate-url-not-a-string', args: [{ runner: 'nile', url: 7 }] },
  {
    name: 'validate-url-malformed',
    args: [{ runner: 'legendary', url: 'login.example.test' }]
  },
  {
    name: 'validate-url-other-scheme',
    args: [{ runner: 'gog', url: 'ftp://login.example.test/' }]
  },
  {
    name: 'validate-url-uppercase-scheme-is-https',
    args: [{ runner: 'legendary', url: 'HTTPS://login.example.test/' }],
    takes: [{ events: [CAPTURED(OK_LEGENDARY)] }],
    advance: [500]
  },
  {
    name: 'validate-valid-request-reaches-the-seam',
    args: [{ runner: 'legendary', url: 'https://login.example.test/start' }],
    takes: [{ events: [CAPTURED(OK_LEGENDARY)] }],
    advance: [500]
  },
  {
    name: 'validate-valid-request-extra-args-ignored',
    args: [{ runner: 'gog', url: GOG_LOGIN }, 'extra', 1],
    takes: [{ events: [CAPTURED(OK_GOG)] }],
    advance: [500]
  },
  {
    name: 'validate-valid-request-extra-fields-ignored',
    args: [{ runner: 'nile', url: GOG_LOGIN, code: 'ignored' }],
    takes: [{ events: [CAPTURED(NILE_OK)] }],
    advance: [500]
  },
  {
    name: 'validate-no-seam-installed-resolves-an-error',
    args: [{ runner: 'legendary', url: 'https://login.example.test/start' }],
    seamThrows: 'no login-window seam is installed'
  }
]

async function recordValidate(spec: ValidateSpec): Promise<Golden> {
  jest.useFakeTimers({ doNotFake: ['setImmediate'] })
  const start = Date.now()
  const now = () => Date.now() - start
  const effects: Record<string, unknown>[] = []
  const spies = spyLogs(DEFAULT, (line) => effects.push({ log: line }), now)
  const seam = makeSeam({ effects, now, takes: [...(spec.takes ?? [])] })
  const handlers = new Map<string, (...args: unknown[]) => unknown>()
  const savedEnv: Record<string, string | undefined> = {}
  for (const key of UA_ENV_KEYS) {
    savedEnv[key] = process.env[key]
    delete process.env[key]
  }
  try {
    registerOAuthLoginFlows({
      ipc: {
        handle: (channel: string, handler: (...args: unknown[]) => unknown) =>
          void handlers.set(channel, handler)
      } as unknown as Parameters<typeof registerOAuthLoginFlows>[0]['ipc'],
      loginWindowSeam: {
        getOrThrow: () => {
          if (spec.seamThrows) throw new Error(spec.seamThrows)
          return seam
        }
      }
    })
    const handler = handlers.get('oauthCaptureLogin')
    if (!handler) throw new Error('oauthCaptureLogin was not registered')
    let returned: unknown = 'pending'
    let rejected: string | null = null
    void Promise.resolve(handler({}, ...spec.args)).then(
      (value) => {
        returned = value
        effects.push({ at: now(), settled: plain(value) })
      },
      (error: unknown) => {
        rejected = messageOf(error)
      }
    )
    for (const step of spec.advance ?? [0]) {
      await jest.advanceTimersByTimeAsync(step)
    }
    return {
      case: spec.name,
      input: plain({
        channels: [...handlers.keys()],
        args: spec.args,
        seamThrows: spec.seamThrows ?? null,
        takes: spec.takes ?? [],
        advance: spec.advance ?? [0]
      }),
      effects: plain(effects),
      returned: plain(returned),
      rejected,
      timersLeft: jest.getTimerCount()
    }
  } finally {
    jest.clearAllTimers()
    jest.useRealTimers()
    for (const spy of spies) spy.mockRestore()
    for (const key of UA_ENV_KEYS) {
      if (savedEnv[key] === undefined) delete process.env[key]
      else process.env[key] = savedEnv[key]
    }
  }
}

// ----- the family -------------------------------------------------------------------------------------------------------

type Case = { name: string; record: () => Promise<Golden> | Golden }

const CASES: Case[] = [
  ...MATCH_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordMatch(spec)
  })),
  ...POLL_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordPoll(spec)
  })),
  ...VALIDATE_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordValidate(spec)
  }))
]

describe('the oauth_capture goldens', () => {
  const ids = CASES.map((entry) => entry.name)

  it('holds every case the recorder has', () => {
    syncManifest(FAMILY, ids, FLOOR, goldenOptions())
    assertManifest(FAMILY, ids, FLOOR, goldenOptions())
    expectEmptyCasesToFail(FAMILY, FLOOR, goldenOptions())
  })

  it.each(CASES)('$name', async (entry) => {
    const golden = await entry.record()
    // T-98.4-02: a log line carries a host, a label or a length, never a code or a full URL.
    for (const effect of golden.effects) {
      const line = (effect as { log?: { message: string } }).log?.message
      if (line === undefined) continue
      expect(line).not.toMatch(
        /code=|authorization_code|https?:\/\/[^\s/]+[/?]/
      )
    }
    writeOrCompareGolden(FAMILY, entry.name, golden, goldenOptions())
  })
})
