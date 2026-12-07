/**
 * Curated settings read + write channel registration.
 *
 * READ side (Phase 30 Plan 06, gap closure for Gap 2 / UAT Test 8 — see
 * `.planning/debug/settings-unreachable-tauri.md`). Registers the two READ
 * invoke handlers the Settings screen and `useSettingsContext` need at mount,
 * importing the REAL backend code paths unchanged (mirrors
 * `installFlowRegistration.ts`'s own objective — prove the real logic runs
 * behind the new transport, not a reimplementation):
 *
 *   - `requestAppSettings` -> `deps.config.getSettings()` (identical to
 *     `main.ts:998`).
 *   - `requestGameSettings(appName)` -> the exact steam-routing-then-
 *     GameConfig-fallback logic from `main.ts:1012-1015`: if the in-memory
 *     Steam library Map (`storeManagers/steam/state.ts`, exported as
 *     `library`, aliased here as `steamLibrary`) has `appName`, route through
 *     `deps.managers.library.steam.getGame(appName).getSettings()`; otherwise
 *     fall back to `deps.gameConfigs.get(appName).getSettings()`.
 *
 * These were originally filed under 30-PORTED-CHANNELS.md's "Deliberately NOT
 * ported this phase" list as two of the six `DownloadDialog` channels — that
 * rationale ("DownloadDialog never mounts for runner === 'steam'") only
 * considered the `DownloadDialog` call site and missed that the Settings
 * screen (`frontend/screens/Settings/index.tsx`) AND `useSettingsContext`
 * BOTH call `requestAppSettings`/`requestGameSettings` at mount, independent
 * of `DownloadDialog` — leaving Settings permanently stuck on its loading
 * gate under Tauri (UAT Test 8, Gap 2). Porting these two bounded READ
 * handlers is what makes Settings reachable AND functional.
 *
 * WRITE side + generic reads (Phase 31 Plan 01, REQ-31-01/REQ-31-02/REQ-31-05/
 * REQ-31-07). Registers `setSetting` (send/listener) + `writeConfig` (invoke)
 * — the write path every Settings toggle and `ThemeSelector` depend on — plus
 * generic reads (`getMaxCpus`, `showUpdateSetting`,
 * `hasExecutable`, `isNative`; `getLogContent` moved to the Rust native router in
 * Phase 84 plan 84-05, `getSystemInfo` in Phase 88.1 plan 88.1-10). See the
 * write-path block comment above `registerSettingsFlows()`'s body for the
 * accepted D-02 Tauri↔Electron divergence.
 *
 * Deliberately does NOT register `getUserInfo` (Epic-only, `main.ts:880` —
 * never reached by the Settings screen) or `readConfig` (Legendary-only,
 * `main.ts:989` — never reached by the Settings screen), nor any of the
 * runner-specific/EOS-overlay/`egsSync` channels — those stay non-fatally
 * rejecting with `UNPORTED_CHANNEL_MARKER` per SEAM.md Load-Bearing
 * Invariant B (31-RESEARCH.md Q1).
 *
 * GOG PRIVATE BRANCH (Phase 34.4 Plan 03, REQ-34.4-06). Registers
 * `getPrivateBranchPassword`/`setPrivateBranchPassword` (`main.ts:1510-1515`)
 * — a **GOG** pair, despite `.planning/IPC-PORT-INVENTORY.md`'s slice-7 list
 * filing them under "Steam ... Private branches" (that inventory groups by
 * file, not by actual runner; 34.4-RESEARCH.md's correction). They are landed
 * here, never in `steamAuthFlowRegistration.ts`, because this file already
 * takes the manager slice (see `requestGameSettings`/`isNative` above) —
 * no new module, no new store plumbing. Both go through
 * `GOGGame.getBranchPassword()`/`setBranchPassword()`
 * (`storeManagers/gog/games.ts:1398,1402`), the SAME GOG branch-password key
 * store `main.ts` reads/writes through — this module never addresses that
 * store directly (see `storeManagers/gog/stores.ts`).
 */

import type { SendFrontendMessage } from '../host/frontendMessage'
import type { GameConfigs } from '../game_config'
import type { GlobalConfigSlice } from '../config'
import type { AppInfo } from '../process/context'
import { cpus } from 'os'
import { isAbsolute, relative, resolve, sep } from 'path'

import type { IpcRegistry } from './ipcRegistry'
import { applyGameSetting } from './gameSettingWrite'
import { isWritableEngineOverride } from 'backend/enginewine/twin'
// `writeConfig` (backend/utils.ts:1607) is already force-imported into the
// sidecar's module graph via `installFlowRegistration.ts:110`'s own
// `sendGameStatusUpdate` import from the same module — this named import
// adds zero new module-graph cost (31-RESEARCH.md "Write-Path Mechanics").
import { writeConfig } from '../utils'
import { hasExecutable } from '../utils/os/path'
import { isFlatpak } from '../constants/environment'
import type { AppSettings } from 'common/types'
import type { BootServices, Stores, StoreManagers } from '../services/types'

