/**
 * Curated Epic (legendary)/GOG/Amazon (nile) auth + sign-out channel registration for the Tauri
 * sidecar (Phase 34.5 Plans 34.5-06/34.5-10, REQ-34.5-04).
 *
 * Plan 34.5-06 filled in the Epic + GOG channels (7 of the 11 declared below). Plan 34.5-10 adds
 * Amazon's 4 channels (`getAmazonLoginData`/`authAmazon`/`getAmazonUserInfo`/`logoutAmazon`),
 * completing the cluster at 11.
 *
 * Declared channel list (11 total — verified against `main.ts` by 34.5-RESEARCH.md and this
 * plan's own `<interfaces>` block):
 *
 *   invoke (deps.ipc.handle, 10):
 *     - `login`                -> main.ts:877 -> `LegendaryUser.login(sid)`
 *     - `getUserInfo`          -> main.ts:868
 *     - `isLoggedIn`           -> main.ts:875 -> `LegendaryUser.isLoggedIn()`
 *     - `getEpicGamesStatus`   -> main.ts:772 -> `isEpicServiceOffline()`
 *     - `logoutLegendary`      -> main.ts:879 -> `LegendaryUser.logout()`
 *     - `authGOG`              -> main.ts:878 -> `GOGUser.login(code)`
 *     - `getAmazonLoginData`   -> main.ts:882 -> `NileUser.getLoginData()`
 *     - `authAmazon`           -> main.ts:883 -> `NileUser.login(data)`
 *     - `getAmazonUserInfo`    -> main.ts:872 -> `NileUser.getUserData()`
 *     - `logoutAmazon`         -> main.ts:884 -> `NileUser.logout()`
 *
 *   send (deps.ipc.on, 1):
 *     - `logoutGOG` -> main.ts:880 SEND -> `GOGUser.logout()`. A `send` channel's rejection
 *       reaches NO caller (no reject, no timeout, no console line to the renderer) —
 *       `sidecar-send-channels-fail-silently` project memory. `GOGUser.logout()` gained a D-15
 *       cookie-clear step (Phase 40 plan 04, T-40-04-07) and with it an `async` keyword, but
 *       every line before its first `await` — all of the credential-side cleanup — still runs
 *       SYNCHRONOUSLY the instant the function is called (JS's own run-to-first-await
 *       semantics), so the listener body below keeps its synchronous try/catch AND additionally
 *       chains `.catch()` onto the returned promise: the sync try/catch alone would miss a
 *       genuine async rejection (which surfaces only via the promise, never as a thrown
 *       exception at the call site), while `.catch()` alone would miss a synchronously-throwing
 *       mock/implementation (the exact shape `__tests__/runnerAuthFlows.test.ts` T-34.5-18 pins).
 *       Both defences are load-bearing; neither subsumes the other. This is the phase's only
 *       Repudiation surface (T-34.5-18); the asymmetry (Legendary and Amazon's sign-outs are
 *       handle-kind while GOG's is send-kind) is inherited Electron behaviour, deliberately
 *       preserved, and cross-checked in both directions by `__tests__/runnerAuthFlows.test.ts`.
 *
 * Curated-import rule (inherited from every prior slice's D-08 -> D-09 -> D-04 -> D-14 -> D-02
 * lineage): the cluster plan that fills this module in imports the underlying logic modules
 * directly (`storeManagers/legendary/user`, `storeManagers/gog/user`, `storeManagers/nile/user`),
 * and NEVER `main.ts` or any `ipc_handler.ts` file — those double-register these same channels onto
 * Electron's real `ipcMain` via `backend/ipc`'s `addHandler`/`addListener`, an Electron-only path
 * this sidecar's curated import graph must never reach.
 *
 * Trust-boundary validation (T-34.5-21/T-34.5-22/T-34.5-35, ASVS V5, mirrors the ported
 * `redeemSteamKey` precedent in `steamAuthFlowRegistration.ts`): `login`'s `sid`, `authGOG`'s
 * `code`, and `authAmazon`'s `data` payload are OAuth credentials, untrusted at runtime despite
 * their TypeScript type contracts. All three handlers reject a malformed payload BEFORE calling
 * the runner method — `login`/`authGOG` return the same `{ status: 'failed'/'error', data:
 * undefined }` shape `LegendaryUser.login`/`GOGUser.login`'s own internal error path already uses
 * (verified against `legendary/user.ts`'s `errorMessage()` helper and `gog/user.ts:54-56,61-63`'s
 * parse-failure returns); `authAmazon` returns the same `{ status: 'failed', user: undefined }`
 * shape `NileUser.login`'s own internal failure path already uses (`nile/user.ts:66-71`) — never
 * a bespoke shape, and never a log line containing the rejected value itself (T-34.5-36).
 *
 * ORDERING CONSTRAINT (T-34.5-34, closes the exposure T-34.4.1-44b describes): `authAmazon` mints
 * a real Amazon credential from a value produced by `oauthLoginCapture.ts`'s
 * `matchOAuthRedirect('nile', …)`. That function's input-validation control — the exact-host
 * anchor on `www.amazon.com` (plan 34.5-02, REQ-34.5-02) — MUST land before this channel is
 * registered/consumed, or a code captured from a non-Amazon origin could reach this mint. The
 * anchor's host value is MEDIUM confidence (research Assumption A1) until live-gate item 3
 * confirms it against one real captured redirect — nothing in this file asserts the anchor is
 * empirically correct, only that it is the control this channel depends on.
 */

