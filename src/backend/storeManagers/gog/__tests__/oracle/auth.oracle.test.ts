/**
 * The GOG auth oracle (92-08, D-13, D-18): what the deployed TypeScript does to sign a user in, keep and
 * refresh their credentials, probe the session, read their account and sign them out, recorded as
 * `golden/auth/<case>.json` in the `gamelib-gog` fixtures. 92-15 (credentials, probe, user details) and 92-17
 * (sign-in, sign-out) replay the goldens in `cargo test -p gamelib-gog --test golden_auth`.
 *
 * Every case drives the real static methods of `GOGUser` (and `probeGogSession`, and the real
 * `registerRunnerAuthFlows` for the channel cases) over the real `runRunnerCommand`, the real
 * `createRunnerAdapter`, the scripted transport of `gogOracle/scriptedRunner.ts`, the scripted HTTP of
 * `gogOracle/scriptedHttp.ts` and the scripted login window seam of the harness. No module is mocked: the spies
 * only record and pass every call through. Nothing is spawned, no network is reached and the case's HOME is a
 * fresh `createFakeHomeProfile()` (D-18).
 *
 * Replies. The sign-in cases reuse the real 92-05 `auth-refresh` transcript, because `gogdl auth --code` takes a
 * single-use code and has no real capture (D-05), and `replyNote` says so. The probe and credentials cases reply
 * with the real `auth-refresh`, `auth-cached`, `auth-expired` and `auth-network-down` transcripts and their
 * `--linux` and `--win32` twins. Every other reply is built here and labelled synthetic.
 *
 * The golden shape is
 *   { family, case, platform, entry, input, reply, runnerCalls, delivered, result, rust,
 *     threw, replyNote, timeline, logs, http, loginWindow, signIn, store, authJson }
 * (plus `verdicts`, only on a case that calls more than one verdict-returning method). 92-15 and 92-17 replay it,
 * so change it in both places or neither. `reply`, `runnerCalls` and `delivered` are aligned with each other.
 *   - `input`: `{ args, seed }`: what the entry was given (a multi-call case lists its `steps`, with clock
 *     offsets in ms) and what the profile was seeded with. The sign-in code is `<TOKEN>`.
 *   - `result`: what the entry returned (an array, one element per call, for a multi-call case), `null` when it
 *     returned nothing; `threw` is the error text or `null`.
 *   - `timeline`: one string per store, note, credential-cache, Rust, runner, login-window (seam method named) or
 *     HTTP call, in order, as `<event> | auth.json=present|absent | cache=fresh|empty`. Both states are sampled
 *     when the call is made, before it takes effect.
 *   - `logs`: every `backend/logger` line, `{ step, level, prefix, text }`, `step` being the timeline length when it
 *     was written. A JSON.parse failure is `<JSON_PARSE_ERROR excerpt=yes|no>` (the Node text and the stdout
 *     excerpt V8 quotes are kept out of the golden).
 *   - `http`: the exchanges in the shape Rust's `Replay` reads, with each `bodyFile` inlined as `body`.
 *   - `loginWindow`: the login window seam calls, `{ method, args }`; hosts and counts, never a cookie value.
 *   - `signIn`: `{ notes, pushed, epoch: { before, after, isCurrentAtEnd } }`: the notes the TS reported, the
 *     outcome frames it pushed and the gog session epoch (`isCurrentAtEnd`: a probe that captured the epoch at the
 *     start would still be allowed to latch).
 *   - `store`: `{ calls, after }`: the config store `set`, `delete` and `clear` calls and each cache's `clear`, and what is
 *     left afterwards (the config, the entry count of each cache, and whether the credential cache is fresh).
 *   - `authJson`: `{ before, after }`, whether gogdl's auth.json existed.
 *
 * The code guard. A sign-in runs on the sentinel below. The guard writes it as `<TOKEN>` in the one argv slot after
 * `--code`, and anywhere else throws `code leaked into <field>`. If it fires on a TS log, emit or answer, STOP:
 * that is a security finding.
 *
 * A recorded answer that looks wrong is kept as recorded (D-13). `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens
 * and the manifest; the default compares.
 */
// 92.1-14: the island's `GOGUser` calls `backend/utils`'s `clearCache`, which clears the GOG caches in Rust now. The recorder keeps
// replaying the TypeScript's store clears with its own copy of the old body until 92.1-16 deletes this file.
jest.mock('backend/utils', () => ({
  ...jest.requireActual('backend/utils'),
  clearCache: jest.requireActual('backend/testUtils/gogOracle/legacyClearCache')
    .legacyClearCache
}))

import { existsSync } from 'fs'
import axios, { type AxiosAdapter } from 'axios'
import * as logger from 'backend/logger'
import { axiosClient } from 'backend/utils'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  withGogOracleProfile,
  type GogOracleProfile,
  type LoginWindowScript,
  type OraclePlatform
} from 'backend/testUtils/gogOracle/harness'
import {
  subcommandOf,
  type RunnerScriptStep
} from 'backend/testUtils/gogOracle/scriptedRunner'
import type { HttpScriptStep } from 'backend/testUtils/gogOracle/scriptedHttp'
import { GOGUser } from 'backend/storeManagers/gog/user'
import { deriveGogPaths } from 'backend/storeManagers/gog/constants'
import { createSignInEpochs } from 'backend/signInProbe/sessionEpoch'
import { createSignInProbeOutcomes } from 'backend/signInProbe/outcomes'
import { createIpcRegistry } from 'backend/sidecar/ipcRegistry'
import {
  registerRunnerAuthFlows,
  type RunnerAuthFlowDeps
} from 'backend/sidecar/runnerAuthFlowRegistration'
import { createLoginWindowSeamSlot } from 'backend/login/loginWindowSeam'
import type { RequestRustInvoke } from 'backend/host'
import type { ManagerDeps } from 'backend/services/types'
import type { SignInProbeOutcomeMap } from 'common/signInState'
import type { GOGCredentials } from 'common/types/gog'

