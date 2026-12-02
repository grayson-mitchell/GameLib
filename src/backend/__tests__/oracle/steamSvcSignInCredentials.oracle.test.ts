/**
 * The Steam credential sign-in oracle (90-05, D-14, D-10): `startCredentialLogin`,
 * `pollCredentialLogin` and `submitSteamGuardCode` recorded from the real TypeScript state machine
 * in `userSignIn.ts` before the Rust port (90-11) replaces it. Each step records the exact reply
 * object the renderer receives (D-15), the Rust calls in order, the keyring calls with their times,
 * the sign-in outcomes, the config, `result.order` (one merged sequence of every Rust channel, config
 * write and outcome call) and `result.state` (the sign-in session state after the step).
 *
 * What the goldens pin (Pitfall 4): `guard_required` for an email code, a device code and an
 * approve-only account; the guard submit outcomes (`wrongCode` for eresult 65 and 88, `failed`,
 * `expired`, done); the code normalised by `trim().toUpperCase()`; the 1 s settle wait
 * (`RUST_WAIT_INTERVAL_MS`) and its 200-iteration bound (`RUST_WAIT_MAX_ITERATIONS`) under a faked
 * `setTimeout`, with each step's `atMs`; the persona fallback `'Steam User'`; `userData` written only
 * while not signed out; one finalise under overlapping polls; a poll that overlaps a guard submit's
 * wait and reads `finalizing`.
 *
 * T-90-12: the password and the guard code reach a Rust call and a step's `input` and nowhere else.
 * Every step asserts that no captured log line holds either, and a test scans each golden for the
 * password outside the `steamcm_signin_credentials_start` argument and the start step's input.
 *
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-18 candidate
 * in the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import * as logger from 'backend/logger'
import type { RequestRustInvoke } from 'backend/host'
import { SidecarKeyringTokenStore } from 'backend/sidecar/keyringTokenStore'
import {
  pollCredentialLogin,
  startCredentialLogin,
  submitSteamGuardCode,
  type UserSignInDeps
} from 'backend/storeManagers/steam/userSignIn'
import { createSteamSignInState } from 'backend/storeManagers/steam/userSignInState'
import {
  assertManifest,
  expectEmptyCasesToFail,
  recordStep,
  retiredCases,
  steamSvcGoldenMode,
  syncManifest,
  withSteamSvcOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenCase,
  type GoldenStep,
  type SteamSvcOracleProfile
} from 'backend/testUtils/steamServicesOracle/harness'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamUser } from 'backend/testUtils/testSteamUser'
import { createTestTokenStoreSlot } from 'backend/testUtils/testTokenStore'
import { RUST_STEAMCM_SIGNIN_CANCEL } from 'common/types/sidecarTransport'

const FAMILY = 'signin_credentials'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const SIGNIN_CREDENTIALS_FLOOR = 26

const ACCOUNT = 'synthetic-user'
const PASSWORD = 'fake-password-0001'
const TOKEN = 'fake-refresh-token-0001'
const PERSONA = 'Synthetic Persona'
const STEAM_ID = '76561190000000001'
const FLOW_A = 'flow-cred-a'
const FLOW_B = 'flow-cred-b'

// ---------------------------------------------------------------------------------------------
// Scripting helpers
// ---------------------------------------------------------------------------------------------

/** A scripted channel reply that rejects with this message. */
class Rejects {
  constructor(readonly message: string) {}
}

/**
 * Scripts `channel` with an ordered queue of replies: a value, a `Rejects`, or a function (its
 * result, possibly a promise, is the reply). The returned list is what is left unused.
 */
function queue(
  p: SteamSvcOracleProfile,
  channel: string,
  replies: unknown[]
): unknown[] {
  const left = [...replies]
  p.scriptRust(channel, (): unknown => {
    if (left.length === 0) {
      throw new Error(`${channel} called more than scripted`)
    }
    const next = left.shift()
    if (next instanceof Rejects) throw new Error(next.message)
    if (typeof next === 'function') return (next as () => unknown)()
    return next
  })
  return left
}

/** Lets fire-and-forget Rust calls and every promise hop settle before a step is closed. */
const settle = (): Promise<void> => new Promise((r) => setImmediate(r))