/**
 * WR-01 (Phase 31 Plan 04) path-containment guard for the per-game write
 * branch of `setSetting`/`writeConfig`. `appName` is attacker-influenceable
 * text routed into a filesystem path (`join(gamesConfigPath, appName +
 * '.json')` — see `game_config.ts:36,48`), so a traversal `appName` (e.g.
 * `'../../etc/passwd'`) could otherwise escape `gamesConfigPath`. Mirrors the
 * `resolve()`+`relative()` containment idiom already proven at
 * `library.ts:1114-1119` (`locateMachOBinary`) — `join()` alone is NOT
 * containment, it does not prevent `'../../'` traversal.
 *
 * Since quick 261204-9n7 the containment half compares the first
 * `relative()` segment. A name carrying a `..` run is refused by name first:
 * that is the store's own rule, gamelib-store `host.rs` `plain_segment` (the
 * one definition the shell's dispatcher calls, B-WR-07, which names this
 * function as its TS side) and storeFrames.ts `isPlainAppName`. So `..foo` is
 * still dropped, now for the stated reason, and `a..b` is dropped here rather
 * than failing later in `writeSettingsDoc`.
 */
function isContainedGameConfig(
  gamesConfigPath: string,
  appName: string
): boolean {
  if (appName.includes('..')) return false
  const target = resolve(gamesConfigPath, appName + '.json')
  const rel = relative(gamesConfigPath, target)
  return !(rel.split(sep)[0] === '..' || isAbsolute(rel))
}

/**
 * Registers the 10 settings read/write channels (9 invoke + 1 send:
 * `setSetting`). The name "the two settings-read invoke handlers" described
 * this module at Phase 30 plan 06 and was never updated as the write side and
 * the slice-6 diagnostics channels landed. Called once from
 * `handlers.ts` — this module owns no side effects at import time beyond the
 * imports above; the caller decides when registration onto the handler
 * registry happens.
 */