/**
 * The TypeScript GOG probe the goldens recorded, kept here: 92.1-12 moved the probe pass's GOG arm to Rust
 * (`signInProbe/runnerProbes.ts` `probeGogSession` now asks `gog_probe_session`), so the recorder carries its own copy of the
 * body it recorded until 92.1-16 deletes this file with the TypeScript it drives. `GOGUser` is imported lazily, as the probe did.
 */
async function probeGogSession(
  deps: Parameters<typeof GOGUser.getCredentialsWithVerdict>[0]
): Promise<'healthy' | 'expired' | 'unknown'> {
  try {
    const { GOGUser: user } = await import('backend/storeManagers/gog/user')
    return (await user.getCredentialsWithVerdict(deps)).verdict
  } catch {
    return 'unknown'
  }
}

const FAMILY = 'auth'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const AUTH_FLOOR = 49

/** The sign-in code every case runs on; the golden holds `<TOKEN>` in its place. */
const CODE_SENTINEL = 'gamelib-oracle-auth-code'

// ---------------------------------------------------------------------------------------------
// The code guard and the parse-error normaliser
// ---------------------------------------------------------------------------------------------

/**
 * Rewrites the sentinel to `<TOKEN>` in the argv slot after `--code` and throws `code leaked into <field>` when it is
 * anywhere else in the recorded case. `emits` is what the code under test sent to the renderer.
 */
function guardCode<T extends Record<string, unknown>>(
  body: T,
  emits: unknown
): T {
  const guarded: Record<string, unknown> = { ...body }
  const calls = guarded.runnerCalls
  if (Array.isArray(calls)) {
    guarded.runnerCalls = calls.map((call: { commandParts: string[] }) => ({
      ...call,
      commandParts: call.commandParts.map((part, index, all) =>
        part === CODE_SENTINEL && all[index - 1] === '--code' ? '<TOKEN>' : part
      )
    }))
  }
  for (const [field, value] of Object.entries(guarded)) {
    if (JSON.stringify(value)?.includes(CODE_SENTINEL)) {
      throw new Error(`code leaked into ${field}`)
    }
  }
  if (JSON.stringify(emits)?.includes(CODE_SENTINEL)) {
    throw new Error('code leaked into emits')
  }
  return guarded as T
}

/**
 * A JSON.parse failure is logged as `String(error)`, and V8 quotes the start of the text it could not parse. This keeps the
 * Node-version wording and that excerpt out of the golden: `yes` when the tail quotes at least 4 characters.
 */
function normaliseParseError(text: string): string {
  return text.replace(/SyntaxError: [\s\S]*$/, (tail) => {
    const quoted = /"([^"]*)"/.exec(tail)?.[1] ?? ''
    return `<JSON_PARSE_ERROR excerpt=${quoted.length >= 4 ? 'yes' : 'no'}>`
  })
}

// ---------------------------------------------------------------------------------------------
// The recorders (jest.spyOn only: each one passes the call through)
// ---------------------------------------------------------------------------------------------

type LogLevel = 'debug' | 'info' | 'warning' | 'error'

interface LogLine {
  step: number
  level: LogLevel
  prefix: string | null
  text: string
}

const LOGGER_FN = {
  debug: 'logDebug',
  info: 'logInfo',
  warning: 'logWarning',
  error: 'logError'
} as const

/** Replaces the `backend/logger` functions with recorders; returns the restore. The prefix is `prefix` of an options object too. */
function spyLogs(sink: LogLine[], stepOf: () => number): () => void {
  const spies = (Object.keys(LOGGER_FN) as LogLevel[]).map((level) => {
    const spy = jest.spyOn(logger, LOGGER_FN[level]) as jest.SpyInstance
    spy.mockImplementation(((message: unknown, second?: unknown) => {
      const prefix =
        typeof second === 'string'
          ? second
          : typeof second === 'object' &&
              second !== null &&
              typeof (second as { prefix?: unknown }).prefix === 'string'
            ? (second as { prefix: string }).prefix
            : null
      sink.push({
        step: stepOf(),
        level,
        prefix,
        text: Array.isArray(message) ? message.join(' ') : String(message)
      })
    }) as never)
    return spy
  })
  return () => {
    for (const spy of spies) spy.mockRestore()
  }
}

interface StoreCall {
  store: string
  op: 'set' | 'delete' | 'clear'
  key?: string
  value?: unknown
}

interface SignInNote {
  call: 'noteSignInSucceeded' | 'noteSignedOut'
  store: string
}

/** What a case's entry runs on. */
interface RunCtx {
  profile: GogOracleProfile
  /** The profile's deps with the real sign-in fence and outcome map and a timelined Rust seam. */
  deps: ManagerDeps
  /** Adds one timeline step. */
  step(event: string): void
  /** Lets the work a fire-and-forget call started settle. */
  settle(): Promise<void>
  /** The verdicts of the calls that return one, when a case makes more than one such call. */
  verdicts: string[]
}

interface Recording {
  ctx: RunCtx
  timeline: string[]
  logs: LogLine[]
  storeCalls: StoreCall[]
  signIn: {
    notes: SignInNote[]
    pushed: SignInProbeOutcomeMap[]
    epoch: { before: number; after: number; isCurrentAtEnd: boolean }
  }
  /** What is left in the stores. */
  snapshotStore(): Record<string, unknown>
  /** Fills in `epoch.after` and `epoch.isCurrentAtEnd`. */
  finish(): void
  restore(): void
}

const realSetImmediate = setImmediate

/** The member `name` of `target`, bound to it; throws when it is not a function. */
function bound(target: object, name: string): (...args: unknown[]) => unknown {
  const member = (target as Record<string, unknown>)[name]
  if (typeof member !== 'function') {
    throw new Error(`${name} is not a function on the recorded object`)
  }
  return (member as (...args: unknown[]) => unknown).bind(target)
}

/** Replaces `target[name]` with a spy that runs `before` with the arguments and then the original. */
function wrap(
  target: object,
  name: string,
  restores: Array<() => void>,
  before: (args: unknown[]) => void
): void {
  const original = bound(target, name)
  const spy = jest.spyOn(
    target as Record<string, (...args: unknown[]) => unknown>,
    name
  ) as unknown as jest.SpyInstance
  spy.mockImplementation(((...args: unknown[]) => {
    before(args)
    return original(...args)
  }) as never)
  restores.push(() => spy.mockRestore())
}

