/**
 * Phase 49 (49-08, R3): the one bounded boot probe pass.
 *
 * Five probes (Epic, GOG, Amazon, Humble, Steam) run in PARALLEL inside one
 * window of `SIGN_IN_PROBE_BOUND_MS` (D-02). The pass starts AFTER the
 * `READY_SENTINEL` write and only once the sidecar is online (R3, SPEC "READY
 * first"), and re-runs only on a later non-online -> online edge (D-03). It is
 * single-flight: a transition during a running pass queues at most one re-run,
 * so passes never overlap (RESEARCH Pitfall 7). It runs nothing on sign-in, a
 * Steam trigger, Library mount, navigation or a timer, and no renderer channel
 * can start one (P3, T-49-23).
 *
 * Writes go ONLY through `applySignInVerdict` (49-04), an outcome is recorded
 * only when that verdict was not `stale`, and the outcome map is published
 * immediately after that store's own recorded outcome -- not batched to the
 * end of the pass (D-08, revised 2026-10-10: a mid-session `cleared` verdict
 * on a fast store must not wait on a slower sibling probe in the same pass;
 * see `.planning/debug/resolved/stale-signin-row-remount.md`). A `stale` or
 * errored verdict records nothing, so it publishes nothing. This module never
 * touches AppSettings (D-10, T-49-25).
 *
 * D-01: the bound is exactly Rust's `KEYRING_READ_TIMEOUT`
 * (`src-tauri/src/main.rs:3079`), the floor REQ-34.4.1-GAP-11 names. The
 * sidecar's own 60 s `RUST_INVOKE_TIMEOUT_MS` is the CEILING for a keyring
 * invoke, not the bound. A probe that has not resolved at the bound yields
 * `unknown`, which never writes (P1): a timeout is not evidence of a signed-out
 * store.
 *
 * D-04: one code path on every platform and build. This module reads no env var
 * except the `JEST_WORKER_ID` test-worker guard and branches on neither the
 * platform nor `NODE_ENV`. The dev-build Keychain prompts belong to
 * `GAMELIB_DEV_SECRET_VAULT=1`, not to this module.
 *
 * D-20: `meta/sidecarStartupSmoke.cjs` (30 s) measures a COLD profile, where
 * nothing is logged in and nothing is probed. On a warm local profile a run can
 * exceed 30 s only because a bounded probe is still draining toward its 45 s
 * abort. That is not fixed by shortening the bound.
 *
 * Sidecar exit contract -- every handle the pass creates, and what bounds it:
 *   - first-run `setImmediate` (only if already online): `.unref?.()` at
 *     creation, fires once.
 *   - per-probe bound timer: `.unref?.()` at creation, `clearTimeout` in
 *     `finally`.
 *   - runner child (`legendary status`, `gogdl auth`, `nile list-updates`):
 *     `callRunner` does not `unref()` it, so it is in-flight work and is
 *     bounded here: at the bound the pass calls
 *     `aborts.call(SIGN_IN_PROBE_ABORT_IDS[store])`. Epic's and GOG's run is
 *     Rust's now (91.1-12, 92.1-12); the registry forwards the id it does not
 *     hold to Rust, which ends the run under it.
 *   - `keyring_get` invoke (Steam): rides the sidecar RPC timer, which
 *     is already `unref()`'d; bounded by Rust's 45 s and the 60 s invoke
 *     ceiling, and the pass resolves `unknown` at the bound.
 *   - `humble_sign_in_probe` invoke (Humble, 94-29): the same transport timer.
 *     Rust reads the session, issues its own bounded request and applies the
 *     verdict, so the pass resolves `unknown` at the bound and writes nothing.
 *   - connectivity listener: an `EventEmitter` listener holds no libuv handle.
 * There is no `setInterval` and no re-run timer; exit stays by event-loop drain
 * at stdin EOF.
 *
 * Logging carries store ids, outcome labels and elapsed milliseconds only --
 * never a token, cookie, captured runner output or error text (T-49-24).
 */
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { AbortRegistry } from 'backend/utils/aborthandler/aborthandler'
import { legendaryIsLoggedIn } from 'backend/legendaryrust/auth'
import type { RequestRustInvoke } from 'backend/host'
import {
  humbleSignInView,
  probeHumbleSignIn
} from 'backend/humbleshortcuts/humbleSignIn'
import type { SteamSessionShim } from 'backend/storeManagers/steam/session/sessionShim'
import type { SignInProbeOutcome, SignInStore } from 'common/signInState'
import { SIGN_IN_STORES } from 'common/signInState'
import { isStore } from 'common/storeCapabilities'
import type { SignInProbeOutcomes } from './outcomes'
import {
  probeGogSession,
  probeLegendarySession,
  probeNileSession,
  SIGN_IN_PROBE_ABORT_IDS
} from './runnerProbes'
import type { GogProbeAnswer } from './runnerProbes'
import type { SignInEpochs } from './sessionEpoch'
import { applySignInVerdict } from './verdict'
import type {
  SignInVerdictDeps,
  SignInVerdictResult,
  VerdictStore
} from './verdict'
import type { ManagerDeps, Stores } from 'backend/services/types'