import type { DialogBoxDeps } from '../dialog/dialog'
import type { Notifications } from '../host/notifications'
import type { OnlineMonitor } from '../online_monitor'
import type { AppInfo } from '../process/context'
import type { IpcRegistry } from './ipcRegistry'
import { LegendaryUser } from '../storeManagers/legendary/user'
import { GOGUser } from '../storeManagers/gog/user'
import { NileUser } from '../storeManagers/nile/user'
import { isEpicServiceOffline } from '../launchrust/launchUtils'
import { legendaryLogin, legendaryLogout } from '../legendaryrust/auth'
import { logWarning, LogPrefix } from '../logger'
import type { NileRegisterData } from '../../common/types/nile'
import type { UserInfo } from '../../common/types'
import type { ManagerDeps, StoreManagers, Stores } from '../services/types'
import type { RustInvokeDeps } from '../host/rustInvokeDeps'

/** The slices the runner auth channels read: the library managers and the per-runner stores. */
export interface RunnerAuthFlowDeps extends DialogBoxDeps {
  ipc: Pick<IpcRegistry, 'handle' | 'on'>
  appInfo: Pick<AppInfo, 'userAgentFallback' | 'version'>
  notifications: Pick<Notifications, 'show'>
  managers: Pick<StoreManagers, 'library'>
  stores: Pick<Stores, 'gog' | 'legendary' | 'nile' | 'kvs'>
  onlineMonitor: Pick<OnlineMonitor, 'isOnline'>
  /** The boot-owned sign-in fence and outcome map the login/logout paths report through. */
  signIn: ManagerDeps['signIn']
  /** The boot's login-window seam slot, for the logout cookie wipes (D-66.3-17). */
  loginWindowSeam: ManagerDeps['loginWindowSeam']
  /** The GOG credential cache and path roots the gog login/logout paths read (66.4-10). */
  gogRuntime: Pick<ManagerDeps['gogRuntime'], 'credentials'>
  /** The Nile login-data single-flight the amazon login read joins (66.4-11). */
  nileRuntime: Pick<ManagerDeps['nileRuntime'], 'loginFlight'>
  paths: Pick<ManagerDeps['paths'], 'appFolder' | 'toolsPath' | 'userData'>
  /** The sign-outs' `clearCache` empties the Rust wiki cache through it (86-23, 86-27). */
  requestRustInvoke: RustInvokeDeps['requestRustInvoke']
}

/**
 * Rust's `legendary_login` answer, narrowed to the TS shape: `{ status: 'done' | 'failed', data }` with `data` the account or
 * `undefined` (Rust answers `null` where the TS answered `undefined`, so both mean none). Anything else is a failed sign-in.
 */