/** Builds the real sign-in fence, wraps the seams a case drives, and records them. */
function record(profile: GogOracleProfile): Recording {
  const timeline: string[] = []
  const logs: LogLine[] = []
  const storeCalls: StoreCall[] = []
  const notes: SignInNote[] = []
  const pushed: SignInProbeOutcomeMap[] = []
  const restores: Array<() => void> = []
  const authJsonPath = deriveGogPaths(profile.paths).gogdlAuthConfig

  const epochs = createSignInEpochs()
  const outcomes = createSignInProbeOutcomes({
    ipc: createIpcRegistry(),
    push: (_channel, payload) => {
      pushed.push(payload.outcomes)
    },
    epochs
  })
  const epochBefore = epochs.capture('gog')

  const sample = (): string =>
    `auth.json=${existsSync(authJsonPath) ? 'present' : 'absent'} | cache=${
      profile.deps.gogRuntime.credentials.getFresh() ? 'fresh' : 'empty'
    }`
  const step = (event: string): void => {
    timeline.push(`${event} | ${sample()}`)
  }

  restores.push(spyLogs(logs, () => timeline.length))

  // The store calls: the config store's writes and each cache's clear.
  const { gog } = profile.deps.stores
  const targets: Array<[string, object, Array<'set' | 'delete' | 'clear'>]> = [
    ['configStore', gog.configStore, ['set', 'delete', 'clear']],
    ['apiInfoCache', gog.apiInfoCache, ['clear']],
    ['libraryStore', gog.libraryStore, ['clear']],
    ['installInfoStore', gog.installInfoStore, ['clear']],
    ['achievementStore', gog.achievementStore, ['clear']]
  ]
  for (const [store, target, ops] of targets) {
    for (const op of ops) {
      wrap(target, op, restores, (args) => {
        const key = typeof args[0] === 'string' ? args[0] : undefined
        storeCalls.push({
          store,
          op,
          ...(key === undefined ? {} : { key }),
          ...(op === 'set'
            ? { value: profile.normaliseValue(structuredClone(args[1])) }
            : {})
        })
        step(`store.${store}.${op}${key === undefined ? '' : ` ${key}`}`)
      })
    }
  }

  // The credential cache.
  const { credentials } = profile.deps.gogRuntime
  for (const op of ['put', 'clear']) {
    wrap(credentials, op, restores, () => step(`credentials.${op}`))
  }

  // The sign-in notes.
  for (const call of ['noteSignInSucceeded', 'noteSignedOut'] as const) {
    wrap(outcomes, call, restores, (args) => {
      notes.push({ call, store: String(args[0]) })
      step(`signIn.${call} ${String(args[0])}`)
    })
  }

  // The runner call.
  wrap(profile.deps.commandRunner, 'callRunner', restores, (args) => {
    step(`runner ${subcommandOf(args[0] as string[])}`)
  })

  // The login window seam: each method, named.
  let seam: object | undefined
  try {
    seam = profile.deps.loginWindowSeam.getOrThrow()
  } catch {
    seam = undefined
  }
  if (seam) {
    for (const name of Object.keys(seam)) {
      wrap(seam, name, restores, () => step(`seam.${name}`))
    }
  }

  // HTTP: one step per request, the account id in the path as a placeholder. The scripted dispatcher answers it.
  const inner = axios.defaults.adapter as AxiosAdapter
  const timed: AxiosAdapter = (config) => {
    const url = new URL(axios.getUri(config))
    step(
      `http ${(config.method ?? 'get').toUpperCase()} ${url.host}${url.pathname.replace(
        /^\/users\/[^/]+/,
        '/users/<USER_ID>'
      )}`
    )
    return inner(config)
  }
  for (const defaults of [axios.defaults, axiosClient.defaults]) {
    const spy = jest.spyOn(
      defaults as unknown as Record<string, AxiosAdapter>,
      'adapter'
    ) as unknown as jest.SpyInstance
    spy.mockImplementation(timed as never)
    restores.push(() => spy.mockRestore())
  }

  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    step(`rust ${channel}`)
    return profile.rust.requestRustInvoke(channel as never, args as never)
  }) as unknown as RequestRustInvoke
  const deps: ManagerDeps = {
    ...profile.deps,
    signIn: { epochs, outcomes },
    requestRustInvoke
  }

  const signIn: Recording['signIn'] = {
    notes,
    pushed,
    epoch: { before: epochBefore, after: epochBefore, isCurrentAtEnd: true }
  }
  return {
    ctx: {
      profile,
      deps,
      step,
      settle: () => new Promise((resolve) => realSetImmediate(resolve)),
      verdicts: []
    },
    timeline,
    logs,
    storeCalls,
    signIn,
    snapshotStore: () => ({
      config: profile.normaliseValue(
        JSON.parse(JSON.stringify(gog.configStore.raw_store)) as unknown
      ),
      caches: {
        apiInfoCache: gog.apiInfoCache.entries().length,
        libraryStore: gog.libraryStore.entries().length,
        installInfoStore: gog.installInfoStore.entries().length,
        achievementStore: gog.achievementStore.entries().length
      },
      credentialCache: credentials.getFresh() ? 'fresh' : 'empty'
    }),
    finish() {
      signIn.epoch.after = epochs.capture('gog')
      signIn.epoch.isCurrentAtEnd = epochs.isCurrent('gog', epochBefore)
    },
    restore() {
      for (const restore of restores.reverse()) restore()
    }
  }
}

// ---------------------------------------------------------------------------------------------
// Replies
// ---------------------------------------------------------------------------------------------

/** The 92-05 transcript a platform's case replies with: darwin was captured, linux and win32 are its twins. */
const transcriptFor = (name: string, platform: OraclePlatform): string =>
  platform === 'darwin' ? name : `${name}--${platform}`

const REAL_NOTE = (name: string): string =>
  `the real 92-05 ${name} transcript of gogdl 1.3.0 (and its --linux and --win32 twins off macOS)`

const SIGN_IN_NOTE =
  'the real 92-05 auth-refresh transcript is reused: a sign-in code is single-use, so there is no real sign-in capture (D-05). The users.gog.com reply is synthetic'