/**
 * The single bound for every store's probe. Exactly Rust's
 * `KEYRING_READ_TIMEOUT` (`src-tauri/src/main.rs:3079`): the floor
 * REQ-34.4.1-GAP-11 names. The sidecar's 60 s `RUST_INVOKE_TIMEOUT_MS` is the
 * ceiling for a keyring invoke, not the bound.
 */
export const SIGN_IN_PROBE_BOUND_MS = 45_000

/**
 * What Rust answers a probe whose verdict it applies itself (Humble, 94-29, D-24): the outcome, and whether the
 * verdict was applied (`false` when a sign-in or a sign-out landed while the probe ran).
 */
interface RustVerdictAnswer {
  outcome: SignInProbeOutcome
  applied: boolean
}

export interface SignInProbeRegistration {
  /**
   * The store's own logged-in flag; a store that is not logged in is not probed. Epic answers a promise (Rust owns its
   * `user.json`, 91.2-12); a throw or a rejection counts as signed out for that pass.
   */
  isLoggedIn: () => boolean | Promise<boolean>
  probe: () => Promise<SignInProbeOutcome>
  /** Set for spawn-based probes: aborted at the bound so the child cannot outlive it. */
  abortId?: string
  /**
   * Set for a store whose verdict Rust applies (Humble, 94-29, D-24). The pass uses it instead of `probe`, records the
   * outcome and writes nothing itself: `applied: false`, or a moved epoch, is stale and records nothing.
   */
  probeVerdict?: () => Promise<RustVerdictAnswer>
  /**
   * Set for a store whose session counter is Rust's (GOG, 92.1-12). The pass uses it instead of `probe` and fences the
   * verdict with the epoch it answers as well as its own counter: an older epoch than the newest seen is stale and writes
   * nothing. An `undefined` epoch leaves the Rust fence out and keeps the pass's own.
   */
  probeEpoch?: () => Promise<GogProbeAnswer>
}

export interface SignInProbePassDeps {
  registrations: Record<SignInStore, SignInProbeRegistration>
  /** The five store families the verdict reads and writes. */
  stores: SignInVerdictDeps['stores']
  /** The boot's shared epoch fence and outcome map (D-66.3-13). */
  epochs: Pick<SignInEpochs, 'capture' | 'isCurrent' | 'observeExternal'>
  outcomes: Pick<SignInProbeOutcomes, 'record' | 'publish'>
  /** The boot-owned abort registry the bound aborts a probe's runner child through (66.4-13). */
  aborts: Pick<AbortRegistry, 'call'>
  sendFrontendMessage: SignInVerdictDeps['sendFrontendMessage']
}

/** The collaborators `createSignInProbePass` is built over, one pair per boot. */
export interface SignInProbePassCollaborators {
  epochs: SignInProbePassDeps['epochs']
  outcomes: SignInProbePassDeps['outcomes']
}

/** What the real registrations read: the managers the Rust-less probes still drive and the five families (66.1, R3). */
export interface SignInProbeDeps {
  libraryManagers: Pick<ManagerDeps['libraryManagers'], 'legendary' | 'nile'>
  stores: Pick<Stores, SignInStore>
  aborts: Pick<AbortRegistry, 'call'>
  /** The boot-owned Steam session; the probe reads the keyring slot only, never the CM (D-66.3-16). */
  steamUser: Pick<SteamSessionShim, 'isLoggedIn' | 'probeCredentialPresence'>
  /** The Rust transport the Humble probe is made over (94-29, D-24): Rust reads the session and applies the verdict. */
  requestRustInvoke: RequestRustInvoke
  onlineMonitor: Pick<
    ManagerDeps['onlineMonitor'],
    'isOnline' | 'onConnectivityChange'
  >
  sendFrontendMessage: SignInVerdictDeps['sendFrontendMessage']
}