interface Gate<T = unknown> {
  promise: Promise<T>
  open(value: T): void
}

/** A promise a case opens by hand, so an in-flight call can be held where the case needs it. */
function gate<T = unknown>(): Gate<T> {
  let open!: (value: T) => void
  const promise = new Promise<T>((r) => {
    open = r
  })
  return { promise, open }
}

const waiting = () => ({ status: 'waiting' })

const doneStatus = (
  extra: { accountName?: string; steamId?: string } = {
    accountName: ACCOUNT,
    steamId: STEAM_ID
  }
) => ({ status: 'done', refreshToken: TOKEN, ...extra })

/** What `steamcm_signin_credentials_start` answers for a flow that needs a guard step. */
const guardRequired = (
  flowId: string,
  guardType: string | undefined,
  canApprove: boolean
) => ({
  ok: true,
  flowId,
  status: 'guardRequired',
  ...(guardType === undefined ? {} : { guardType }),
  canApprove
})

/** What it answers for a flow that is already waiting (no guard code needed). */
const flowWaiting = (flowId: string, canApprove?: boolean) => ({
  ok: true,
  flowId,
  status: 'waiting',
  ...(canApprove === undefined ? {} : { canApprove })
})

const personasFor = (name: string | undefined) => ({
  ok: true,
  result: {
    personas: { [STEAM_ID]: name === undefined ? {} : { player_name: name } }
  }
})

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

interface Ctx {
  p: SteamSvcOracleProfile
  /** `startCredentialLogin`, recorded. The 1 s settle wait is driven through the faked timers. */
  start(): Promise<unknown>
  /** `pollCredentialLogin`, recorded. */
  poll(): Promise<unknown>
  /** `submitSteamGuardCode`, recorded; the settle wait it may run is driven. */
  submit(code: string): Promise<unknown>
  /** The raw calls, unrecorded: for a call a case holds in flight. */
  rawPoll(): ReturnType<typeof pollCredentialLogin>
  rawSubmit(code: string): ReturnType<typeof submitSteamGuardCode>
  /** Closes a step: what was recorded since the last one, the order, the state, the config, the time. */
  step(op: string, input: unknown, reply: unknown): Promise<void>
  /** Moves the faked timers (and the date) forward, recorded as a `wait` step. */
  wait(ms: number): Promise<void>
  /** A full sign-out through the real `SteamUser.logout()`, recorded. */
  logout(): Promise<void>
  /** Polls after a wait until the username arrives (the 1 s cadence of a window's poll). */
  pollUntilUsername(max?: number): Promise<void>
  /** Scripts a channel with a queue and tracks it for `assertDrained`. */
  script(channel: string, replies: unknown[]): void
  /** Scripts the channels the finalise uses (token write, persona logon), with overrides. */
  scriptFinalise(o?: {
    keyringSet?: unknown
    acquire?: unknown
    personas?: unknown
  }): void
  /** Fails the case when a scripted queue was not used up (the script and the TS disagree). */
  assertDrained(): void
}

interface CredentialsCase {
  id: string
  tag: GateTag
  run(ctx: Ctx): Promise<void>
}

const SIGN_IN: GateTag = 'sign-in'