/** A synthetic users.gog.com answer. The id is the transcript's `<USER_ID>`, percent-encoded as the TS builds the URL. */
const userDetailsStep = (body: string): HttpScriptStep => ({
  method: 'GET',
  url: 'https://users.gog.com/users/%3CUSER_ID%3E',
  status: 200,
  headers: { 'content-type': 'application/json' },
  body,
  synthetic: true
})

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

/** What a case's profile is seeded with, as the golden's `input.seed` records it. */
interface Seed {
  loggedIn?: boolean
  /** gogdl's auth.json, a placeholder file. */
  authJson?: boolean
  /** The stored account: `drifted` has a galaxy id other than the user id. */
  userData?: 'current' | 'drifted'
  /** The stored expiry flag. */
  expired?: boolean
  /** One entry in each of the four gog caches. */
  caches?: boolean
  /** A fresh credential cache. */
  credentialCache?: boolean
}

/** The credentials `gogdl auth` prints, every secret as `<TOKEN>` and the user id as `<USER_ID>`. */
const CREDENTIALS: GOGCredentials = {
  access_token: '<TOKEN>',
  expires_in: 3600,
  token_type: 'bearer',
  scope: '',
  session_id: '<TOKEN>',
  refresh_token: '<TOKEN>',
  user_id: '<USER_ID>',
  loginType: 0
}

interface AuthCase {
  /** `<entry>--<platform>--<variant>` */
  id: string
  platform: OraclePlatform
  /** The entry point under test, as the golden names it. */
  entry: string
  /** What the entry is given; the sign-in code is `<TOKEN>`. */
  args: Record<string, unknown>
  seed: Seed
  online?: boolean
  /** Which reply it is, in words: real transcript or synthetic. */
  replyNote: string
  runner?: readonly RunnerScriptStep[]
  http?: readonly HttpScriptStep[]
  /** Rust channels other than the runner call (the wiki cache clear). */
  rust?: Readonly<Record<string, (args: unknown[]) => unknown>>
  /** What answers the login window seam's methods. */
  seam?: LoginWindowScript
  run: (ctx: RunCtx) => Promise<unknown>
}

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

// ---------------------------------------------------------------------------------------------
// The channels: the real `registerRunnerAuthFlows`, over a two-method recording ipc
// ---------------------------------------------------------------------------------------------

type ChannelHandler = (...args: unknown[]) => unknown

/**
 * The two GOG channels `registerRunnerAuthFlows` no longer registers (92.1-13: `authGOG` and `logoutGOG` are native `gog` channels),
 * registered here with the bodies the sidecar had, so this recorder keeps replaying what the TypeScript did until 92.1-16 deletes it
 * (the `buildOracleLaunchHooks` precedent, 92.1-12). The guard's warning and the send's failure line are the removed ones, word for
 * word, so the recorded logs do not move.
 */
function registerRemovedGogChannels(
  handlers: Map<string, ChannelHandler>,
  listeners: Map<string, ChannelHandler>,
  deps: RunCtx['deps']
): void {
  handlers.set('authGOG', async (_event: unknown, ...args: unknown[]) => {
    const code = args[0]
    if (typeof code !== 'string' || code.length === 0) {
      logger.logWarning(
        '[runnerAuthFlowRegistration] authGOG rejected: code must be a non-empty string',
        logger.LogPrefix.Backend
      )
      return { status: 'error' }
    }
    return GOGUser.login(deps, code)
  })
  const logSendFailure = (error: unknown): void => {
    logger.logWarning(
      [
        '[runnerAuthFlowRegistration] logoutGOG failed:',
        error instanceof Error ? error.message : String(error)
      ],
      logger.LogPrefix.Backend
    )
  }
  listeners.set('logoutGOG', () => {
    try {
      const result: unknown = GOGUser.logout(deps)
      if (result && typeof (result as Promise<void>).catch === 'function') {
        ;(result as Promise<void>).catch(logSendFailure)
      }
    } catch (error) {
      logSendFailure(error)
    }
  })
}

/**
 * Registers the real auth channels over an ipc that records `handle` and `on`. The deps hold only the slots
 * the GOG arm reads (the others, `notifications` included, throw `unexpected <slot>` when read).
 */
function registerChannels(ctx: RunCtx): {
  handler(channel: string): ChannelHandler
  listener(channel: string): ChannelHandler
} {
  const handlers = new Map<string, ChannelHandler>()
  const listeners = new Map<string, ChannelHandler>()
  const d = ctx.deps
  const base: Record<string, unknown> = {
    ipc: {
      handle: (channel: string, fn: ChannelHandler) =>
        handlers.set(channel, fn),
      on: (channel: string, fn: ChannelHandler) => listeners.set(channel, fn)
    },
    appInfo: d.appInfo,
    dialogs: d.dialogs,
    sendFrontendMessage: d.sendFrontendMessage,
    appState: d.appState,
    stores: d.stores,
    managers: { library: d.libraryManagers },
    onlineMonitor: d.onlineMonitor,
    signIn: d.signIn,
    loginWindowSeam: d.loginWindowSeam,
    gogRuntime: d.gogRuntime,
    nileRuntime: d.nileRuntime,
    paths: d.paths,
    requestRustInvoke: d.requestRustInvoke
  }
  const strict = new Proxy(base, {
    get(target, slot) {
      if (typeof slot === 'string' && slot in target) return target[slot]
      throw new Error(`unexpected ${String(slot)}`)
    }
  })
  registerRunnerAuthFlows(strict as unknown as RunnerAuthFlowDeps)
  registerRemovedGogChannels(handlers, listeners, d)
  const pick =
    (from: Map<string, ChannelHandler>) =>
    (channel: string): ChannelHandler => {
      const found = from.get(channel)
      if (!found) throw new Error(`channel ${channel} was not registered`)
      return found
    }
  return { handler: pick(handlers), listener: pick(listeners) }
}

// ---------------------------------------------------------------------------------------------
// Case builders
// ---------------------------------------------------------------------------------------------

const AUTH_URL_ID = 'https://users.gog.com/users/%3CUSER_ID%3E'

