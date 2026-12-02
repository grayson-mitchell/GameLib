/**
 * The Steam QR sign-in oracle (90-05, D-14, D-10): `startQRLogin` and `pollQRLogin` recorded from
 * the real TypeScript state machine in `userSignIn.ts` before the Rust port (90-11) replaces it.
 * Each step records the exact reply object the renderer receives (D-15: the port returns identical
 * payloads), the Rust calls in order, the keyring calls with their times, the sign-in outcomes, the
 * config, and two things that no other list holds: `result.order`, one merged sequence of every Rust
 * channel, config write and outcome call (so "the token is written BEFORE the persona logon", 79
 * D-06, is a recorded order and not an assumption), and `result.state`, the sign-in session state
 * after the step.
 *
 * What the goldens pin (Pitfall 4): the token write before the persona logon; one finalise under
 * overlapping polls; the `done` poll that answers without a username first; three consecutive
 * status-read failures cancelling the flow; a newer attempt superseding an older one (its finalise
 * clears the stored token); a sign-out during finalise clearing the token and leaving `isLoggedIn`
 * unset and `userData` unwritten.
 *
 * The deps are the real ones: the Steam slot token store over `SidecarKeyringTokenStore`, a real
 * config store, a real `createSteamSignInState` with the boot's fire-and-forget cancel, and a real
 * `SteamUser` for the persona logon (`acquireAuthenticatedWithToken`), all over the harness's
 * scripted Rust seam. Only `setTimeout` is faked (the 1 s wait loop and the 5 s persona bound), so
 * time moves only when a case advances it and `atMs` is the recorded time.
 *
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-18 candidate
 * in the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import * as logger from 'backend/logger'
import type { RequestRustInvoke } from 'backend/host'
import { SidecarKeyringTokenStore } from 'backend/sidecar/keyringTokenStore'
import {
  pollQRLogin,
  startQRLogin,
  type UserSignInDeps
} from 'backend/storeManagers/steam/userSignIn'
import { createSteamSignInState } from 'backend/storeManagers/steam/userSignInState'
import {
  assertManifest,
  expectEmptyCasesToFail,
  recordStep,
  retiredCases,
  seedSteamConfig,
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

const FAMILY = 'signin_qr'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const SIGNIN_QR_FLOOR = 21

const TOKEN = 'fake-refresh-token-0001'
const ACCOUNT = 'synthetic-account'
const PERSONA = 'Synthetic Persona'
const STEAM_ID = '76561190000000001'
const FLOW_A = 'flow-qr-a'
const URL_A = 'https://s.team/q/1/synthetic-a'
const FLOW_B = 'flow-qr-b'
const URL_B = 'https://s.team/q/1/synthetic-b'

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

const waiting = (challengeUrl?: string) => ({
  status: 'waiting',
  ...(challengeUrl === undefined ? {} : { challengeUrl })
})

const doneStatus = (
  extra: { accountName?: string; steamId?: string } = {
    accountName: ACCOUNT,
    steamId: STEAM_ID
  }
) => ({ status: 'done', refreshToken: TOKEN, ...extra })

const qrStarted = (flowId: string, challengeUrl: string) => ({
  ok: true,
  flowId,
  challengeUrl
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
  /** Starts a QR sign-in attempt, recorded. */
  start(): Promise<unknown>
  /** One poll, recorded. */
  poll(): Promise<unknown>
  /** The raw calls, unrecorded: for a call a case holds in flight. */
  rawPoll(): ReturnType<typeof pollQRLogin>
  rawStart(): ReturnType<typeof startQRLogin>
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
  /** What a step's `order` holds so far (for an in-case assertion). */
  peekOrder(): readonly string[]
}

interface QrCase {
  id: string
  tag: GateTag
  /** Seeded into `steam_store/config.json`; `null` leaves the file absent. */
  config: Record<string, unknown> | null
  run(ctx: Ctx): Promise<void>
}

const SIGN_IN: GateTag = 'sign-in'