/** The guard submit outcomes that are not `wrongCode`, one case each. */
function guardFailureCases(): CredentialsCase[] {
  const start = [guardRequired(FLOW_A, 'email', false)]
  return [
    {
      id: 'signin_credentials--guard-wrong-code-65',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', start)
        c.script('steamcm_signin_guard_submit', [
          { ok: false, kind: 'eresult', eresult: 65 },
          { ok: true }
        ])
        c.script('steamcm_signin_status', [doneStatus()])
        c.scriptFinalise()
        await c.start()
        // A wrong email code leaves the flow in guardRequired: the next code is accepted.
        await c.submit('WRONG')
        await c.submit('RIGHT')
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--guard-wrong-code-88',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          guardRequired(FLOW_A, 'device', true)
        ])
        c.script('steamcm_signin_guard_submit', [
          { ok: false, kind: 'eresult', eresult: 88 },
          { ok: false, kind: 'eresult', eresult: 88 }
        ])
        await c.start()
        await c.submit('00000')
        await c.submit('11111')
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--guard-failed',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', start)
        c.script('steamcm_signin_guard_submit', [
          // An EResult that is not a wrong-code one, a kind that is not an EResult, no kind at
          // all, and a rejected call: each answers `failed` and leaves the flow as it was.
          { ok: false, kind: 'eresult', eresult: 2 },
          { ok: false, kind: 'transport' },
          { ok: false },
          new Rejects('rustInvoke timed out')
        ])
        await c.start()
        for (const code of ['AAAAA', 'BBBBB', 'CCCCC', 'DDDDD']) {
          await c.submit(code)
        }
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--guard-expired',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', start)
        c.script('steamcm_signin_guard_submit', [{ ok: true }])
        // The submit was accepted but the flow then ended in error while settling.
        c.script('steamcm_signin_status', [
          { status: 'error', reason: 'denied', eresult: 84 }
        ])
        await c.start()
        await c.submit('AAAAA')
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--guard-unknown-flow',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', start)
        c.script('steamcm_signin_guard_submit', [
          { ok: false, kind: 'unknownFlow' }
        ])
        // No session at all: expired without a Rust call.
        await c.submit('AAAAA')
        await c.start()
        // The flow is no longer known to Rust: expired.
        await c.submit('AAAAA')
        c.assertDrained()
      }
    }
  ]
}