const OUTCOMES: readonly SignInProbeOutcome[] = [
  'healthy',
  'expired',
  'unknown'
]

/**
 * Rust's `{ outcome, applied }` answer, narrowed. Anything else is a failed probe: it rejects, which the bound turns
 * into `unknown` (never a write).
 */
async function probeHumbleVerdict(
  deps: Pick<SignInProbeDeps, 'requestRustInvoke'>
): Promise<RustVerdictAnswer> {
  const answer = await probeHumbleSignIn(deps, 'boot-probe')
  if (typeof answer === 'object' && answer !== null) {
    const { outcome, applied } = answer as Record<string, unknown>
    if (
      typeof applied === 'boolean' &&
      OUTCOMES.some((known) => known === outcome)
    ) {
      return { outcome: outcome as SignInProbeOutcome, applied }
    }
  }
  throw new Error('humble sign-in probe answered an unexpected shape')
}

export function createSignInProbePassDeps(
  deps: SignInProbeDeps,
  collaborators: SignInProbePassCollaborators
): SignInProbePassDeps {
  return {
    stores: deps.stores,
    epochs: collaborators.epochs,
    outcomes: collaborators.outcomes,
    aborts: deps.aborts,
    sendFrontendMessage: deps.sendFrontendMessage,
    registrations: {
      legendary: {
        isLoggedIn: () => legendaryIsLoggedIn(deps).then(Boolean),
        probe: () => probeLegendarySession(deps),
        abortId: SIGN_IN_PROBE_ABORT_IDS.legendary
      },
      // 92.1-12 (D-22): Rust runs the `gogdl auth` and classifies it (`gog_probe_session`), bounded here by the abort id
      // `gogdl-get-credentials`; the signed-in flag is the store read `GOGUser.isLoggedIn` made (the store stays to 92.2).
      gog: {
        isLoggedIn: () =>
          Boolean(deps.stores.gog.configStore.get_nodefault('isLoggedIn')),
        probe: async () => (await probeGogSession(deps)).outcome,
        probeEpoch: () => probeGogSession(deps),
        abortId: SIGN_IN_PROBE_ABORT_IDS.gog
      },
      nile: {
        // 92.3-18: the signed-in flag is the config store's `userData`, read here as `NileUser.isLoggedIn` read it (that module
        // is deleted with the TypeScript nile manager; this whole pass goes in 92.3-19).
        isLoggedIn: () =>
          Boolean(deps.stores.nile.configStore.get_nodefault('userData')),
        // 92.3-18: the router has no `runRunnerCommand`, so this reads `unknown` (see `NileProbeRunner`); gone with the pass in 92.3-19.
        probe: () =>
          probeNileSession(
            deps as unknown as Parameters<typeof probeNileSession>[0]
          ),
        abortId: SIGN_IN_PROBE_ABORT_IDS.nile
      },
      // 94-29 (D-24): Rust's Humble owner reads the session, decides and APPLIES the verdict; the pass reads the
      // signed-in flag from the view and records the outcome. D-15: the read carries `trigger=boot-probe`.
      humble: {
        isLoggedIn: () => humbleSignInView.isLoggedIn(),
        probe: async () => (await probeHumbleVerdict(deps)).outcome,
        probeVerdict: () => probeHumbleVerdict(deps)
      },
      // D-14, D-21: credential presence only -- never opens the Steam CM.
      steam: {
        isLoggedIn: () => Boolean(deps.steamUser.isLoggedIn()),
        probe: () => deps.steamUser.probeCredentialPresence()
      }
    }
  }
}

/**
 * Races `run` against the bound. Returns `unknown` when `run` rejects, throws,
 * or has not settled by the bound, and ALSO when it settled at or after the
 * bound: the boundary is decided by elapsed time, not by which side of the race
 * happened to win (RESEARCH Pattern 3), so a probe resolving exactly at the
 * bound is `unknown` on every scheduler.
 *
 * `onBound` runs once, only if the bound timer fires first. The timer is
 * `unref()`'d at creation and cleared in `finally`.
 */