function readLoginAnswer(answer: unknown): {
  status: 'done' | 'failed'
  data: UserInfo | undefined
} {
  if (typeof answer !== 'object' || answer === null) {
    return { status: 'failed', data: undefined }
  }
  const { status, data } = answer as Record<string, unknown>
  if (status !== 'done') {
    return { status: 'failed', data: undefined }
  }
  return {
    status: 'done',
    data:
      typeof data === 'object' && data !== null ? (data as UserInfo) : undefined
  }
}

/** Rust's fixed failure word (`<op>:<word>`) out of a rejection, or `unknown`: nothing else of a rejection reaches a log line. */
function rustFailureWord(error: unknown, op: string): string {
  const message = error instanceof Error ? error.message : ''
  return new RegExp(`^${op}:[a-z-]+$`).test(message) ? message : 'unknown'
}

function logSendFailure(channel: string, error: unknown): void {
  logWarning(
    [
      `[runnerAuthFlowRegistration] ${channel} failed:`,
      error instanceof Error ? error.message : String(error)
    ],
    LogPrefix.Backend
  )
}

/**
 * Registers all 11 auth channels (10 invoke + 1 send): Epic's `getEpicGamesStatus`/`getUserInfo`/
 * `isLoggedIn`/`login`/`logoutLegendary`, GOG's `authGOG`/`logoutGOG`, and Amazon's
 * `getAmazonLoginData`/`authAmazon`/`getAmazonUserInfo`/`logoutAmazon`. Called once from
 * `handlers.ts` — this module owns no side effects at import time beyond the imports above; the
 * caller decides when registration onto the handler registry happens.
 *
 * Single-run is owned by the 'register-handlers' boot step (D-66.4-01): called exactly once per boot, pinned by
 * `registrationOncePerBoot.test.ts`; a second boot in one process throws in `bootSidecar()`.
 */
