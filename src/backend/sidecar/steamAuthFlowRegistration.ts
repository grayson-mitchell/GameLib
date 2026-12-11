/**
 * Curated Steam QR-login + credential-login + session/identity + bottle +
 * client-setup + redeem/install-size channel registration (Phase 30 Plan 01
 * D-01/D-02/D-08; extended Phase 34.4 Plan 01, REQ-34.4-01/REQ-34.4-02;
 * extended Phase 34.4 Plan 02, REQ-34.4-03/REQ-34.4-04/REQ-34.4-05).
 *
 * Phase 90 (90-15): the QR, credential/SteamGuard, identity, synced-at, redeem
 * and client-setup channels and the `logoutSteam` send described below are
 * native Rust now (the `steamsvc` slice). Their registrations are gone from this
 * file, and the paragraphs that describe them record history only.
 *
 * Registers the invoke handlers the Tauri build's Steam login gate needs to
 * reach a populated, signed-in library, importing the REAL backend code
 * paths unchanged (mirrors `steamFlowRegistration.ts`'s own objective — prove the
 * real logic runs behind the new transport, not a reimplementation):
 *
 * QR login trio (Phase 30, `deps.ipc.handle`):
 *   - `checkSteamInstalled` -> `SteamUser.isSteamClientInstalled()` (AUTH-05).
 *   - `steamStartQR` -> `SteamUser.startQRLogin()` (AUTH-01), which on a
 *     successful phone-approved poll writes the refresh token through
 *     `getTokenStore().setToken(...)` (the `SidecarKeyringTokenStore` seam,
 *     Phase 28) and writes only `isLoggedIn`/`userData` onto the shared
 *     `steamConfigStore` — never the token itself (D-03/T-30-01/T-30-02).
 *   - `steamPollQR` -> `SteamUser.pollQRLogin()` (AUTH-01), the frontend's
 *     polling read of the same in-memory `qrSessionState`.
 *
 * Credential/SteamGuard/TOTP login trio (Phase 34.4, REQ-34.4-01,
 * `deps.ipc.handle`, `main.ts:899-905`):
 *   - `steamPollCredential` -> `SteamUser.pollCredentialLogin()` (`main.ts:899`).
 *   - `steamStartCredentials` -> `SteamUser.startCredentialLogin(username, password)`
 *     (`main.ts:900-902`).
 *   - `steamSubmitGuard` -> `SteamUser.submitSteamGuardCode(code)` (`main.ts:903-905`).
 *
 * Session/identity trio (Phase 34.4, REQ-34.4-02, `main.ts:918,922,939`):
 *   - `getSteamUserInfo` -> `SteamUser.getUserDetails()` (`deps.ipc.handle`,
 *     `main.ts:918`).
 *   - `getSteamSyncedAt` -> `mirror.syncedAt() ?? null` (the library mirror's Refresh stamp, 89-20)
 *     (`deps.ipc.handle`, `main.ts:922`).
 *   - `logoutSteam` -> `SteamUser.logout()` — a **send** (`deps.ipc.on`,
 *     `main.ts:939`, `addListener`, NEVER `addHandler`). This is the G-30-01
 *     channel: a `send` registered as a `handle` (or the reverse) fails 100%
 *     silently at runtime (`sidecar-send-channels-fail-silently`, Phase 31
 *     Pitfall 2) — no reject, no timeout, no console line. The listener below
 *     never lets the fire-and-forget `SteamUser.logout()` rejection escape
 *     unguarded.
 *
 * macOS CrossOver bottle channels (Phase 34.4 Plan 02, REQ-34.4-03,
 * `deps.ipc.handle`, `main.ts:946-953`):
 *   - Phase 96.3 (96.3-09, STM-04): `steamBottleProvision`, `steamBottleStatus`
 *     and `persistBottleWineVersion` are native Rust now (the `steamlaunch`
 *     slice, `nativeChannels.json`, `steamlaunch_dispatch.rs`), and the
 *     provisioned-read channel is retired (no renderer code called it). None
 *     is registered here.
 *   - `isSteamBottleEligible` and `getSteamBridgeRoute`: native Rust since
 *     Phase 90.2 (90.2-22, D-06), the `steamlaunch` slice
 *     (`nativeChannels.json`); not registered here.
 *   - The engine state/options/dismiss channels and their push moved to the
 *     store-agnostic engine domain (Phase 61 Plan 13; native `engine` channels and scheduled resolvers since Phase 87).
 *   - `setSteamBridgeUserRoute` -> `handleSetSteamBridgeUserRoute(args[0])`
 *     (`bridge/bridgeInstallForm.ts`, moved out of `installFormIpc.ts` by 90.2-25), Phase 51 Plan 13, D-51-10/11: persists the
 *     user's own bridge/bottle override and/or notice acknowledgement.
 *   - `steamRemoveAllCopies` -> `sweepSteamInstallCopies(deps, appName)`
 *     (`steam/sweepInstallCopies.ts`), quick-260821-le0 Task 3 — sweeps every
 *     recorded install root for a Steam title in one action. Phase 96.3
 *     (96.3-12, PD-06): the sweep runs in Rust (`steambridge_remove_all_copies`);
 *     this handler stays because a native channel cannot read the other
 *     stores' known installs, the protected roots or the bottle settings. It
 *     gathers those facts and makes the one Rust call; it moves native with
 *     its facts gatherers in 98.
 *
 * Guided Steam-client install pair (Phase 34.4 Plan 02, REQ-34.4-04,
 * `deps.ipc.handle`, `main.ts:958-961`):
 *   - `steamClientSetupStart` -> `startGuidedClientInstall()` (`main.ts:958`).
 *   - `steamClientSetupRecheck` -> `ensureSteamClientReady(appId)`
 *     (`main.ts:959-961`).
 *
 * Misc pair (Phase 34.4 Plan 02, REQ-34.4-05, `deps.ipc.handle`,
 * `main.ts:906-917,923-925`):
 *   - `redeemSteamKey` -> the WR-03 main-process trust boundary, ported
 *     VERBATIM from `main.ts:906-917`: a payload whose `store !== 'steam'`,
 *     or whose `key` is not a string, or whose `key` is empty, returns
 *     `{ store: 'steam', outcome: 'error', message: 'invalid-request' }`
 *     WITHOUT reaching `SteamUser.redeemKey` — the renderer payload is
 *     untrusted at runtime despite its type contract. Only a valid payload
 *     calls `redeemKey(deps, store, key)`. Never logs the key value on
 *     either path.
 *   - `getSteamInstallSize` -> `getSteamInstallSize(deps, appId)` (`main.ts:923-925`,
 *     imported from `steam/games.ts`, not `steam/library.ts`).
 *
 * Never live-run (D-08): `redeemSteamKey` burns a key irreversibly, so it
 * stays unit-proven and declared in `34.4-PORTED-CHANNELS.md` (plan 34.4-09).
 * Phase 26's 5 deferred live-key UAT items stay deferred and are NOT folded
 * in.
 *
 * Deliberately does NOT register `isLoggedIn` (`LegendaryUser.isLoggedIn()`,
 * `main.ts:875` — Epic auth, reassigned to Phase 34.5 by 34.4 D-03, not a
 * Steam channel despite the inventory grouping it here), nor
 * `getPrivateBranchPassword`/`setPrivateBranchPassword` (`main.ts:1510-1515`
 * — a GOG channel despite the inventory filing it under Steam; registered by
 * `settingsFlowRegistration.ts` instead). Those channels stay unregistered
 * here — `isLoggedIn` keeps rejecting non-fatally with
 * `UNPORTED_CHANNEL_MARKER` per SEAM.md Load-Bearing Invariant B until Phase
 * 34.5 lands.
 */