function credentialsCases(): CredentialsCase[] {
  return [
    // -- start outcomes -------------------------------------------------------------------------
    {
      id: 'signin_credentials--start-error',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          { ok: false, reason: 'invalidCredentials', eresult: 5 },
          { ok: true, status: 'waiting' },
          { ok: true, flowId: FLOW_A, status: 'denied' },
          new Rejects('rustInvoke timed out')
        ])
        // A failure, a reply with no flow, a status that is neither guardRequired nor waiting, a
        // rejected call: each answers `error` and the credential state is `error`.
        for (let i = 0; i < 4; i++) await c.start()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--guard-required-email',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          guardRequired(FLOW_A, 'email', false)
        ])
        await c.start()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--guard-required-device',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          guardRequired(FLOW_A, 'device', true)
        ])
        await c.start()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--guard-required-unknown-type',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          guardRequired(FLOW_A, 'carrier-pigeon', false),
          guardRequired(FLOW_B, undefined, true)
        ])
        // An unknown or absent guard type answers no `codeType`.
        await c.start()
        await c.start()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--guard-required-approve-only',
      tag: SIGN_IN,
      async run(c) {
        // Waiting and approvable: no settle wait, the approval screen is shown at once.
        c.script('steamcm_signin_credentials_start', [
          flowWaiting(FLOW_A, true)
        ])
        c.script('steamcm_signin_status', [waiting(), doneStatus()])
        c.scriptFinalise()
        await c.start()
        await c.poll()
        await c.poll()
        await c.pollUntilUsername()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--start-twice-cancels-previous',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          guardRequired(FLOW_A, 'email', false),
          guardRequired(FLOW_B, 'device', false)
        ])
        await c.start()
        // The second start cancels flow A before it asks for a new one.
        await c.start()
        c.assertDrained()
      }
    },
    // -- the settle wait ------------------------------------------------------------------------
    {
      id: 'signin_credentials--no-guard-waiting-then-settle',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [flowWaiting(FLOW_A)])
        c.script('steamcm_signin_status', [waiting(), waiting(), doneStatus()])
        c.scriptFinalise()
        // Reads at 0, 1000 and 2000 ms; the third is done and finalises.
        await c.start()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--settle-timeout',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [flowWaiting(FLOW_A)])
        // Waiting for ever: 200 reads, 1 s apart, then the wait gives up.
        c.p.scriptRust('steamcm_signin_status', waiting())
        await c.start()
      }
    },
    {
      id: 'signin_credentials--settle-flow-error',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [flowWaiting(FLOW_A)])
        c.script('steamcm_signin_status', [
          waiting(),
          { status: 'error', reason: 'deadline', eresult: 84 }
        ])
        await c.start()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--settle-three-read-failures-cancel',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [flowWaiting(FLOW_A)])
        c.script('steamcm_signin_status', [
          new Rejects('rustInvoke timed out'),
          new Rejects('rustInvoke timed out'),
          new Rejects('rustInvoke timed out')
        ])
        // Two failed reads read as waiting (and the wait sleeps); the third cancels the flow.
        await c.start()
        c.assertDrained()
      }
    },
    // -- the guard submit -----------------------------------------------------------------------
    ...guardFailureCases(),
    {
      id: 'signin_credentials--guard-done-finalises',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          guardRequired(FLOW_A, 'email', false)
        ])
        c.script('steamcm_signin_guard_submit', [{ ok: true }])
        c.script('steamcm_signin_status', [doneStatus()])
        c.scriptFinalise()
        await c.start()
        await c.submit('KQM4F')
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--guard-code-normalised',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          guardRequired(FLOW_A, 'email', false)
        ])
        c.script('steamcm_signin_guard_submit', [
          { ok: false, kind: 'eresult', eresult: 65 }
        ])
        await c.start()
        // The code is trimmed and upper-cased before it reaches Rust.
        await c.submit(' ab12c ')
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--guard-submit-overlapping-poll',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          guardRequired(FLOW_A, 'email', false)
        ])
        c.script('steamcm_signin_guard_submit', [{ ok: true }])
        c.script('steamcm_signin_status', [doneStatus()])
        const personas = gate()
        c.scriptFinalise({ personas: () => personas.promise })
        await c.start()
        // The submit's wait reads done and is finalising (the persona read is held) when a poll lands:
        // the poll reads `finalizing` (no status call), and answers done without a username.
        const submitted = c.rawSubmit('KQM4F')
        await settle()
        await c.poll()
        personas.open(personasFor(PERSONA))
        await c.step('submitSteamGuardCode', { code: 'KQM4F' }, await submitted)
        await c.poll()
        c.assertDrained()
      }
    },
    // -- polling --------------------------------------------------------------------------------
    {
      id: 'signin_credentials--poll-without-start',
      tag: SIGN_IN,
      async run(c) {
        // The initial state: waiting. After a sign-out the credential state resets to `error`.
        await c.poll()
        await c.logout()
        await c.poll()
      }
    },
    {
      id: 'signin_credentials--poll-error-status',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          flowWaiting(FLOW_A, true)
        ])
        c.script('steamcm_signin_status', [
          { status: 'error', reason: 'denied', eresult: 84 }
        ])
        await c.start()
        await c.poll()
        // The error is sticky: the second poll reads no status.
        await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--poll-three-read-failures-cancel',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          flowWaiting(FLOW_A, true)
        ])
        c.script('steamcm_signin_status', [
          new Rejects('rustInvoke timed out'),
          new Rejects('rustInvoke timed out'),
          new Rejects('rustInvoke timed out')
        ])
        await c.start()
        for (let i = 0; i < 4; i++) await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--overlapping-polls-finalise-once',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          flowWaiting(FLOW_A, true)
        ])
        c.script('steamcm_signin_status', [doneStatus(), doneStatus()])
        c.scriptFinalise()
        await c.start()
        // Two polls in flight at once, both reading done: one token write, one outcome.
        const replies = await Promise.all([c.rawPoll(), c.rawPoll()])
        await c.step(
          'pollCredentialLogin x2 (concurrent)',
          { concurrent: 2 },
          replies
        )
        await c.pollUntilUsername()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--poll-done-without-username-first',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          flowWaiting(FLOW_A, true)
        ])
        c.script('steamcm_signin_status', [doneStatus()])
        const personas = gate()
        c.scriptFinalise({ personas: () => personas.promise })
        await c.start()
        await c.poll()
        await c.poll()
        personas.open(personasFor(PERSONA))
        await c.pollUntilUsername()
        c.assertDrained()
      }
    },
    // -- the profile ----------------------------------------------------------------------------
    {
      id: 'signin_credentials--persona-fallback-steam-user',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [flowWaiting(FLOW_A)])
        c.script('steamcm_signin_status', [doneStatus({})])
        // No account name and no persona name: 'Steam User'.
        c.scriptFinalise({ personas: personasFor(undefined) })
        await c.start()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--persona-timeout-fallback',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          flowWaiting(FLOW_A, true)
        ])
        c.script('steamcm_signin_status', [doneStatus()])
        // The persona read never answers: bounded at 5000 ms, the account name is used.
        c.scriptFinalise({ personas: () => new Promise(() => undefined) })
        await c.start()
        await c.poll()
        await c.wait(4999)
        await c.wait(1)
        await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_credentials--signout-before-userdata',
      tag: SIGN_IN,
      async run(c) {
        c.script('steamcm_signin_credentials_start', [
          flowWaiting(FLOW_A, true)
        ])
        c.script('steamcm_signin_status', [doneStatus()])
        // The persona read is held: the token is stored and isLoggedIn written.
        const personas = gate()
        c.scriptFinalise({ personas: () => personas.promise })
        await c.start()
        await c.poll()
        await c.logout()
        personas.open(personasFor(PERSONA))
        await c.step('persona read lands', {}, { landed: true })
        // userData is never written after a sign-out, and isLoggedIn is not left true.
        await c.poll()
        c.assertDrained()
      }
    }
  ]
}

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