export function registerRunnerAuthFlows(deps: RunnerAuthFlowDeps): void {
  // Built inside each handler (call time), never at registration.
  const userDeps = () => ({
    appInfo: deps.appInfo,
    dialogs: deps.dialogs,
    sendFrontendMessage: deps.sendFrontendMessage,
    appState: deps.appState,
    stores: deps.stores,
    libraryManagers: deps.managers.library,
    onlineMonitor: deps.onlineMonitor,
    signIn: deps.signIn,
    loginWindowSeam: deps.loginWindowSeam,
    gogRuntime: deps.gogRuntime,
    nileRuntime: deps.nileRuntime,
    paths: deps.paths,
    requestRustInvoke: deps.requestRustInvoke
  })

  // Source: main.ts:772 -> `isEpicServiceOffline()`.
  deps.ipc.handle('getEpicGamesStatus', async () => {
    return isEpicServiceOffline(deps)
  })

  // Source: main.ts:868 -> `LegendaryUser.getUserInfo()`.
  deps.ipc.handle('getUserInfo', async () => {
    return LegendaryUser.getUserInfo(userDeps())
  })

  // Source: main.ts:875 -> `LegendaryUser.isLoggedIn()`.
  deps.ipc.handle('isLoggedIn', () => {
    return LegendaryUser.isLoggedIn(deps)
  })

  // Source: main.ts:877 -> `LegendaryUser.login(sid)`, which runs in Rust now (91.1-12, D-11). `sid` is an Epic authorization code — a
  // credential, untrusted at runtime despite its type contract (T-34.5-21/T-34.5-22). Rejects a
  // non-string/empty payload WITHOUT calling `LegendaryUser.login`, returning the same
  // `{ status: 'failed', data: undefined }` shape the runner's own `errorMessage()` helper
  // already uses. Never logs the payload value on either path.
  deps.ipc.handle('login', async (_event: unknown, ...args: unknown[]) => {
    const sid = args[0]
    if (typeof sid !== 'string' || sid.length === 0) {
      logWarning(
        '[runnerAuthFlowRegistration] login rejected: sid must be a non-empty string',
        LogPrefix.Backend
      )
      return { status: 'failed', data: undefined }
    }
    // The TS `LegendaryUser.login` answered `failed` for any failure of its own (it logged and caught everything), so a rejected
    // Rust call (not ready, a lost reply) is the same answer here. The log line carries only Rust's fixed word, never the code.
    let answer: unknown
    try {
      answer = await legendaryLogin(deps, sid)
    } catch (error) {
      logWarning(
        [
          '[runnerAuthFlowRegistration] login: the Rust sign-in call failed:',
          rustFailureWord(error, 'legendary_login')
        ],
        LogPrefix.Backend
      )
      return { status: 'failed', data: undefined }
    }
    const { status, data } = readLoginAnswer(answer)
    // D-25: a completed sign-in proves the session, so the fence moves; only a `done` answer counts.
    if (status === 'done') {
      deps.signIn.outcomes.noteSignInSucceeded('legendary')
    }
    return { status, data }
  })

  // Source: main.ts:879 -> `LegendaryUser.logout()`, which runs in Rust now (91.1-12, D-10): `legendary auth --delete`, the
  // storage and cookie wipe through the shell's login window and the credential cleanup. `noteSignedOut` runs whether or not
  // the Rust call failed (the TS ran it before its rethrow, D-25), and a failure rejects the handler: sign-out never reports
  // success while Epic credentials or session cookies are known to remain (T-91.1-26).
  deps.ipc.handle('logoutLegendary', async () => {
    try {
      await legendaryLogout(deps)
    } finally {
      deps.signIn.outcomes.noteSignedOut('legendary')
    }
  })

  // Source: main.ts:878 -> `GOGUser.login(code)`. `code` is a GOG authorization code — same
  // trust-boundary treatment as `login` above. Rejects a non-string/empty payload WITHOUT calling
  // `GOGUser.login`, returning the same `{ status: 'error' }` shape `GOGUser.login`'s own
  // parse-failure paths already use (`gog/user.ts:54-56,61-63`). Never logs the payload value.
  deps.ipc.handle('authGOG', async (_event: unknown, ...args: unknown[]) => {
    const code = args[0]
    if (typeof code !== 'string' || code.length === 0) {
      logWarning(
        '[runnerAuthFlowRegistration] authGOG rejected: code must be a non-empty string',
        LogPrefix.Backend
      )
      return { status: 'error' }
    }
    return GOGUser.login(userDeps(), code)
  })

  // Source: main.ts:882 -> `NileUser.getLoginData()`. D-12, corrected: the nile CLI's own
  // credential directory is `nile_config` (`nile/constants.ts:4`, wired via `NILE_CONFIG_PATH` at
  // `nile/library.ts:486`) — not `nile_store` (`nile/stores.ts:13`), which is the
  // separate PROFILE `configStore` cwd this handler's sibling `getAmazonUserInfo` reads/writes
  // through. Both derive from `appFolder` and resolve through `appPaths`'s already-implemented
  // `userData`, so this delegation needs no new path work.
  deps.ipc.handle('getAmazonLoginData', () => {
    return NileUser.getLoginData(userDeps())
  })

  // ORDERING CONSTRAINT (T-34.5-34, closes T-34.4.1-44b): Source: main.ts:883 ->
  // `NileUser.login(data)`. This channel MINTS a real Amazon credential from a value that can
  // only have reached it via `oauthLoginCapture.ts`'s `matchOAuthRedirect('nile', …)` — and that
  // function's exact-host anchor on `www.amazon.com` (plan 34.5-02, REQ-34.5-02) is the
  // input-validation control protecting this mint. That anchor lands BEFORE this channel is
  // consumed; registering this handler without the anchor already in place would recreate the
  // exposure T-34.4.1-44b describes. The anchor's host value is MEDIUM confidence (research
  // Assumption A1) and its confirmation is live-gate item 3, not a claim this handler may make.
  //
  // `data` is `NileRegisterData` (`common/types/nile.ts:119`) — an authorization code plus its
  // PKCE `code_verifier`/device `serial`/`client_id`, all credentials, untrusted at runtime
  // despite the type contract (T-34.5-35). Rejects a payload that is not the shape
  // `NileUser.login` expects WITHOUT calling it, returning the same `{ status: 'failed', user:
  // undefined }` shape `NileUser.login`'s own internal failure path already uses
  // (`nile/user.ts:66-71`). Never logs the payload value (T-34.5-36) — a captured authorization
  // code is a credential.
  deps.ipc.handle('authAmazon', async (_event: unknown, ...args: unknown[]) => {
    const data = args[0] as Partial<NileRegisterData> | undefined | null
    const isValid =
      typeof data === 'object' &&
      data !== null &&
      typeof data.code === 'string' &&
      data.code.length > 0 &&
      typeof data.code_verifier === 'string' &&
      data.code_verifier.length > 0 &&
      typeof data.serial === 'string' &&
      data.serial.length > 0 &&
      typeof data.client_id === 'string' &&
      data.client_id.length > 0
    if (!isValid) {
      logWarning(
        '[runnerAuthFlowRegistration] authAmazon rejected: payload does not match NileRegisterData',
        LogPrefix.Backend
      )
      return { status: 'failed', user: undefined }
    }
    return NileUser.login(userDeps(), data as NileRegisterData)
  })

  // Source: main.ts:872 -> `NileUser.getUserData()`.
  deps.ipc.handle('getAmazonUserInfo', async () => {
    return NileUser.getUserData(userDeps())
  })

  // Source: main.ts:884 -> `NileUser.logout()`. Unchanged body — `NileUser.logout()`
  // (`nile/user.ts`) is `deps.ipc.handle`-kind, so unlike `logoutGOG` below its returned promise
  // is already awaited/propagated by the handle mechanism itself; no extra `.catch()` wiring is
  // needed here for a rejection to reach the caller. Amazon cookies landing in the app-wide jar
  // was the INHERITED, previously-accepted T-34.4.1-47 residual (T-34.5-37, `accept`) — that
  // acceptance is now SUPERSEDED by Phase 40 plan 04's D-15 fix (T-40-04-07, disposition
  // `mitigate`): `NileUser.logout()` itself now clears GOG's Amazon-equivalent cookie domain
  // (`AMAZON_COOKIE_HOSTS`, `nile/user.ts`) after its own credential-side cleanup, so the
  // "do not add a cookie clear" instruction this comment used to carry no longer applies — the
  // clear lives inside `NileUser.logout()`, not in this delegation.
  deps.ipc.handle('logoutAmazon', () => {
    return NileUser.logout(userDeps())
  })

  // Source: main.ts:880 -> `addListener('logoutGOG', () => GOGUser.logout())` — the phase's
  // Repudiation surface (T-34.5-18). `deps.ipc.on`, NEVER `deps.ipc.handle`. `GOGUser.logout()`
  // gained a D-15 cookie-clear step (Phase 40 plan 04, T-40-04-07) and now returns a promise, but
  // every line before its first `await` (all of its credential-side cleanup) still runs
  // synchronously the instant it is called — see the header docblock's `logoutGOG` entry for the
  // full reasoning. This body therefore keeps its original synchronous try/catch (covers a
  // synchronously-throwing implementation/mock — the exact shape
  // `__tests__/runnerAuthFlows.test.ts` T-34.5-18 pins) AND additionally chains `.catch()` onto
  // the call's return value when it looks like a promise (covers a genuine async rejection,
  // which a synchronous try/catch cannot observe). Never awaited here — this stays a fire-and-
  // forget `send` channel by design, exactly as before.
  deps.ipc.on('logoutGOG', () => {
    try {
      const result: unknown = GOGUser.logout(userDeps())
      if (result && typeof (result as Promise<void>).catch === 'function') {
        ;(result as Promise<void>).catch((error) => {
          logSendFailure('logoutGOG', error)
        })
      }
    } catch (error) {
      logSendFailure('logoutGOG', error)
    }
  })
}