import type { IpcRegistry } from './ipcRegistry'
// 66.1-22: the former load-bearing `import '../storeManagers'` entry is gone. The managers
// arrive as `deps.managers` from the boot `store-managers` step, so this module no longer
// triggers the storeManagers/steam init cycle itself.
import {
  managerDepsFromServices,
  type ManagerDepsSource
} from '../services/managerDeps'
import { getSteamInstallSize } from '../storeManagers/steam/gameRequirements'
import { handleSetSteamBridgeUserRoute } from '../storeManagers/steam/bridge/bridgeInstallForm'
import { sweepSteamInstallCopies } from '../storeManagers/steam/sweepInstallCopies'

/**
 * Registers the QR-login trio, the credential/SteamGuard/TOTP login trio,
 * and the session/identity trio. Called once from `handlers.ts` — this
 * module owns no side effects at import time beyond the imports above; the
 * caller decides when registration onto the handler registry happens.
 */
export type SteamAuthFlowDeps = ManagerDepsSource & {
  ipc: Pick<IpcRegistry, 'handle' | 'on'>
}

export function registerSteamAuthFlows(deps: SteamAuthFlowDeps): void {
  const managerDeps = () => managerDepsFromServices(deps)
  // Phase 90 (90-15, SC1, D-06): `checkSteamInstalled`, `steamStartQR`, `steamPollQR`, `steamPollCredential`,
  // `steamStartCredentials`, `steamSubmitGuard`, `getSteamUserInfo`, `getSteamSyncedAt`, `redeemSteamKey`,
  // `steamClientSetupStart` and `steamClientSetupRecheck` are native invoke channels, and `logoutSteam` a native send
  // (G-30-01: never an invoke), all of the Rust `steamsvc` slice (`nativeChannels.json`, `steamsvc_dispatch.rs`).
  // The sidecar registers none of them, so each has exactly one owner (D-06).

  // Source: main.ts:923-925 (REQ-34.4-05). Imported from steam/games.ts, NOT
  // steam/library.ts.
  deps.ipc.handle(
    'getSteamInstallSize',
    async (_event: unknown, ...args: unknown[]) => {
      return getSteamInstallSize(managerDeps(), args[0])
    }
  )

  // Phase 96.3 (96.3-09, STM-04): `steamBottleProvision`, `steamBottleStatus` and `persistBottleWineVersion` are native
  // invoke channels of the Rust `steamlaunch` slice (`nativeChannels.json`, `steamlaunch_dispatch.rs`), and the
  // provisioned-read channel is retired (no renderer code called it; the TS bottle member stays as a pure read for its
  // two synchronous readers). The sidecar registers none of them, so each has exactly one owner. No handler below casts its
  // payload: `getSteamInstallSize`, `setSteamBridgeUserRoute` and `steamRemoveAllCopies` pass `args[0]` on as `unknown`
  // to a seam that carries its own guard (34.13 review WR-10/A-18; the gate is steamAuthFlows.test.ts).

  // Phase 51 Plan 13 (D-51-09/10/11): the bridge-vs-bottle route pair's write
  // half -- setSteamBridgeUserRoute delegates to bridge/bridgeInstallForm.ts's
  // handleSetSteamBridgeUserRoute (the validation core for T-51-30). Its read
  // half, getSteamBridgeRoute, is a native invoke of the Rust `steamlaunch`
  // slice since Phase 90.2 (90.2-22, D-06).
  deps.ipc.handle(
    'setSteamBridgeUserRoute',
    async (_event: unknown, ...args: unknown[]) => {
      return handleSetSteamBridgeUserRoute(managerDeps(), args[0])
    }
  )

  // quick-260821-le0 (Task 3): sweeps every recorded install root for a
  // Steam title in one action. Phase 96.3 (96.3-12, PD-06): Rust runs the sweep; this handler gathers the removal facts only
  // the TS holds (other stores' known installs, protected roots, the poll roots) and makes the one call.
  deps.ipc.handle(
    'steamRemoveAllCopies',
    async (_event: unknown, ...args: unknown[]) => {
      return sweepSteamInstallCopies(managerDeps(), args[0])
    }
  )
}