const LOG_FUNCTIONS = [
  'logDebug',
  'logInfo',
  'logWarning',
  'logError',
  'logInfoSettled',
  'logErrorSettled',
  'logLine'
] as const

/**
 * Strings that must never reach a log line: the password (T-90-12), the guard codes the cases send
 * (as sent and as normalised), the refresh token and the account name (the sign-in comment).
 */
const NEVER_LOGGED = [
  PASSWORD,
  TOKEN,
  ACCOUNT,
  'AB12C',
  'ab12c',
  'KQM4F',
  'WRONG',
  'RIGHT'
] as const

/** Fakes `setTimeout`/`clearTimeout` only, from the pinned date: the wait loop and the persona bound. */
function fakeTimeouts(): void {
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
}

/** The iterations a drive may take: the wait's own cap (200) with room for the steps around it. */
const DRIVE_LIMIT = 260

/** Awaits `promise`, moving the faked clock 1 s whenever the call is parked on its wait. */
async function drive<T>(promise: Promise<T>): Promise<T> {
  let done = false
  void promise.then(
    () => {
      done = true
    },
    () => {
      done = true
    }
  )
  for (let i = 0; i < DRIVE_LIMIT && !done; i++) {
    await settle()
    if (done) break
    await jest.advanceTimersByTimeAsync(1000)
  }
  if (!done) throw new Error('the call never settled under the faked clock')
  return promise
}

