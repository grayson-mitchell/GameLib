/**
 * Curated settings write + generic-read channel registration.
 *
 * The settings READS are not here: `requestAppSettings`, `requestGameSettings` and `getGameSettings` are native
 * `settings` channels of the Rust router since 98.1-07 (`settings_native.rs`, which also holds the steam-routing of a
 * bridged title's settings).
 *
 * Registers the generic reads (`showUpdateSetting`, `hasExecutable`) only: `writeConfig` is
 * a native `settings` channel since 98.1-17 and `setSetting` since 98.1-07 (`isNative` moved to
 * the Rust native router in Phase 98 plan 98-12, `getLogContent` in Phase 84 plan 84-05,
 * `getSystemInfo` in Phase 88.1 plan 88.1-10).
 *
 * Deliberately does NOT register `getUserInfo` (Epic-only, `main.ts:880` —
 * never reached by the Settings screen) or `readConfig` (Legendary-only,
 * `main.ts:989` — never reached by the Settings screen), nor any of the
 * runner-specific/EOS-overlay/`egsSync` channels — those stay non-fatally
 * rejecting with `UNPORTED_CHANNEL_MARKER` per SEAM.md Load-Bearing
 * Invariant B (31-RESEARCH.md Q1).
 *
 * GOG PRIVATE BRANCH (Phase 34.4 Plan 03, REQ-34.4-06). `getPrivateBranchPassword`/`setPrivateBranchPassword` were registered
 * here (a **GOG** pair, filed under "Steam ... Private branches" only because `.planning/IPC-PORT-INVENTORY.md` groups by file).
 * Phase 92.1 (92.1-04, D-21) made them native `gog` channels (the Rust `gog_branch_password_get` and `_set`), so this module
 * registers neither.
 */

import type { SendFrontendMessage } from '../host/frontendMessage'
import type { AppInfo } from '../process/context'

import type { IpcRegistry } from './ipcRegistry'
import { hasExecutable } from '../utils/os/path'
import { isFlatpak } from '../constants/environment'
import type { BootServices, Stores } from '../services/types'
import type { RequestRustInvoke } from '../host'

/**
 * Registers the 2 remaining settings channels (both invoke). The name "the two settings-read invoke handlers" described
 * this module at Phase 30 plan 06 and was never updated as the write side and
 * the slice-6 diagnostics channels landed. Called once from
 * `handlers.ts` — this module owns no side effects at import time beyond the
 * imports above; the caller decides when registration onto the handler
 * registry happens.
 */
export function registerSettingsFlows(deps: {
  ipc: Pick<IpcRegistry, 'handle' | 'on'>
  stores: Pick<Stores, 'kvs'>
  appInfo: Pick<AppInfo, 'version'>
  paths: Pick<BootServices['paths'], 'publicDir' | 'gamesConfigPath'>
  /** The boot process runner (66.2); consumers converted by 66.2-05. */
  runner: BootServices['runner']
  sendFrontendMessage: SendFrontendMessage
  requestRustInvoke: RequestRustInvoke
}): void {
  // Phase 98.1 (98.1-07, 98.1-17): `requestAppSettings`, `requestGameSettings`, `setSetting` and `writeConfig` are native
  // `settings` channels (the Rust `settings_native`); this module registers none of them (one owner).

  // ── GENERIC READS (Phase 31 Plan 01, REQ-31-01) ────────────────────────────
  // Six confirmed-reachable generic reads the Steam Settings screen renders
  // (31-RESEARCH.md Q1's corrected table) — each mirrors its Electron parity
  // body verbatim. `getUserInfo`/`readConfig` are deliberately NOT registered
  // here (see the module docstring) and stay marker-rejecting (Invariant B).

  // Phase 98 (98-01): `getMaxCpus` is a native `app-shell` invoke of the Rust router (the CPU count the OS reports).

  // main.ts:755
  deps.ipc.handle('showUpdateSetting', async () => !isFlatpak)

  // `getLogContent` (logger/ipc_handler.ts:17-20) is served by the Rust native router since
  // Phase 84 plan 84-05 (`nativeChannels.json`); it is no longer registered here.

  // `getSystemInfo` (utils/ipc_handler.ts:22) is served by the Rust native router since Phase 88.1 plan
  // 88.1-10 (`nativeChannels.json`, the `info` slice); it is no longer registered here.

  // utils/ipc_handler.ts:28-30
  deps.ipc.handle(
    'hasExecutable',
    async (_event: unknown, executable: unknown) =>
      hasExecutable(executable as string)
  )

  // Phase 98 (98-12): `isNative` is a native `app-shell` channel (the Rust `game_native::is_native`: Steam from its metadata, the other
  // runners from their install platform); the sidecar registers no handler for it (one owner).

  // ── GOG PRIVATE BRANCH (Phase 34.4 Plan 03, REQ-34.4-06) ──────────────────
  // Phase 92.1 (92.1-04, D-21): `getPrivateBranchPassword` and `setPrivateBranchPassword` are native `gog` channels (the Rust
  // `gog_branch_password_get` and `_set`); this module registers no handle for either (one owner, D-12).
}