/** A synthetic gogdl answer on stdout. */
const synthetic = (text: string, code = 0): RunnerScriptStep['reply'] => ({
  source: 'synthetic',
  chunks: [{ pipe: 'stdout', text }],
  exit: { code, signal: null }
})

const authStep = (
  name: string,
  platform: OraclePlatform,
  argv?: string[]
): RunnerScriptStep => ({
  subcommand: 'auth',
  ...(argv ? { argv } : {}),
  reply: { transcript: transcriptFor(name, platform) }
})

const authSynthetic = (
  reply: RunnerScriptStep['reply'],
  argv?: string[]
): RunnerScriptStep => ({
  subcommand: 'auth',
  ...(argv ? { argv } : {}),
  reply
})

const NETWORK_ERROR_STEP: HttpScriptStep = {
  method: 'GET',
  url: AUTH_URL_ID,
  networkError: true,
  synthetic: true
}

const loginDone = (platform: OraclePlatform): AuthCase => ({
  id: `login--${platform}--done`,
  platform,
  entry: 'GOGUser.login',
  args: { code: '<TOKEN>' },
  seed: { authJson: true },
  replyNote: SIGN_IN_NOTE,
  runner: [authStep('auth-refresh', platform, ['--code', CODE_SENTINEL])],
  http: [userDetailsStep('{"username":"<USERNAME>"}')],
  run: (ctx) => GOGUser.login(ctx.deps, CODE_SENTINEL)
})

/** A sign-in with a synthetic gogdl answer and the users.gog.com steps it reaches. */
const loginWith = (
  variant: string,
  reply: RunnerScriptStep['reply'],
  options: { http?: HttpScriptStep[]; seed?: Seed } = {}
): AuthCase => ({
  id: `login--darwin--${variant}`,
  platform: 'darwin',
  entry: 'GOGUser.login',
  args: { code: '<TOKEN>' },
  seed: options.seed ?? {},
  replyNote: 'synthetic gogdl answer (D-05)',
  runner: [authSynthetic(reply, ['--code', CODE_SENTINEL])],
  http: options.http ?? [],
  run: (ctx) => GOGUser.login(ctx.deps, CODE_SENTINEL)
})

const AUTH_REFRESH_STDOUT = JSON.stringify(CREDENTIALS)

const SIGN_IN_CASES: AuthCase[] = [
  ...PLATFORMS.map(loginDone),
  loginWith('gogdl-error', synthetic('{"error": true}\n')),
  loginWith('unparseable-stdout', synthetic('access_token=<TOKEN>\n')),
  {
    ...loginWith('user-details-network-error', {
      source: 'synthetic',
      chunks: [{ pipe: 'stdout', text: `${AUTH_REFRESH_STDOUT}\n` }],
      exit: { code: 0, signal: null }
    }),
    http: [NETWORK_ERROR_STEP]
  },
  {
    ...loginWith('user-details-no-username', {
      source: 'synthetic',
      chunks: [{ pipe: 'stdout', text: `${AUTH_REFRESH_STDOUT}\n` }],
      exit: { code: 0, signal: null }
    }),
    http: [userDetailsStep('{}')]
  },
  {
    ...loginWith('galaxy-id-drift', {
      source: 'synthetic',
      chunks: [{ pipe: 'stdout', text: `${AUTH_REFRESH_STDOUT}\n` }],
      exit: { code: 0, signal: null }
    }),
    seed: { userData: 'drifted' },
    http: [userDetailsStep('{"username":"<USERNAME>"}')]
  },
  ...(
    [
      ['auth-empty-code', ''],
      ['auth-non-string-code', 42]
    ] as const
  ).map(
    ([variant, code]): AuthCase => ({
      id: `channel--darwin--${variant}`,
      platform: 'darwin',
      entry: 'registerRunnerAuthFlows authGOG',
      args: { channel: 'authGOG', code },
      seed: {},
      replyNote: 'no gogdl call is made: the channel refuses the code first',
      run: (ctx) =>
        Promise.resolve(registerChannels(ctx).handler('authGOG')({}, code))
    })
  )
]

/** The steps of `credentials--darwin--ttl-boundary`: `expires_in` is 3600, so the cache is fresh for 3_540_000 ms. */
const TTL_STEPS = [
  { call: 'getCredentials', atMs: 0 },
  { call: 'getCredentials', atMs: 3_539_999 },
  { call: 'getCredentials', atMs: 3_540_000 }
] as const