async function runCase(c: CredentialsCase): Promise<GoldenCase> {
  return withSteamSvcOracleProfile(async (p) => {
    fakeTimeouts()

    let logged: string[] = []
    const spies = LOG_FUNCTIONS.map((name) =>
      jest.spyOn(logger, name).mockImplementation(((...args: unknown[]) => {
        logged.push(
          JSON.stringify(args, (_k, v: unknown) =>
            v instanceof Error ? `${v.name}: ${v.message}` : v
          )
        )
        return Promise.resolve()
      }) as never)
    )

    try {
      const order: string[] = []
      const note = (entry: string): void => void order.push(entry)

      // The Rust seam every part of the flow shares: each channel is noted, then answered.
      const ordered = ((channel: string, args: unknown[]) => {
        note(channel)
        return p.requestRustInvoke(channel as never, args as never)
      }) as unknown as RequestRustInvoke

      const session = {
        ...createTestSteamSession(),
        // The boot's state, with its fire-and-forget cancel for a flow a sign-out drops.
        signIn: createSteamSignInState({
          cancelRustFlow: (flowId) => {
            void ordered(RUST_STEAMCM_SIGNIN_CANCEL, [{ flowId }]).catch(
              () => undefined
            )
          }
        })
      }
      const resetSignIn = session.signIn.resetSignInState.bind(session.signIn)
      session.signIn.resetSignInState = () => {
        note('resetSignInState')
        resetSignIn()
      }

      const signIn = p.signIn
      const outcomes = signIn.outcomes as unknown as Record<
        string,
        (...a: unknown[]) => unknown
      >
      for (const call of ['noteSignInSucceeded', 'noteSignedOut']) {
        const inner = outcomes[call] as (...a: unknown[]) => unknown
        outcomes[call] = (...a) => {
          note(call)
          return inner(...a)
        }
      }

      const configStore = p.stores.steam.configStore as unknown as {
        set(key: string, value: unknown): unknown
        delete(key: string): unknown
      }
      const configSet = configStore.set.bind(configStore)
      configStore.set = (key, value) => {
        note(`config.set:${key}`)
        return configSet(key, value)
      }
      const configDelete = configStore.delete.bind(configStore)
      configStore.delete = (key) => {
        note(`config.delete:${key}`)
        return configDelete(key)
      }

      const tokenStore = createTestTokenStoreSlot(
        new SidecarKeyringTokenStore(ordered)
      )
      const user = createTestSteamUser({
        stores: p.stores,
        steamSession: session,
        signIn,
        tokenStore,
        sendFrontendMessage: (() => true) as never,
        rustInvoke: { requestRustInvoke: ordered }
      })
      const deps = {
        stores: p.stores,
        signIn,
        steamUser: user,
        requestRustInvoke: ordered,
        tokenStore,
        steamSession: session
      } as unknown as UserSignInDeps

      const stateView = () => {
        const slot = session.signIn.getSession()
        return {
          session: slot
            ? {
                flowId: slot.flowId,
                readFailures: slot.readFailures ?? 0,
                finalising: slot.finalize !== undefined
              }
            : null,
          qr: session.signIn.getQrSessionState(),
          cred: session.signIn.getCredSessionState(),
          signOutCount: session.signIn.getSignOutCount()
        }
      }

      // A dropped or abandoned flow is cancelled fire and forget; the answer is never read.
      p.scriptRust('steamcm_signin_cancel', { ok: true })

      const steps: GoldenStep[] = []
      const queues: Array<[string, unknown[]]> = []

      /** Closes a step after asserting that no log line made since the last step holds a secret. */
      const step: Ctx['step'] = async (op, input, reply) => {
        await settle()
        for (const secret of NEVER_LOGGED) {
          const leaked = logged.filter((line) => line.includes(secret))
          expect({ op, secret, leakedLogLines: leaked.length }).toEqual({
            op,
            secret,
            leakedLogLines: 0
          })
        }
        logged = []
        steps.push(
          recordStep(p, op, input, {
            reply,
            order: order.splice(0),
            state: stateView()
          })
        )
      }

      const ctx: Ctx = {
        p,
        rawPoll: () => pollCredentialLogin(deps),
        rawSubmit: (code) => submitSteamGuardCode(deps, code),
        async start() {
          const input = { accountName: ACCOUNT, password: PASSWORD }
          const reply = await drive(
            startCredentialLogin(deps, input.accountName, input.password)
          )
          await step('startCredentialLogin', input, reply)
          return reply
        },
        async poll() {
          const reply = await pollCredentialLogin(deps)
          await step('pollCredentialLogin', {}, reply)
          return reply
        },
        async submit(code) {
          const reply = await drive(submitSteamGuardCode(deps, code))
          await step('submitSteamGuardCode', { code }, reply)
          return reply
        },
        step,
        async wait(ms) {
          await settle()
          await jest.advanceTimersByTimeAsync(ms)
          await step('wait', { ms }, { waited: true })
        },
        async logout() {
          await user.logout()
          await step('logout', {}, { done: true })
        },
        async pollUntilUsername(max = 5) {
          for (let i = 0; i < max; i++) {
            await ctx.wait(1000)
            const reply = (await ctx.poll()) as {
              status: string
              username?: string
            }
            if (reply.status !== 'done' || reply.username !== undefined) return
          }
          throw new Error('the username never arrived')
        },
        script: (channel, replies) =>
          void queues.push([channel, queue(p, channel, replies)]),
        scriptFinalise: (o = {}) => {
          p.scriptRust('keyring_set', o.keyringSet ?? null)
          p.scriptRust('keyring_delete', null)
          p.scriptRust(
            'steamcm_session_acquire',
            o.acquire ?? { ok: true, leaseId: 1, steamId: STEAM_ID }
          )
          p.scriptRust('steamcm_licenses', { ok: true, result: [] })
          p.scriptRust('steamcm_personas', o.personas ?? personasFor(PERSONA))
          p.scriptRust('steamcm_session_release', { ok: true })
          p.scriptRust('steamcm_session_logout', { ok: true })
        },
        assertDrained: () => {
          for (const [channel, left] of queues) {
            expect({ channel, unused: left.length }).toEqual({
              channel,
              unused: 0
            })
          }
        }
      }

      await c.run(ctx)
      // The same check, over everything logged since the last step.
      for (const secret of NEVER_LOGGED) {
        expect(logged.filter((line) => line.includes(secret))).toEqual([])
      }
      return {
        family: FAMILY,
        case: c.id,
        tag: c.tag,
        platform: p.platform,
        seed: { config: null, metadata: null, files: {} },
        steps
      }
    } finally {
      for (const spy of spies) spy.mockRestore()
    }
  })
}