export async function boundedSignInProbe(
  run: () => Promise<SignInProbeOutcome>,
  onBound: () => void
): Promise<SignInProbeOutcome> {
  const startedAt = Date.now()
  let boundTimer: ReturnType<typeof setTimeout> | undefined
  let boundFired = false

  const bound = new Promise<SignInProbeOutcome>((resolve) => {
    boundTimer = setTimeout(() => {
      boundFired = true
      try {
        onBound()
      } catch {
        // Aborting is best-effort; the bound still resolves `unknown`.
      }
      resolve('unknown')
    }, SIGN_IN_PROBE_BOUND_MS)
    boundTimer.unref?.()
  })

  let settledAfterMs = 0
  const settled = (async (): Promise<SignInProbeOutcome> => {
    try {
      return await run()
    } catch {
      return 'unknown'
    } finally {
      settledAfterMs = Date.now() - startedAt
    }
  })()

  try {
    const outcome = await Promise.race([settled, bound])
    if (boundFired || settledAfterMs >= SIGN_IN_PROBE_BOUND_MS) {
      return 'unknown'
    }
    return outcome
  } finally {
    clearTimeout(boundTimer)
  }
}

/** The stores whose verdict the pass writes itself: every one but Humble, whose verdict is Rust's (94-29). */
function verdictStoreOf(store: SignInStore): VerdictStore {
  if (isStore(store, 'humble')) {
    throw new Error('the humble verdict is applied by Rust')
  }
  return store as VerdictStore
}

/**
 * The stores that answer signed in. Every store is asked at once and awaited; one that throws or rejects (Epic before
 * the Rust context is ready) counts as signed out for this pass only, and the other stores still probe.
 */
async function loggedInStores(
  deps: SignInProbePassDeps
): Promise<SignInStore[]> {
  const answers = await Promise.all(
    SIGN_IN_STORES.map(async (store) => {
      try {
        return Boolean(await deps.registrations[store].isLoggedIn())
      } catch {
        return false
      }
    })
  )
  return SIGN_IN_STORES.filter((_store, index) => answers[index])
}

/**
 * One pass: probe every logged-in store in parallel; each store applies,
 * records and publishes its own outcome the instant it is known, so a fast
 * store's verdict reaches the renderer without waiting on a slower sibling.
 */
export async function runSignInProbePass(
  deps: SignInProbePassDeps
): Promise<void> {
  const stores = await loggedInStores(deps)
  logInfo(
    `[signInProbe] pass started stores=${stores.join(',')}`,
    LogPrefix.Backend
  )

  const labels = await Promise.all(
    stores.map(async (store) => {
      const registration = deps.registrations[store]
      // Captured before the probe starts: a sign-in that completes while it is
      // in flight moves the epoch and the verdict is refused (T-49-10).
      const epoch = deps.epochs.capture(store)
      const startedAt = Date.now()

      // A Rust-applied verdict (Humble) says whether it landed; the answer is read once the probe settles.
      let rustApplied: boolean | undefined
      // The Rust epoch a GOG probe answered, read once it settles (92.1-12). A bound that fires first leaves it unset.
      let rustEpoch: number | undefined
      const verdictProbe = registration.probeVerdict
      const epochProbe = registration.probeEpoch
      let run = registration.probe
      if (verdictProbe) {
        run = async (): Promise<SignInProbeOutcome> => {
          const answer = await verdictProbe()
          rustApplied = answer.applied
          return answer.outcome
        }
      } else if (epochProbe) {
        run = async (): Promise<SignInProbeOutcome> => {
          const answer = await epochProbe()
          rustEpoch = answer.epoch
          return answer.outcome
        }
      }
      const outcome = await boundedSignInProbe(run, () => {
        logInfo(`[signInProbe] ${store} bound reached`, LogPrefix.Backend)
        if (registration.abortId) {
          deps.aborts.call(registration.abortId)
        }
      })
      logInfo(
        `[signInProbe] ${store} outcome=${outcome} elapsed=${Date.now() - startedAt}ms`,
        LogPrefix.Backend
      )

      let result: SignInVerdictResult
      try {
        if (verdictProbe) {
          // Rust already wrote (or declined to write) the verdict. Stale when it says so, or when the TS fence moved
          // (a sign-in frame landed). A bound that fired recorded no answer: `unknown`, which never writes.
          result =
            rustApplied === false || !deps.epochs.isCurrent(store, epoch)
              ? 'stale'
              : 'unchanged'
        } else if (
          rustEpoch !== undefined &&
          !deps.epochs.observeExternal(store, rustEpoch)
        ) {
          // The verdict belongs to a Rust session an answer the pass has already seen replaced: nothing is written.
          result = 'stale'
        } else {
          result = applySignInVerdict(
            deps,
            verdictStoreOf(store),
            outcome,
            epoch
          )
        }
      } catch {
        // A failed store write must not fail the pass; nothing is recorded.
        return `${store}:error`
      }
      if (result === 'stale') {
        return `${store}:stale`
      }
      deps.outcomes.record(store, outcome)
      // Publish per-store, immediately: a fast store's own verdict must reach
      // the renderer without waiting for slower siblings in the same pass
      // (F-49-R1-2 -- a stale Library sign-in row persisted ~70s behind a
      // once-per-pass publish gated on the slowest probe).
      deps.outcomes.publish()
      return `${store}:${outcome}`
    })
  )

  logInfo(
    `[signInProbe] pass complete outcomes=${labels.join(',')}`,
    LogPrefix.Backend
  )
}