const CREDENTIALS_CASES: AuthCase[] = [
  {
    id: 'credentials--darwin--cache-hit-after-login',
    platform: 'darwin',
    entry: 'GOGUser.login, then GOGUser.getCredentials',
    args: {
      steps: [
        { call: 'login', code: '<TOKEN>' },
        { call: 'getCredentials', atMs: 0 }
      ]
    },
    seed: {},
    replyNote: SIGN_IN_NOTE,
    runner: [authStep('auth-refresh', 'darwin', ['--code', CODE_SENTINEL])],
    http: [userDetailsStep('{"username":"<USERNAME>"}')],
    run: async (ctx) => {
      const login = await GOGUser.login(ctx.deps, CODE_SENTINEL)
      ctx.step('call getCredentials +0')
      return [login, await GOGUser.getCredentials(ctx.deps)]
    }
  },
  {
    id: 'credentials--darwin--ttl-boundary',
    platform: 'darwin',
    entry: 'GOGUser.getCredentials',
    args: { steps: TTL_STEPS },
    seed: { authJson: true },
    replyNote: REAL_NOTE('auth-refresh'),
    runner: [
      authStep('auth-refresh', 'darwin'),
      authStep('auth-refresh', 'darwin')
    ],
    run: async (ctx) => {
      const answers: unknown[] = []
      let at = 0
      for (const step of TTL_STEPS) {
        ctx.profile.advance(step.atMs - at)
        at = step.atMs
        ctx.step(`call ${step.call} +${step.atMs}`)
        answers.push(await GOGUser.getCredentials(ctx.deps))
      }
      return answers
    }
  },
  {
    id: 'credentials--darwin--single-flight',
    platform: 'darwin',
    entry:
      'GOGUser.getCredentialsWithVerdict x2 and GOGUser.getCredentials, started together',
    args: {
      steps: [
        { call: 'getCredentialsWithVerdict', atMs: 0 },
        { call: 'getCredentialsWithVerdict', atMs: 0 },
        { call: 'getCredentials', atMs: 0 }
      ]
    },
    seed: { authJson: true },
    replyNote: REAL_NOTE('auth-refresh'),
    runner: [authStep('auth-refresh', 'darwin')],
    run: async (ctx) => {
      ctx.step('call x3 together +0')
      const [first, second, third] = await Promise.all([
        GOGUser.getCredentialsWithVerdict(ctx.deps),
        GOGUser.getCredentialsWithVerdict(ctx.deps),
        GOGUser.getCredentials(ctx.deps)
      ])
      ctx.verdicts.push(first.verdict, second.verdict)
      return [first.credentials, second.credentials, third]
    }
  },
  {
    id: 'credentials--darwin--in-flight-clears',
    platform: 'darwin',
    entry: 'GOGUser.getCredentialsWithVerdict, twice in turn',
    args: {
      steps: [
        { call: 'getCredentialsWithVerdict', atMs: 0 },
        { call: 'getCredentialsWithVerdict', atMs: 0 }
      ]
    },
    seed: { authJson: true },
    replyNote: REAL_NOTE('auth-expired'),
    runner: [
      authStep('auth-expired', 'darwin'),
      authStep('auth-expired', 'darwin')
    ],
    run: async (ctx) => {
      const first = await GOGUser.getCredentialsWithVerdict(ctx.deps)
      const second = await GOGUser.getCredentialsWithVerdict(ctx.deps)
      return [first, second]
    }
  },
  {
    id: 'credentials--darwin--offline',
    platform: 'darwin',
    entry: 'GOGUser.getCredentialsWithVerdict',
    args: {},
    seed: { authJson: true },
    online: false,
    replyNote: 'no gogdl call is made: the app is offline',
    run: (ctx) => GOGUser.getCredentialsWithVerdict(ctx.deps)
  },
  {
    id: 'credentials--darwin--unparseable-stdout',
    platform: 'darwin',
    entry: 'GOGUser.getCredentialsWithVerdict',
    args: {},
    seed: { authJson: true },
    replyNote: 'synthetic gogdl answer (D-05)',
    runner: [authSynthetic(synthetic('access_token=<TOKEN>\n'))],
    run: (ctx) => GOGUser.getCredentialsWithVerdict(ctx.deps)
  }
]

/** The session probe over one real transcript, on each platform that has a twin. */
const probeOver = (
  variant: string,
  transcript: string,
  seed: Seed,
  platforms: readonly OraclePlatform[] = PLATFORMS
): AuthCase[] =>
  platforms.map((platform) => ({
    id: `probe--${platform}--${variant}`,
    platform,
    entry: 'probeGogSession',
    args: {},
    seed,
    replyNote: REAL_NOTE(transcript),
    runner: [authStep(transcript, platform)],
    run: (ctx: RunCtx) => probeGogSession(ctx.deps)
  }))

const probeSynthetic = (
  variant: string,
  reply: RunnerScriptStep['reply'],
  seed: Seed
): AuthCase => ({
  id: `probe--darwin--${variant}`,
  platform: 'darwin',
  entry: 'probeGogSession',
  args: {},
  seed,
  replyNote: 'synthetic gogdl answer (D-05)',
  runner: [authSynthetic(reply)],
  run: (ctx) => probeGogSession(ctx.deps)
})

/** The login window seam of a sign-out: the census sees `census` cookies, the clear reports `cleared`; a list answers each call in turn. */
function cookieSeam(
  census: number | number[] | Error,
  cleared: number | number[] | Error
): LoginWindowScript {
  const answer = (from: number | number[] | Error): (() => number) => {
    const queue = Array.isArray(from) ? [...from] : null
    return () => {
      if (from instanceof Error) throw from
      return queue ? (queue.shift() ?? 0) : (from as number)
    }
  }
  const seen = answer(census)
  const removed = answer(cleared)
  return {
    cookiesForDomain: () => ({ total: seen(), matched: [] }),
    clearCookies: () => removed()
  }
}

const SIGN_OUT_SEAM = cookieSeam(0, 0)

const PROBE_CASES: AuthCase[] = [
  ...probeOver('healthy', 'auth-refresh', { authJson: true }),
  ...probeOver('healthy-cached', 'auth-cached', { authJson: true }, ['darwin']),
  ...probeOver('expired', 'auth-expired', { authJson: true }),
  ...probeOver('network-down', 'auth-network-down', { authJson: true }),
  probeSynthetic('expired-without-auth-config', synthetic('null\n'), {}),
  probeSynthetic('aborted', { abort: true }, { authJson: true }),
  probeSynthetic(
    'runner-error',
    {
      source: 'synthetic',
      chunks: [{ pipe: 'stderr', text: 'synthetic gogdl failure\n' }],
      exit: { code: 1, signal: null }
    },
    { authJson: true }
  ),
  {
    id: 'probe--darwin--sign-out-while-in-flight',
    platform: 'darwin',
    entry: 'probeGogSession, then GOGUser.logout while it is in flight',
    args: {},
    seed: {
      loggedIn: true,
      authJson: true,
      userData: 'current',
      caches: true
    },
    replyNote: REAL_NOTE('auth-refresh'),
    runner: [authStep('auth-refresh', 'darwin')],
    rust: { info_wiki_cache_clear: () => null },
    seam: SIGN_OUT_SEAM,
    run: async (ctx) => {
      const probe = probeGogSession(ctx.deps)
      // Wait until the probe's `gogdl auth` is under way (it loads the user module first), so it really is in
      // flight when the sign-out starts. Each turn is one microtask; the bound only guards a hang.
      for (let turns = 0; ctx.profile.runnerCalls.length === 0; turns += 1) {
        if (turns > 1000) throw new Error('the probe never reached the runner')
        await Promise.resolve()
      }
      ctx.step('logout() called')
      const logout = GOGUser.logout(ctx.deps)
      ctx.step('logout() returned')
      const [verdict] = await Promise.all([probe, logout])
      return verdict
    }
  }
]