// ---------------------------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------------------------

/** Every string in `value`, with the path that holds it. */
function walkStrings(
  value: unknown,
  path: string,
  visit: (path: string, text: string) => void
): void {
  if (typeof value === 'string') visit(path, value)
  else if (Array.isArray(value)) {
    value.forEach((v, i) => walkStrings(v, `${path}[${i}]`, visit))
  } else if (value && typeof value === 'object') {
    for (const [k, v] of Object.entries(value)) {
      walkStrings(v, `${path}.${k}`, visit)
    }
  }
}

describe('steam services oracle: signin_credentials', () => {
  const cases = credentialsCases()
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
    writeOrCompareGolden(FAMILY, c.id, golden, MODE)
  })

  /** The recorded golden of one case, for an assertion the plan's acceptance names. */
  const recorded = (id: string): Promise<GoldenCase> =>
    runCase(cases.find((c) => c.id === id) as CredentialsCase)
  const sentCodes = (g: GoldenCase) =>
    g.steps.flatMap((s) =>
      s.rust
        .filter((r) => r.channel === 'steamcm_signin_guard_submit')
        .map((r) => (r.args[0] as { code: string }).code)
    )

  it('never records the password outside the start call and its step input', async () => {
    for (const c of cases) {
      const golden = await runCase(c)
      const where: string[] = []
      golden.steps.forEach((s, i) => {
        walkStrings(s, `steps[${i}]`, (path, text) => {
          if (text.includes(PASSWORD)) where.push(path)
        })
      })
      const allowed = golden.steps.flatMap((s, i) => [
        ...(s.op === 'startCredentialLogin'
          ? [`steps[${i}].input.password`]
          : []),
        ...s.rust.flatMap((r, j) =>
          r.channel === 'steamcm_signin_credentials_start'
            ? [`steps[${i}].rust[${j}].args[0].password`]
            : []
        )
      ])
      expect({ id: c.id, where: where.sort() }).toEqual({
        id: c.id,
        where: allowed.sort()
      })
    }
  })

  it('sends the guard code trimmed and upper-cased', async () => {
    const g = await recorded('signin_credentials--guard-code-normalised')
    expect(sentCodes(g)).toEqual(['AB12C'])
  })

  it('stops the settle wait at 200 reads, 200 000 ms in', async () => {
    const g = await recorded('signin_credentials--settle-timeout')
    const last = g.steps[g.steps.length - 1] as GoldenStep
    expect(last.atMs).toBeGreaterThanOrEqual(200_000)
    expect(
      last.rust.filter((r) => r.channel === 'steamcm_signin_status')
    ).toHaveLength(200)
    expect((last.result as { reply: unknown }).reply).toEqual({
      status: 'error'
    })
  })

  it('finalises once under overlapping polls', async () => {
    const g = await recorded(
      'signin_credentials--overlapping-polls-finalise-once'
    )
    expect(
      g.steps.flatMap((s) => s.keyring).filter((k) => k.op === 'set')
    ).toHaveLength(1)
    expect(
      g.steps
        .flatMap((s) => s.outcomes)
        .filter((o) => o.call === 'noteSignInSucceeded')
    ).toHaveLength(1)
  })

  it('writes no userData after a sign-out', async () => {
    const g = await recorded('signin_credentials--signout-before-userdata')
    const config = ((g.steps[g.steps.length - 1] as GoldenStep).config ??
      {}) as Record<string, unknown>
    expect(config.userData).toBeUndefined()
    expect(config.isLoggedIn).toBeUndefined()
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    const ids = cases.map((c) => c.id)
    syncManifest(FAMILY, ids, SIGNIN_CREDENTIALS_FLOOR, MODE)
    assertManifest(FAMILY, ids, SIGNIN_CREDENTIALS_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, SIGNIN_CREDENTIALS_FLOOR)
  })
})