export interface SignInProbePass {
  /**
   * Single-flight request. While a pass is in flight this only sets a flag; the pass runs once more
   * when it settles, however many requests arrived.
   */
  request(deps?: SignInProbePassDeps): void
  /**
   * Registration only: one connectivity listener and, if already online, one `unref()`'d immediate.
   * Called once from `init()` after the READY write.
   *
   * Under jest it does nothing unless `allowInTestWorker` is set, because many suites call `init()`
   * with logged-in fixtures and must never run real probes (the Block C precedent).
   */
  start(
    slice: SignInProbeDeps,
    options?: {
      allowInTestWorker?: boolean
      deps?: SignInProbePassDeps
      /**
       * A promise that settles (it never needs to resolve to anything) once everything the first pass reads has been
       * seeded: the Humble signed-in view, 94-29 (D-24). Every request the pass starts waits for it, so the pass never
       * decides a store is signed out before its flag has arrived. It is the seed's own promise, bounded by the
       * transport's timer, and `start` itself stays registration only.
       */
      whenReady?: Promise<unknown>
    }
  ): void
}

/**
 * One pass owner per boot (D-05, D-66.3-13). passInFlight / rerunPending / started / lastStatus /
 * configuredDeps are closure fields, so two instances never share a single-flight latch.
 */
export function createSignInProbePass(
  collaborators: SignInProbePassCollaborators
): SignInProbePass {
  let passInFlight = false
  let rerunPending = false
  let started = false
  let lastStatus: string | undefined
  let configuredDeps: SignInProbePassDeps | undefined

  function request(
    deps: SignInProbePassDeps | undefined = configuredDeps
  ): void {
    // Nothing can run before `start` has built the deps. Callers can fire early (a sign-in event
    // ahead of the boot step), so this stays a no-op, but a loud one: a silent drop made a lost
    // request look like a pass that found nothing (C-WR-5).
    if (!deps) {
      logWarning(
        '[signInProbe] requestSignInProbePass() before the boot step started the pass; ignored',
        LogPrefix.Backend
      )
      return
    }
    if (passInFlight) {
      rerunPending = true
      return
    }
    passInFlight = true
    void runSignInProbePass(deps)
      .catch(() => {
        // Never reject out of a fire-and-forget pass; per-probe failures are
        // already `unknown`.
      })
      .finally(() => {
        passInFlight = false
        if (rerunPending) {
          rerunPending = false
          request(deps)
        }
      })
  }

  function start(
    slice: SignInProbeDeps,
    options: {
      allowInTestWorker?: boolean
      deps?: SignInProbePassDeps
      whenReady?: Promise<unknown>
    } = {}
  ): void {
    if (
      process.env.JEST_WORKER_ID !== undefined &&
      !options.allowInTestWorker
    ) {
      return
    }
    if (started) {
      return
    }
    started = true
    configuredDeps =
      options.deps ?? createSignInProbePassDeps(slice, collaborators)
    const { isOnline, onConnectivityChange } = slice.onlineMonitor
    lastStatus = isOnline() ? 'online' : 'offline'

    // 94-29 (D-24): a request waits for the seed the caller named, so the first pass reads a seeded Humble view.
    // A seed that rejects still releases it (the seed never rejects; this is belt and braces).
    // The handlers are attached now, so a seed that rejects before the first request is never unhandled.
    const ready = options.whenReady?.then(
      () => undefined,
      () => undefined
    )
    const requestWhenReady = (): void => {
      if (ready === undefined) {
        request()
      } else {
        void ready.then(() => request())
      }
    }

    // D-03: only a non-online -> online EDGE starts a pass. A repeated `online`
    // is not an edge (RESEARCH Pitfall 7).
    onConnectivityChange((status) => {
      const edge = status === 'online' && lastStatus !== 'online'
      lastStatus = status
      if (edge) {
        requestWhenReady()
      }
    })

    if (isOnline()) {
      setImmediate(() => requestWhenReady()).unref?.()
    }
  }

  return { request, start }
}