const USER_DETAILS_CASES: AuthCase[] = [
  {
    id: 'user-details--darwin--refresh-path',
    platform: 'darwin',
    entry: 'GOGUser.getUserDetails',
    args: {},
    seed: { loggedIn: true, authJson: true },
    replyNote: `${REAL_NOTE('auth-refresh')}; the users.gog.com reply is synthetic`,
    runner: [authStep('auth-refresh', 'darwin')],
    http: [userDetailsStep('{"username":"<USERNAME>"}')],
    run: (ctx) => GOGUser.getUserDetails(ctx.deps)
  },
  {
    id: 'user-details--darwin--offline',
    platform: 'darwin',
    entry: 'GOGUser.getUserDetails',
    args: {},
    seed: { loggedIn: true },
    online: false,
    replyNote: 'no gogdl call is made: the app is offline',
    run: (ctx) => GOGUser.getUserDetails(ctx.deps)
  },
  {
    id: 'user-details--darwin--not-logged-in',
    platform: 'darwin',
    entry: 'GOGUser.getUserDetails',
    args: {},
    seed: {},
    replyNote: 'no gogdl call is made: nobody is signed in',
    run: (ctx) => GOGUser.getUserDetails(ctx.deps)
  },
  {
    id: 'user-details--darwin--no-user-id',
    platform: 'darwin',
    entry: 'GOGUser.getUserDetails',
    args: { credentials: { access_token: '<TOKEN>', user_id: '' } },
    seed: { loggedIn: true },
    replyNote: 'no gogdl call is made: the credentials are passed in',
    run: (ctx) =>
      GOGUser.getUserDetails(ctx.deps, { access_token: '<TOKEN>', user_id: '' })
  },
  {
    id: 'user-details--darwin--http-401',
    platform: 'darwin',
    entry: 'GOGUser.getUserDetails',
    args: { credentials: { access_token: '<TOKEN>', user_id: '<USER_ID>' } },
    seed: { loggedIn: true },
    replyNote:
      'no gogdl call is made: the credentials are passed in. The users.gog.com reply is synthetic',
    http: [{ ...userDetailsStep('{}'), status: 401 }],
    run: (ctx) =>
      GOGUser.getUserDetails(ctx.deps, {
        access_token: '<TOKEN>',
        user_id: '<USER_ID>'
      })
  },
  ...(['absent', 'present'] as const).map(
    (variant): AuthCase => ({
      id: `is-logged-in--darwin--${variant}`,
      platform: 'darwin',
      entry: 'GOGUser.isLoggedIn',
      args: {},
      seed: { loggedIn: variant === 'present' },
      replyNote: 'no gogdl call is made: it reads the config store',
      run: (ctx) => Promise.resolve(GOGUser.isLoggedIn(ctx.deps))
    })
  )
]

// ---------------------------------------------------------------------------------------------
// Sign-out
// ---------------------------------------------------------------------------------------------

/** A signed-in profile: the account, the expiry flag, auth.json, the four caches and a fresh credential cache. */
const SIGNED_IN: Seed = {
  loggedIn: true,
  authJson: true,
  userData: 'current',
  expired: true,
  caches: true,
  credentialCache: true
}

const WIKI_CLEAR = { info_wiki_cache_clear: () => null } as const

/** Runs `GOGUser.logout` and pushes a `logout() returned` step before the await, which pins its synchronous prefix. */
const logoutTimed = async (
  ctx: RunCtx,
  deps: ManagerDeps = ctx.deps
): Promise<void> => {
  const done = GOGUser.logout(deps)
  ctx.step('logout() returned')
  await done
}

const logoutCase = (
  variant: string,
  options: {
    platform?: OraclePlatform
    seed?: Seed
    seam?: LoginWindowScript
    rust?: AuthCase['rust']
    entry?: string
    steps?: number
    run?: AuthCase['run']
    note?: string
  }
): AuthCase => {
  const platform = options.platform ?? 'darwin'
  return {
    id: `logout--${platform}--${variant}`,
    platform,
    entry: options.entry ?? 'GOGUser.logout',
    args: options.steps ? { steps: options.steps } : {},
    seed: options.seed ?? SIGNED_IN,
    replyNote:
      options.note ??
      'no gogdl call is made: a sign-out only clears local state',
    rust: options.rust ?? WIKI_CLEAR,
    seam: options.seam,
    run: options.run ?? ((ctx) => logoutTimed(ctx))
  }
}

const LOGOUT_CASES: AuthCase[] = [
  logoutCase('cookies-cleared', { seam: cookieSeam(3, 3) }),
  logoutCase('clear-removes-nothing', { seam: cookieSeam(3, 0) }),
  logoutCase('clean-jar', { seam: cookieSeam(0, 0) }),
  logoutCase('census-fails', {
    seam: cookieSeam(new Error('census unavailable'), 3)
  }),
  logoutCase('clear-throws', {
    seam: cookieSeam(3, new Error('clear unavailable'))
  }),
  logoutCase('seam-missing', {
    run: (ctx) =>
      logoutTimed(ctx, {
        ...ctx.deps,
        loginWindowSeam: createLoginWindowSeamSlot()
      })
  }),
  logoutCase('wiki-clear-rejects', {
    seam: cookieSeam(3, 3),
    rust: {
      info_wiki_cache_clear: () => {
        throw new Error('wiki clear refused')
      }
    }
  }),
  logoutCase('auth-config-absent', {
    seed: { ...SIGNED_IN, authJson: false },
    seam: cookieSeam(3, 3)
  }),
  logoutCase('twice', {
    seam: cookieSeam([3, 0], [3, 0]),
    entry: 'GOGUser.logout, twice in turn',
    steps: 2,
    run: async (ctx) => {
      await logoutTimed(ctx)
      await logoutTimed(ctx)
    }
  }),
  ...(['linux', 'win32'] as const).map((platform) =>
    logoutCase('no-cookie-step', { platform, seam: cookieSeam(3, 3) })
  ),
  {
    ...logoutCase('logout-send', {
      entry: 'registerRunnerAuthFlows logoutGOG',
      seam: cookieSeam(3, 3),
      run: async (ctx) => {
        registerChannels(ctx).listener('logoutGOG')()
        ctx.step('logoutGOG listener returned')
        await ctx.settle()
      }
    }),
    id: 'channel--darwin--logout-send'
  }
]