function qrCases(): QrCase[] {
  return [
    // -- the tracer: one QR sign-in from start to a finalised account -------------------------
    {
      id: 'signin_qr--start-poll-done',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [
          waiting(URL_A),
          waiting(URL_A),
          doneStatus()
        ])
        c.scriptFinalise({ personas: personasFor(PERSONA) })

        await c.start()
        await c.poll()
        await c.poll()
        // The `done` poll answers at once without a username: finalisation runs in the background.
        await c.poll()
        await c.pollUntilUsername()
        c.assertDrained()
      }
    },
    // -- start ----------------------------------------------------------------------------------
    {
      id: 'signin_qr--start-no-flow',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        // No flow, a flow without a challenge, a challenge without a flow: each answers an error.
        c.script('steamcm_signin_qr_start', [
          { ok: false },
          { ok: true, flowId: FLOW_A },
          { ok: true, challengeUrl: URL_A }
        ])
        await c.start()
        await c.start()
        await c.start()
        // No session: the poll answers the state's initial `waiting`.
        await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--start-rejects',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [
          new Rejects('rustInvoke timed out')
        ])
        await c.start()
        await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--start-twice-cancels-previous',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [
          qrStarted(FLOW_A, URL_A),
          qrStarted(FLOW_B, URL_B)
        ])
        c.script('steamcm_signin_status', [waiting(URL_A), waiting(URL_B)])
        await c.start()
        await c.poll()
        // The second start cancels flow A (fire and forget) before it asks for a new one.
        await c.start()
        await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--poll-without-start',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        await c.poll()
        await c.poll()
      }
    },
    // -- the challenge --------------------------------------------------------------------------
    {
      id: 'signin_qr--challenge-rotation-reported-once',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [
          waiting(URL_A),
          waiting(URL_B),
          waiting(URL_B),
          waiting(),
          waiting(URL_A)
        ])
        await c.start()
        // Same URL as the start: not reported. A new one: reported once. The same again, and a
        // status with no URL at all: not reported. A return to the first one: a change, reported.
        for (let i = 0; i < 5; i++) await c.poll()
        c.assertDrained()
      }
    },
    // -- status read failures -------------------------------------------------------------------
    {
      id: 'signin_qr--three-read-failures-cancel',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [
          new Rejects('rustInvoke timed out'),
          new Rejects('rustInvoke timed out'),
          new Rejects('rustInvoke timed out')
        ])
        await c.start()
        // Two failed reads still read as waiting; the third cancels the flow and fails the attempt.
        await c.poll()
        await c.poll()
        await c.poll()
        // The failure is sticky: no further status read.
        await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--two-read-failures-then-recover',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [
          new Rejects('rustInvoke timed out'),
          new Rejects('rustInvoke timed out'),
          waiting(URL_A),
          new Rejects('rustInvoke timed out'),
          new Rejects('rustInvoke timed out'),
          waiting(URL_B),
          doneStatus()
        ])
        c.scriptFinalise()
        await c.start()
        // One good read resets the count: two more failures still do not cancel the flow.
        for (let i = 0; i < 6; i++) await c.poll()
        await c.poll()
        await c.pollUntilUsername()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--flow-error-status',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [
          { status: 'error', reason: 'deadline', eresult: 84 }
        ])
        await c.start()
        await c.poll()
        // The error is sticky: the second poll reads no status.
        await c.poll()
        c.assertDrained()
      }
    },
    // -- the fences -----------------------------------------------------------------------------
    {
      id: 'signin_qr--superseded-by-newer',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [
          qrStarted(FLOW_A, URL_A),
          qrStarted(FLOW_B, URL_B)
        ])
        c.script('steamcm_signin_status', [doneStatus(), waiting(URL_B)])
        // Flow A's token write is held in flight while a newer attempt starts.
        const tokenWrite = gate()
        c.scriptFinalise({ keyringSet: () => tokenWrite.promise })
        await c.start()
        await c.poll()
        await c.start()
        tokenWrite.open(null)
        await c.step('token write lands', {}, { landed: true })
        // A's finalise found itself superseded: the token it just stored is cleared. B continues.
        await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--superseded-poll-answers-done-for-newer',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        const statusRead = gate()
        c.script('steamcm_signin_qr_start', [
          qrStarted(FLOW_A, URL_A),
          qrStarted(FLOW_B, URL_B)
        ])
        c.script('steamcm_signin_status', [() => statusRead.promise])
        c.scriptFinalise()
        await c.start()
        // A poll of flow A is in flight on its status read when a newer attempt starts.
        const pollA = c.rawPoll()
        await settle()
        await c.start()
        statusRead.open(doneStatus())
        await c.step('pollQRLogin across a newer start', {}, await pollA)
        // The superseded poll marked the shared QR state done: the newer attempt now reads done.
        await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--signout-during-finalise',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [doneStatus()])
        // The persona read is held in flight: the token is stored and isLoggedIn is written.
        const personas = gate()
        c.scriptFinalise({ personas: () => personas.promise })
        await c.start()
        await c.poll()
        await c.logout()
        personas.open(personasFor(PERSONA))
        await c.step('persona read lands', {}, { landed: true })
        // The sign-out wins: no userData is written and isLoggedIn is not left true.
        await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--signout-before-token-write-lands',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [doneStatus()])
        const tokenWrite = gate()
        c.scriptFinalise({ keyringSet: () => tokenWrite.promise })
        await c.start()
        await c.poll()
        // The sign-out's own clearToken runs before the held write lands.
        await c.logout()
        tokenWrite.open(null)
        await c.step('token write lands', {}, { landed: true })
        // The finalise clears the token again, and never writes isLoggedIn.
        await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--newer-attempt-after-commit-keeps-account',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [
          qrStarted(FLOW_A, URL_A),
          qrStarted(FLOW_B, URL_B)
        ])
        c.script('steamcm_signin_status', [doneStatus(), waiting(URL_B)])
        const personas = gate()
        c.scriptFinalise({ personas: () => personas.promise })
        await c.start()
        // Committed: the token is stored and isLoggedIn written, the persona read is held.
        await c.poll()
        await c.start()
        personas.open(personasFor(PERSONA))
        await c.step('persona read lands', {}, { landed: true })
        // A newer attempt does not undo an account that is already signed in: userData is written.
        await c.poll()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--overlapping-polls-finalise-once',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [doneStatus(), doneStatus()])
        c.scriptFinalise()
        await c.start()
        // Two polls in flight at once, both reading done.
        const replies = await Promise.all([c.rawPoll(), c.rawPoll()])
        await c.step('pollQRLogin x2 (concurrent)', { concurrent: 2 }, replies)
        await c.pollUntilUsername()
        c.assertDrained()
      }
    },
    // -- the username ---------------------------------------------------------------------------
    {
      id: 'signin_qr--done-without-username-first',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [doneStatus()])
        const personas = gate()
        c.scriptFinalise({ personas: () => personas.promise })
        await c.start()
        // The first done poll answers no username, and so does the next while finalise is pending.
        await c.poll()
        await c.poll()
        personas.open(personasFor(PERSONA))
        await c.pollUntilUsername()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--persona-timeout-fallback',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [doneStatus()])
        // The persona read never answers: it is bounded at 5000 ms.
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
      id: 'signin_qr--persona-acquire-refused',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [doneStatus()])
        // The persona logon is refused: the token is already stored (79 D-06), the name falls back.
        c.scriptFinalise({
          acquire: { ok: false, refusal: 'client-not-ready' }
        })
        await c.start()
        await c.poll()
        await c.pollUntilUsername()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--done-without-account-name-or-steam-id',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [doneStatus({})])
        // No account name, no persona name: 'Steam User'. The SteamID comes from the logon.
        c.scriptFinalise({ personas: personasFor(undefined) })
        await c.start()
        await c.poll()
        await c.pollUntilUsername()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--done-clears-credentials-missing',
      tag: SIGN_IN,
      // A latched `credentialsMissing` has no credential left to be missing once signed in.
      config: { credentialsMissing: true },
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [doneStatus()])
        c.scriptFinalise()
        await c.start()
        await c.poll()
        await c.pollUntilUsername()
        c.assertDrained()
      }
    },
    {
      id: 'signin_qr--token-write-fails-still-signs-in',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        c.script('steamcm_signin_qr_start', [qrStarted(FLOW_A, URL_A)])
        c.script('steamcm_signin_status', [doneStatus()])
        c.scriptFinalise({
          keyringSet: () => {
            throw new Error('keyring:unavailable:denied')
          }
        })
        await c.start()
        await c.poll()
        await c.pollUntilUsername()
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

/** Strings that must never reach a log line (the sign-in comment: refresh token, account name). */
const NEVER_LOGGED = [TOKEN, ACCOUNT] as const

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

async function runCase(c: QrCase): Promise<GoldenCase> {
  return withSteamSvcOracleProfile(async (p) => {
    const seedConfig = c.config === null ? null : seedSteamConfig(p, c.config)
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
                lastChallengeUrl: slot.lastChallengeUrl ?? null,
                readFailures: slot.readFailures ?? 0,
                finalising: slot.finalize !== undefined
              }
            : null,
          qr: session.signIn.getQrSessionState(),
          qrLastLogged: session.signIn.getQrLastLoggedStatus(),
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
        rawStart: () => startQRLogin(deps),
        rawPoll: () => pollQRLogin(deps),
        async start() {
          const reply = await startQRLogin(deps)
          await step('startQRLogin', {}, reply)
          return reply
        },
        async poll() {
          const reply = await pollQRLogin(deps)
          await step('pollQRLogin', {}, reply)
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
        },
        peekOrder: () => order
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
        seed: { config: seedConfig, metadata: null, files: {} },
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

describe('steam services oracle: signin_qr', () => {
  const cases = qrCases()
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
    writeOrCompareGolden(FAMILY, c.id, golden, MODE)
  })

  it('records the token write before the persona logon that carries it', async () => {
    const golden = await runCase(
      cases.find((c) => c.id === 'signin_qr--start-poll-done') as QrCase
    )
    const done = golden.steps.find(
      (s) =>
        s.op === 'pollQRLogin' &&
        (s.result as { reply: { status: string } }).reply.status === 'done'
    ) as GoldenStep
    const finalised = golden.steps
      .map((s) => (s.result as { order: string[] }).order)
      .flat()
    const set = finalised.indexOf('keyring_set')
    const acquire = finalised.indexOf('steamcm_session_acquire')
    expect(set).toBeGreaterThanOrEqual(0)
    expect(acquire).toBeGreaterThan(set)
    expect(done.keyring.map((k) => k.op)).toEqual(['set'])
    expect(done.keyring[0]?.value).toBe(TOKEN)
    expect(
      done.rust.find((r) => r.channel === 'steamcm_session_acquire')?.args
    ).toEqual([{ refreshToken: TOKEN, reason: 'login', logonId: 0 }])
    const last = golden.steps[golden.steps.length - 1] as GoldenStep
    const config = last.config as Record<string, unknown>
    expect(config.isLoggedIn).toBe(true)
    expect(config.userData).toEqual({ username: PERSONA, steamId: STEAM_ID })
  })

  /** The recorded golden of one case, for an assertion the plan's acceptance names. */
  const recorded = (id: string): Promise<GoldenCase> =>
    runCase(cases.find((c) => c.id === id) as QrCase)
  const allOutcomes = (g: GoldenCase) => g.steps.flatMap((s) => s.outcomes)
  const allKeyring = (g: GoldenCase) => g.steps.flatMap((s) => s.keyring)
  const finalConfig = (g: GoldenCase): Record<string, unknown> =>
    ((g.steps[g.steps.length - 1] as GoldenStep).config ?? {}) as Record<
      string,
      unknown
    >

  it('finalises once under overlapping polls', async () => {
    const g = await recorded('signin_qr--overlapping-polls-finalise-once')
    expect(allKeyring(g).filter((k) => k.op === 'set')).toHaveLength(1)
    expect(
      allOutcomes(g).filter((o) => o.call === 'noteSignInSucceeded')
    ).toHaveLength(1)
  })

  it('leaves no signed-in state after a sign-out during finalise', async () => {
    for (const id of [
      'signin_qr--signout-during-finalise',
      'signin_qr--signout-before-token-write-lands'
    ]) {
      const g = await recorded(id)
      const config = finalConfig(g)
      expect({ id, isLoggedIn: config.isLoggedIn }).toEqual({
        id,
        isLoggedIn: undefined
      })
      expect({ id, userData: config.userData }).toEqual({
        id,
        userData: undefined
      })
      // The token is cleared by the sign-out and, when its write lands late, once more.
      expect(
        allKeyring(g).filter((k) => k.op === 'delete').length
      ).toBeGreaterThanOrEqual(1)
    }
    const late = await recorded('signin_qr--signout-before-token-write-lands')
    expect(allKeyring(late).filter((k) => k.op === 'delete')).toHaveLength(2)
  })

  it('clears the token a superseded finalise stored', async () => {
    const g = await recorded('signin_qr--superseded-by-newer')
    expect(allKeyring(g).map((k) => k.op)).toEqual(['set', 'delete'])
    expect(finalConfig(g).isLoggedIn).toBeUndefined()
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    const ids = cases.map((c) => c.id)
    syncManifest(FAMILY, ids, SIGNIN_QR_FLOOR, MODE)
    assertManifest(FAMILY, ids, SIGNIN_QR_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, SIGNIN_QR_FLOOR)
  })
})
