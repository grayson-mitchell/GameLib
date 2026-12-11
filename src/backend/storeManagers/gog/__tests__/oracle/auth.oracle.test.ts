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
import type { RequestRustInvoke } from 'backend/host'
import type { ManagerDeps } from 'backend/services/types'
import type { SignInProbeOutcomeMap } from 'common/signInState'

const FAMILY = 'auth'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const AUTH_FLOOR = 1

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
      settle: () => new Promise((resolve) => realSetImmediate(resolve))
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
  run: (ctx: RunCtx) => Promise<unknown>
}

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const CASES: AuthCase[] = [
  // The tracer: sign-in over the real auth-refresh transcript.
  {
    id: 'login--darwin--done',
    platform: 'darwin',
    entry: 'GOGUser.login',
    args: { code: '<TOKEN>' },
    seed: { authJson: true },
    replyNote: SIGN_IN_NOTE,
    runner: [
      {
        subcommand: 'auth',
        argv: ['--code', CODE_SENTINEL],
        reply: { transcript: transcriptFor('auth-refresh', 'darwin') }
      }
    ],
    http: [userDetailsStep('{"username":"<USERNAME>"}')],
    run: (ctx) => GOGUser.login(ctx.deps, CODE_SENTINEL)
  }
]

async function recordCase(c: AuthCase): Promise<void> {
  const authJsonSeed: Record<string, string> = c.seed.authJson
    ? { 'gog_store/auth.json': '{"placeholder":true}' }
    : {}
  await withGogOracleProfile(
    async (profile) => {
      if (c.seed.loggedIn) {
        profile.deps.stores.gog.configStore.set('isLoggedIn', true)
      }
      profile.scriptRunner(c.runner ?? [])
      profile.scriptHttp(c.http ?? [])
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
        authJson: { before: authBefore, after: existsSync(authJsonPath) }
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