const CASES: AuthCase[] = [
  ...SIGN_IN_CASES,
  ...CREDENTIALS_CASES,
  ...PROBE_CASES,
  ...USER_DETAILS_CASES,
  ...LOGOUT_CASES
]

function seedProfile(profile: GogOracleProfile, seed: Seed): void {
  const { configStore, apiInfoCache, libraryStore, installInfoStore } =
    profile.deps.stores.gog
  const { achievementStore } = profile.deps.stores.gog
  if (seed.loggedIn) configStore.set('isLoggedIn', true)
  if (seed.expired) configStore.set('expired', true)
  if (seed.userData) {
    configStore.set('userData', {
      userId: '<USER_ID>',
      username: '<USERNAME>',
      galaxyUserId:
        seed.userData === 'drifted' ? '<GALAXY_USER_ID>' : '<USER_ID>'
    })
  }
  if (seed.caches) {
    apiInfoCache.set('seeded', {} as never)
    libraryStore.set('games', [])
    installInfoStore.set('seeded', {} as never)
    achievementStore.set('seeded', [])
  }
  if (seed.credentialCache) {
    profile.deps.gogRuntime.credentials.put(CREDENTIALS)
  }
}

async function recordCase(c: AuthCase): Promise<void> {
  const authJsonSeed: Record<string, string> = c.seed.authJson
    ? { 'gog_store/auth.json': '{"placeholder":true}' }
    : {}
  await withGogOracleProfile(
    async (profile) => {
      seedProfile(profile, c.seed)
      profile.scriptRunner(c.runner ?? [])
      profile.scriptHttp(c.http ?? [])
      if (c.rust) profile.scriptRust(c.rust)
      if (c.seam) profile.scriptLoginWindow(c.seam)
      const authJsonPath = deriveGogPaths(profile.paths).gogdlAuthConfig
      const authBefore = existsSync(authJsonPath)

      const recording = record(profile)
      let result: unknown = null
      let threw: string | null = null
      try {
        result = (await c.run(recording.ctx)) ?? null
      } catch (error) {
        threw = String(error)
      } finally {
        recording.finish()
        recording.restore()
      }
      profile.rust.expectAllConsumed()
      profile.http.expectAllConsumed()

      const recorded = profile.takeRecorded()
      const body = {
        family: FAMILY,
        case: c.id,
        platform: c.platform,
        entry: c.entry,
        input: { args: c.args, seed: c.seed },
        reply: recorded.replies,
        runnerCalls: recorded.runnerCalls,
        delivered: recorded.delivered,
        result: JSON.parse(JSON.stringify(result)) as unknown,
        rust: recorded.rust,
        threw,
        replyNote: c.replyNote,
        timeline: recording.timeline.map((line) => profile.normalise(line)),
        logs: recording.logs.map((line) => ({
          ...line,
          text: normaliseParseError(profile.normalise(line.text))
        })),
        http: recorded.http.map((exchange) => {
          const { bodyFile, ...response } = exchange.response
          return {
            ...exchange,
            response: {
              ...response,
              ...(bodyFile === undefined
                ? {}
                : {
                    body: profile.http.bodies.get(bodyFile)?.toString('utf8')
                  })
            }
          }
        }),
        loginWindow: recorded.loginWindow,
        signIn: recording.signIn,
        store: {
          calls: recording.storeCalls,
          after: recording.snapshotStore()
        },
        authJson: { before: authBefore, after: existsSync(authJsonPath) },
        ...(recording.ctx.verdicts.length > 0
          ? { verdicts: recording.ctx.verdicts }
          : {})
      }
      writeOrCompareGolden(
        FAMILY,
        c.id,
        guardCode(
          { ...body, input: profile.normaliseValue(body.input) },
          profile.emits
        )
      )
    },
    {
      platform: c.platform,
      online: c.online ?? true,
      seedFiles: authJsonSeed
    }
  )
}

describe('golden/auth: what the TS does to sign in, refresh and sign out', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, AUTH_FLOOR)
    assertManifest(FAMILY, ids, AUTH_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, AUTH_FLOOR)
  })

  it('every case names its platform in its id', () => {
    for (const c of CASES) {
      expect(PLATFORMS).toContain(c.platform)
      expect(c.id.split('--')[1]).toBe(c.platform)
    }
  })

  it('the code guard writes the argv slot as <TOKEN> and throws anywhere else', () => {
    const call = (commandParts: string[]) => ({
      commandParts,
      runner: { name: 'gog' }
    })
    const ok = guardCode(
      {
        runnerCalls: [call(['auth', '--code', CODE_SENTINEL])],
        logs: []
      },
      []
    )
    expect(ok.runnerCalls).toEqual([call(['auth', '--code', '<TOKEN>'])])
    expect(() =>
      guardCode({ runnerCalls: [call(['auth', CODE_SENTINEL])], logs: [] }, [])
    ).toThrow('code leaked into runnerCalls')
    expect(() =>
      guardCode({ runnerCalls: [], logs: [`code ${CODE_SENTINEL}`] }, [])
    ).toThrow('code leaked into logs')
    expect(() => guardCode({ runnerCalls: [] }, [CODE_SENTINEL])).toThrow(
      'code leaked into emits'
    )
  })

  it('a JSON.parse failure keeps neither the Node wording nor the excerpt', () => {
    const parse = (text: string): string => {
      try {
        JSON.parse(text)
        return ''
      } catch (error) {
        return `parse failed, error ${String(error)}`
      }
    }
    expect(normaliseParseError(parse('access_token=<TOKEN>'))).toBe(
      'parse failed, error <JSON_PARSE_ERROR excerpt=yes>'
    )
    expect(normaliseParseError(parse(''))).toBe(
      'parse failed, error <JSON_PARSE_ERROR excerpt=no>'
    )
    expect(normaliseParseError('nothing to rewrite')).toBe('nothing to rewrite')
  })
})