export function registerSettingsFlows(deps: {
  ipc: Pick<IpcRegistry, 'handle' | 'on'>
  managers: Pick<StoreManagers, 'library'>
  stores: Pick<Stores, 'kvs'>
  config: Pick<
    GlobalConfigSlice,
    'getSettings' | 'setSetting' | 'set' | 'flush'
  >
  gameConfigs: Pick<GameConfigs, 'get'>
  appInfo: Pick<AppInfo, 'version'>
  paths: Pick<BootServices['paths'], 'publicDir' | 'gamesConfigPath'>
  /** The boot process runner (66.2); consumers converted by 66.2-05. */
  runner: BootServices['runner']
  /** The boot-owned Steam library map (D-66.3-13). */
  steamSession: Pick<BootServices['steamSession'], 'libraryState'>
  sendFrontendMessage: SendFrontendMessage
}): void {
  deps.ipc.handle('requestAppSettings', async () => deps.config.getSettings())

  deps.ipc.handle(
    'requestGameSettings',
    async (_event: unknown, ...args: unknown[]) => {
      const appName = args[0] as string
      if (deps.steamSession.libraryState.library.has(appName)) {
        return deps.managers.library.steam.getGame(appName).getSettings()
      }
      return deps.gameConfigs.get(appName).getSettings()
    }
  )

  // ── WRITE PATH (Phase 31 Plan 01, REQ-31-02/REQ-31-05/REQ-31-07) ──────────
  //
  // D-02 (accepted Tauri↔Electron divergence): both branches below persist
  // LOCALLY through this sidecar process's own store layer (global) or a raw
  // graceful-fs write (per-game) — there is no push channel that reflects a
  // Tauri-build settings change back into a concurrently running Electron
  // build, or vice versa. `useSettingsContext` already holds the just-written
  // value locally and never re-reads after `setSetting`, so no reflect-push
  // is architecturally required (31-RESEARCH.md "Write-Path Mechanics"). This
  // is the same shape of accepted, documented constraint as
  // `keyringTokenStore.ts`'s two-token divergence (Phase 28, SEAM.md
  // Stubbed) and the D-07 last-writer-wins clobber of Phase 29's (since deleted) sidecar file store —
  // cross-referenced here so a future reader recognizes the pattern rather
  // than treating it as a new gap.
  //
  // `setSetting` MUST be registered via `deps.ipc.on`, NEVER `deps.ipc.handle`
  // — per 31-RESEARCH.md Pitfall 2, a `send` channel registered as a handler
  // compiles cleanly but fails 100% silently at runtime: `dispatchSend()`
  // (`sidecarRpc.ts`) looks up the channel's listener list, finds an empty array, and
  // iterates zero times — no error, no log, no rejected promise. Mirrors
  // `main.ts:1046-1052` exactly.
  deps.ipc.on('setSetting', (_event: unknown, payload: unknown) => {
    const { appName, key, value } = (payload ?? {}) as {
      appName?: unknown
      key?: unknown
      value?: unknown
    }
    // Type-guard non-string appName/key before writing, mirroring
    // storeWriteHandlers.ts:222-233's guard — drop (do not write) a
    // malformed frame rather than throwing.
    if (typeof appName !== 'string' || typeof key !== 'string') {
      process.stderr.write(
        '[settingsFlowRegistration] setSetting rejected a non-string appName or key\n'
      )
      return
    }
    // Phase 61 (T-61-13): only closed-grammar engine ids are persisted, for a
    // game and for the global default alike.
    if (key === 'engineOverride' && !isWritableEngineOverride(value)) {
      process.stderr.write(
        '[settingsFlowRegistration] setSetting dropped an invalid engineOverride\n'
      )
      return
    }
    if (appName === 'default') {
      deps.config.setSetting(key as keyof AppSettings, value, deps.stores.kvs)
    } else {
      // WR-01: drop a path-escaping appName before it reaches
      // the per-game config lookup (which joins appName into a filesystem
      // path with no containment of its own — game_config.ts:36).
      if (!isContainedGameConfig(deps.paths.gamesConfigPath, appName)) {
        process.stderr.write(
          '[settingsFlowRegistration] setSetting dropped a path-escaping appName\n'
        )
        return
      }
      applyGameSetting(deps, appName, key, value)
    }
  })

  // `writeConfig` mirrors `main.ts:1042-1044` — invoked (request-response),
  // routes through the same `writeConfig()` function (backend/utils.ts:1607)
  // Electron calls, which itself branches `appName === 'default'` between the
  // `configStore`-backed global path and the raw-fs per-game path.
  deps.ipc.handle('writeConfig', async (_event: unknown, payload: unknown) => {
    const { appName, config } = (payload ?? {}) as {
      appName?: string
      config?: Partial<AppSettings>
    }
    // WR-01: drop a path-escaping appName before the real writeConfig() runs
    // (it joins appName into a filesystem path with no containment of its
    // own — game_config.ts:48 / utils.ts writeConfig). Global branch
    // (appName === 'default') is unaffected.
    if (
      typeof appName === 'string' &&
      appName !== 'default' &&
      !isContainedGameConfig(deps.paths.gamesConfigPath, appName)
    ) {
      process.stderr.write(
        '[settingsFlowRegistration] writeConfig dropped a path-escaping appName\n'
      )
      return
    }
    let safeConfig: Partial<AppSettings> = config ?? {}
    if (
      'engineOverride' in safeConfig &&
      !isWritableEngineOverride(
        (safeConfig as { engineOverride?: unknown }).engineOverride
      )
    ) {
      process.stderr.write(
        '[settingsFlowRegistration] writeConfig dropped an invalid engineOverride\n'
      )
      const { engineOverride: _dropped, ...rest } = safeConfig as Record<
        string,
        unknown
      >
      safeConfig = rest as Partial<AppSettings>
    }
    return writeConfig(deps, appName as string, safeConfig)
  })

  // ── GENERIC READS (Phase 31 Plan 01, REQ-31-01) ────────────────────────────
  // Six confirmed-reachable generic reads the Steam Settings screen renders
  // (31-RESEARCH.md Q1's corrected table) — each mirrors its Electron parity
  // body verbatim. `getUserInfo`/`readConfig` are deliberately NOT registered
  // here (see the module docstring) and stay marker-rejecting (Invariant B).

  // main.ts:744
  deps.ipc.handle('getMaxCpus', async () => cpus().length)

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

  // main.ts:1567-1569 — NEW FINDING (31-RESEARCH.md Q1), runner-generic,
  // the manager slice is the same one requestGameSettings uses.
  deps.ipc.handle('isNative', async (_event: unknown, payload: unknown) => {
    const { appName, runner } = (payload ?? {}) as {
      appName?: string
      runner?: keyof StoreManagers['library']
    }
    return deps.managers.library[runner as keyof StoreManagers['library']]
      .getGame(appName as string)
      .isNative()
  })

  // ── GOG PRIVATE BRANCH (Phase 34.4 Plan 03, REQ-34.4-06) ──────────────────
  // Source: main.ts:1510-1515. GOG channels, NOT Steam — filed as "Steam" in
  // the inventory only because that document groups by file. Both route
  // through GOGGame's own accessors (storeManagers/gog/games.ts:1398,1402),
  // never through the underlying branch-password key store directly — that
  // key scheme lives in exactly one place.
  deps.ipc.handle(
    'getPrivateBranchPassword',
    async (_event: unknown, ...args: unknown[]) =>
      deps.managers.library.gog.getGame(args[0] as string).getBranchPassword()
  )
  deps.ipc.handle(
    'setPrivateBranchPassword',
    async (_event: unknown, ...args: unknown[]) =>
      deps.managers.library.gog
        .getGame(args[0] as string)
        .setBranchPassword(args[1] as string)
  )
}
