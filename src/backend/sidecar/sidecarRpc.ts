/**
 * Stdio JSON-RPC server (Phase 27 Plan 02 — Task 2).
 *
 * Reads newline-delimited `SidecarRpcRequest` frames from an input stream
 * (`process.stdin` in production), dispatches `invoke` requests to the
 * matching handler in the injected IPC registry and writes a
 * `SidecarRpcResponse` (correlated by id) to an output stream
 * (`process.stdout` in production); dispatches `send` requests to
 * the registry's listeners fire-and-forget. Also exposes `pushFrontendMessage`
 * (backend->frontend push, wired onto platformApi's fake
 * `BrowserWindow.webContents.send` by bootstrap.ts) and
 * `requestOpenExternal` (the `shell.openExternal` parity path — the sidecar
 * has no direct Tauri-command access, so it emits a well-formed
 * `SidecarRpcRequest{kind:'openExternal'}` frame on stdout for the Rust
 * shell to act on; wiring the Rust-side interpretation of that frame is
 * 27-04's job, since this plan is the "generic transport half").
 *
 * T-27-04 (DoS — stdio frame parser): newline-delimited framing with a max
 * line cap; malformed/oversized frames are dropped and logged to stderr
 * rather than crashing the sidecar (fail-soft, keeps READY up).
 *
 * Also exposes `requestRustInvoke()` (Phase 28 Plan 01 — Task 3), the
 * sidecar→Rust request/response leg (D-05): the mirror image of the
 * Rust→sidecar `invoke` direction above. The sidecar emits a `{kind:
 * 'rustInvoke'}` frame and correlates the eventual `{id, ok, result|error}`
 * response Rust writes back on the same stdin pipe, via the `rustPending`
 * map. Bounded by `RUST_INVOKE_TIMEOUT_MS` (T-28-05) and restricted to
 * `RUST_INVOKE_CHANNELS` (T-28-03). The Rust shell must never be able to
 * drive this frame kind INTO the sidecar (T-28-03b) — the inbound request
 * validator deliberately does not accept it as a valid kind from the shell.
 *
 * Streams are injectable so `bootstrap.test.ts` can drive this with
 * `stream.PassThrough` pairs instead of the real process stdio.
 */

import type { Readable, Writable } from 'node:stream'
import { randomUUID } from 'node:crypto'
import {
  OPEN_EXTERNAL,
  RUST_STEAMCM_PRODUCT_INFO,
  RUST_STEAMCM_DEPOT_KEY,
  RUST_STEAMCM_MANIFEST_REQUEST_CODE,
  RUST_STEAMCM_CONTENT_SERVERS,
  RUST_STEAMCM_ANON_PRODUCT_INFO,
  RUST_SAFETY_REMOVE_TREE,
  RUST_WINE_DISCOVER_ALTERNATIVES,
  RUST_WINE_RELEASES_INFO_READY,
  RUST_WINE_RUN_COMMAND,
  RUST_WINE_DXVK_INSTALL_REMOVE,
  RUST_ENGINE_BOTTLE_PREPARE,
  RUST_ENGINE_DECIDE_LAUNCH,
  RUST_ENGINE_LAUNCH_SELECT,
  RUST_ENGINE_PREFLIGHT_CROSSOVER,
  RUST_ENGINE_RUN_TOOL,
  RUST_ENGINE_RESOLVE_TOOL_SETTINGS,
  RUST_ENGINE_FALLBACK_ENSURE,
  RUST_KNOWNFIX_APPLY_REGISTRY,
  RUST_KNOWNFIX_RESOLVE_OVERLAY_ENV,
  RUST_WINE_WINETRICKS_APPLY,
  RUST_WINE_WINETRICKS_AVAILABLE,
  RUST_WINE_WINETRICKS_INSTALL,
  RUST_WINE_RUN_COMMAND_FOR_GAME,
  RUST_WINE_TOOL_CALL,
  RUST_LAUNCH_PREPARE,
  RUST_LAUNCH_PREPARE_WINE_BEGIN,
  RUST_LAUNCH_PREPARE_WINE_FINISH,
  RUST_LAUNCH_CHECK_WINE_BEFORE_LAUNCH,
  RUST_LAUNCH_RUNNER_CALL,
  RUST_LAUNCH_WINE_COMMAND,
  RUST_LAUNCH_WINE_PATH,
  RUST_LAUNCH_SPAWN_ASYNC,
  RUST_LAUNCH_ASK_FORCE_UNINSTALL,
  RUST_LAUNCH_RUN,
  RUST_LEGENDARY_CHANGE_INSTALL_PATH,
  RUST_LEGENDARY_CLEANUP,
  RUST_LEGENDARY_DEFAULT_SAVE_PATH,
  RUST_LEGENDARY_EXTRA_INFO,
  RUST_LEGENDARY_GET_INSTALL_INFO,
  RUST_LEGENDARY_IMPORT,
  RUST_LEGENDARY_INSTALL,
  RUST_LEGENDARY_LAUNCH_OPTIONS,
  RUST_LEGENDARY_LIST_UPDATEABLE,
  RUST_LEGENDARY_LOGIN,
  RUST_LEGENDARY_LOGOUT,
  RUST_LEGENDARY_MOVE_INSTALL,
  RUST_LEGENDARY_REFRESH,
  RUST_LEGENDARY_REPAIR,
  RUST_LEGENDARY_SYNC_SAVES,
  RUST_LEGENDARY_UNINSTALL,
  RUST_LEGENDARY_UPDATE,
  RUST_GOG_INSTALL_INFO,
  RUST_GOG_LIST_UPDATEABLE,
  RUST_GOG_REFRESH,
  RUST_GOG_CHECK_OFFLINE_INSTALLER,
  RUST_GOG_UNINSTALL,
  RUST_GOG_INSTALL,
  RUST_GOG_UPDATE,
  RUST_GOG_MOVE_INSTALL,
  RUST_GOG_REPAIR,
  RUST_GOG_IMPORT,
  RUST_GOG_SYNC_SAVES,
  RUST_LAUNCH_WINDOW_RAISE,
  RUST_LAUNCH_VERIFY_WINE_PREFIX,
  RUST_DIALOG_MESSAGE,
  RUST_DIALOG_OPEN,
  RUST_DIALOG_SAVE,
  RUST_INVOKE_CHANNELS,
  RUST_STEAMSVC_REFRESH,
  RUST_STEAMSVC_SESSION_ACQUIRE,
  RUST_STEAMINSTALL_DETECT_UPDATES,
  RUST_ENGINE_BOTTLE_REMOVE_BRIDGE,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION,
  RUST_STEAMBRIDGE_DRM_PREFETCH,
  RUST_STEAMBRIDGE_INSTALL,
  RUST_STEAMBRIDGE_LAUNCH,
  RUST_STEAMBRIDGE_PLACE_SHIM,
  RUST_STEAMBRIDGE_REMOVE_ALL_COPIES,
  RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE,
  RUST_STEAMBRIDGE_UNINSTALL,
  RUST_STEAMBRIDGE_UPDATE,
  RUST_STEAMBRIDGE_VERIFY,
  RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT,
  RUST_STEAMLAUNCH_ENRICH,
  RUST_STEAMLAUNCH_INSTALL,
  RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE,
  RUST_STEAMLAUNCH_PLAY,
  RUST_STEAMLAUNCH_ROUTE,
  RUST_STEAMLAUNCH_UNINSTALL,
  RUST_STEAMLAUNCH_UPDATE,
  RUST_STEAMINSTALL_HANDOFF,
  RUST_STEAMINSTALL_HELPER_REQUEST,
  RUST_STEAMINSTALL_PRESCREEN,
  RUST_STEAMINSTALL_RESUME,
  RUST_STEAMINSTALL_SELECT_FILES,
  RUST_STEAMINSTALL_UNINSTALL_NATIVE,
  RUST_STEAMINSTALL_UPDATE_NATIVE,
  RUST_STEAMINSTALL_VALIDATE,
  UNPORTED_CHANNEL_MARKER,
  IPC_INVALID_ARGS,
  formatIpcInvalidArgsError,
  type RustInvokeChannel,
  type SidecarRpcRequest,
  type SidecarRpcResponse,
  type SidecarNotification
} from 'common/types/sidecarTransport'
import type { IpcRegistry } from './ipcRegistry'
import type { IpcValidator } from './ipcValidation'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { LogTransport } from '../logger/forwarder'
import {
  createStdoutStoreFrameSink,
  type StoreFrameSink
} from '../stores/storeFrames'

/** Guardrail against an unterminated line growing the input buffer unbounded. */
const MAX_LINE_LENGTH = 10 * 1024 * 1024 // 10 MiB

/**
 * Bound on how long a sidecar-initiated `rustInvoke` waits for Rust's response before
 * rejecting (T-28-05). Mirrors `INVOKE_TIMEOUT` in `src-tauri/src/main.rs:49`, which bounds
 * the opposite (Rust-initiated) direction the same way.
 */
const RUST_INVOKE_TIMEOUT_MS = 60_000

/**
 * Channels whose completion is gated on a HUMAN, not on machine work, and which therefore must
 * NOT carry `RUST_INVOKE_TIMEOUT_MS` (CR-04, Phase 30 code review).
 *
 * `dialog_open` blocks on a native modal the user has to interact with. Sixty seconds is well
 * inside normal file-browsing time, and the failure was silent AND wrong: the rejection was
 * swallowed by `platformApi.showOpenDialog`'s catch, which reports `{canceled: true}` — i.e.
 * the sidecar claimed "the user cancelled" while the picker was still on screen. The user's
 * later selection then arrived for an id already removed from `rustPending` and was dropped,
 * so picking a folder simply did nothing, with no error surfaced anywhere in the UI.
 *
 * Head-of-line blocking is not a concern: Rust dispatches every `rustInvoke` on its own worker
 * thread (T-28-05), and an unanswered entry here holds only a Map entry and an unref'd promise.
 *
 * Quick task 260902-8wc extends the list to the two SIBLING dialog channels. The folded todo
 * `2026-08-24-opendialog-is-missing-from-long-running-channels-...` asked for exactly this audit
 * ("check `showSaveDialog`/`dialog_save` and `dialog_message` for the same omission — all three
 * are human-in-the-loop, and only `dialog_open` got the inner exemption"), and both fail in the
 * same shape `dialog_open` did — a WRONG answer, not a visible error:
 *
 * - `dialog_message` — on timeout `platform/index.ts`'s `showMessageBox` catch resolves
 *   `{ response: safeIndex }`, the DECLINED branch. Someone who deliberates for 60s on a native
 *   confirm has it answered "no" on their behalf while the panel is still on screen; their real
 *   click then arrives for an id already deleted from `rustPending` and is dropped.
 *   `showErrorBox` swallows the same timeout.
 * - `dialog_save` — on timeout `showSaveDialog` resolves `{ canceled: true }`, i.e. it claims
 *   the user cancelled while the save panel is still open.
 *
 * Membership is granted on shape, not on a measurement: unlike the shell-side
 * `LONG_RUNNING_CHANNELS` (whose stated rule is that the bound comes back on a MEASUREMENT),
 * this list's rule is the one in the heading above — completion gated on a human rather than on
 * machine work. All three of these block on an OS panel that stays open exactly as long as the
 * person in front of it deliberates, so no wall-clock value is ever correct for them.
 *
 * Second membership rule (Phase 73, D-06/D-08): a long machine job whose completion is
 * outcome-driven rather than clock-driven. The entry holds no timer, so it is not an event-loop
 * handle and cannot delay sidecar exit. Its first members, the depot job and finalize channels,
 * were retired in Phase 90.1 (90.1-27): depot jobs run in process in `gamelib-steaminstall`, and the
 * steaminstall ops that replaced them are the thirtieth entry below.
 *
 * Third (Phase 79): the Rust CM channels. Rust bounds these (COMMAND_DEADLINE 120 s, LOGON_BOUND
 * 35 s, wrap 5 s + 15 s spacing); the generic 60 s cap would cut a reconnect short.
 *
 * Fourth (Phase 82, WR-03): `safety_remove_tree` runs a guarded recursive delete whose duration
 * scales with the install tree (tens of GB on an HDD), not with a clock. A 60 s cut-off would
 * report `failed` while Rust keeps deleting, and a retry could start a second delete over the same
 * tree. The read-only `safety_check_removal` stays bounded. Rust catches panics in dispatch and the
 * shell owns the worker thread, so an unanswered entry cannot outlive the sidecar. The entry holds
 * no timer, so the exit contract is unaffected.
 *
 * Fifth and Sixth (Phase 87, 87-18 and 87-20): `wine_runtime_download`, `wine_manager_install` and
 * `wine_manager_refresh` lost their sidecar callers in 88.1-19 (the launch's runtime and default-wine installs and
 * the release refresh run in Rust, in process), so none is a channel any more. `wine_releases_info_ready` stays:
 * it walks up to seven release feeds in turn, each with its own 60 s request limit in Rust, and the TS refresh it
 * replaces swallowed a slow feed rather than failing the caller, so a 60 s cut-off here would turn a slow network
 * into a rejected `getAlternativeWine`.
 *
 * Seventh (Phase 87, 87-24): `wine_run_command` runs a wine command with no time limit of its own (a
 * winetricks component or an installer runs for minutes) and ends on its own exit, a cancel or the app
 * shutdown. The existence check `wine_valid` stays bounded.
 *
 * Eighth (Phase 87, 87-26): `wine_discover_alternatives` refreshes an empty wine release list first (up to
 * seven feeds in turn, as `wine_releases_info_ready` does) before it looks at the disk, so it joins them.
 * `wine_discover_crossover` is one `mdfind` with its own 10 s limit and stays bounded.
 *
 * Ninth (Phase 87, 87-34): `wine_dxvk_install_remove` downloads a DXVK-family release when it is not cached and
 * runs the registry commands for the prefix, so it has no limit of its own beyond the app shutdown.
 *
 * Tenth (Phase 87, 87-35): the Winetricks calls that read the catalog or run a verb. `wine_winetricks_apply` and
 * `wine_winetricks_available` read the catalog, whose first read downloads the winetricks script and lists it;
 * `wine_winetricks_install` runs one winetricks per verb. None has a limit of its own beyond the app shutdown.
 * `wine_winetricks_installed` reads one log file and stays bounded.
 *
 * Eleventh (Phase 87, 87-36): `wine_run_command_for_game` runs one wine command on a game (a winecfg, an installer, a
 * known-fix program with `wait` true): it ends with the program or the app shutdown, with no limit of its own.
 * `wine_tool_call` is the same for the Wine tool buttons (winecfg, Run EXE in prefix).
 *
 * Twelfth (Phase 87, 87-42): `engine_bottle_prepare` may download DXVK and run the restore through the engine's own
 * Wine: it has no limit of its own beyond the app shutdown. The wineserver stop (its own 15 s cap), the marker, ledger,
 * removal and selection ops are bounded. (The fallback creation, which ran `wineboot -i` and `wineserver -w` before it
 * installed DXVK, left this list in 96.1-09: the bridge provision is `steambridge_bottle_provision`, a long channel.)
 *
 * Thirteenth (Phase 87, 87-52): `engine_launch_select` is the whole launch-time engine step, which may download the
 * 228 MB pinned engine and run the bottle switch: no limit of its own beyond the app shutdown. The end
 * of a launch is bounded.
 *
 * Fourteenth (Phase 87, 87-54): `engine_decide_launch` and `engine_preflight_crossover` run the G29 pre-flight, up to two
 * 15 s `--demo-status` probes with a 2 s settle between them and a capped wineserver stop after each, which together can
 * pass the generic 60 s cap; the TS they replace had no cap at all. Each probe, stop and spawn carries its own limit in
 * Rust and the app shutdown ends them, so no entry can outlive the sidecar. `engine_decide_creation`,
 * `engine_is_crossover_missing` and `engine_cx_resolve_bin_dir` are presence checks and stay bounded.
 *
 * Fifteenth (Phase 87, 87-55): `engine_run_tool` runs one of five allowlisted tools with the caller's own `timeoutMs`; the
 * bridge's runner clone is a `cp -R` of a CrossOver bundle that takes minutes, and the TS runner it replaces had no cap
 * of its own beyond that timeout. Rust bounds every run by it, an `engine_cancel` and the app shutdown, so no entry can
 * outlive the sidecar. `engine_cancel` is a lookup and stays bounded.
 *
 * Sixteenth (Phase 87, 87-56a): `engine_resolve_tool_settings` with `ensureBottle` may create the game's bottle (a
 * `wineboot` and the pinned-engine download); the TS it replaces had no cap. The bottle flight is bounded by its own
 * creation timeout, an `engine_cancel` is not wired to it, and the app shutdown ends it, so no entry can outlive the
 * sidecar. `engine_non_crossover_engine` is a disk read and stays bounded.
 *
 * Seventeenth (Phase 87, 87-56a): `engine_fallback_ensure` is the first-need download of the pinned engine, a ~228 MB archive
 * the TS reporter let run with no cap of its own beyond the caller's abort. Rust bounds it by its cancel id
 * (`engine_cancel`) and the app shutdown (D-17), so no entry can outlive the sidecar.
 *
 * Eighteenth (Phase 88.1, 88.1-08): `launch_verify_wine_prefix` creates a missing wine prefix with a `wineboot --init`
 * (or umu's `createprefix`) and waits for it when the prefix has no registry yet, which a cold prefix can take past 60 s
 * (`haveToWait`); the TS it replaces had no cap. The wine command core runs it as a Helper, bounds and reaps it, and
 * the app shutdown cancels it, so no entry can outlive the sidecar. The other `launch_*` channels are pure computations
 * or one disk read and stay bounded.
 *
 * Nineteenth (Phase 88.1, 88.1-15): `launch_prepare` may download the umu runtime when the game runs under Proton, is online
 * and no `umu-run` is on the `PATH` (an archive of tens of megabytes plus an extraction, T-88.1-27), and probes Gamescope
 * with a helper. Rust bounds every spawn and download and the app shutdown ends them, so no entry can outlive the sidecar.
 *
 * Twentieth (Phase 88.1, 88.1-15): `launch_prepare_wine_begin` creates a missing wine prefix (a `wineboot` that a cold prefix
 * can hold past 60 s) and reads the CrossOver bottle and the Winetricks log. The wine command core bounds and reaps each
 * child (T-88.1-37) and the app shutdown cancels it, so no entry can outlive the sidecar.
 *
 * Twenty-first (Phase 88.1, 88.1-15): `launch_prepare_wine_finish` may install a Winetricks verb, a DXVK-family tool, the EAC or
 * BattlEye runtime or a known-fix overlay, and run a known fix's programs in the prefix, each of which can exceed 60 s. Rust
 * bounds each step (Helper timeouts, download cancels) and the app shutdown ends them (T-88.1-37).
 *
 * Twenty-second (Phase 88.1, 88.1-16): `launch_check_wine_before_launch` asks the user through a native dialog (a human
 * answers, with no time limit, as the TS `showMessageBox` it replaces) and may download and install a default wine, an
 * archive of hundreds of megabytes. The dialog waits for the person and the install carries its own cancel; the app
 * shutdown ends both (T-88.1-41). `launch_epic_service_offline` makes one status request with the engine fetch's own
 * timeout and stays bounded.
 *
 * Twenty-third (Phase 88.2, 88.2-15): `launch_runner_call` runs one store CLI command (legendary, gogdl, nile, comet, a sideload
 * script) to its end, as long as the install, update, repair or game it hosts takes; the TS `callRunner` it replaces had no
 * timeout either. Rust bounds the run by its abort id, `launch_runner_kill` on the stream id and the app shutdown (the
 * registrant and the shutdown token), so no entry can outlive the sidecar. `launch_runner_kill` and `launch_runner_abort` are
 * lookups that end a run and stay bounded.
 *
 * Twenty-fourth (Phase 88.2, 88.2-17): `launch_wine_command` runs one wine command for as long as the game or installer it hosts
 * takes (the TS `runWineCommand` it replaces had no timeout either), `launch_wine_path` runs `winepath` through that same
 * command core (88.3-19 retired `launch_script_run`, which ran a game's before or after launch script: the Rust funnel runs
 * those in process and nothing in the sidecar called it). Rust bounds each by the tracked kill and the app shutdown (the
 * registrant and the shutdown token), so no entry can outlive the sidecar.
 *
 * Twenty-fifth (Phase 88.2, 88.2-17): `launch_spawn_async` runs one program to its end (an installer, an archive move) for as
 * long as it takes, as the TS `spawnAsync` it replaces did; the stream-id kill, the caller's timeout when it passes one and the
 * app shutdown end it. `launch_tracked_kill`, `launch_tracked_kill_all`, `launch_games_running` and (quick 261204-l6w)
 * `launch_games_list` are registry lookups and signals bounded by the child grace and stay bounded.
 *
 * Twenty-sixth (Phase 88.2, 88.2-20): `launch_ask_force_uninstall` asks the user whether to remove a game whose folder is gone from
 * the installed list, through a native dialog a person answers with no limit, and on Yes waits on the manager hooks over
 * `launchManagerCall` (the TS `askForceUninstall` it replaces waited on the same dialog). The shutdown token ends it, as it ends
 * the dialog channels.
 *
 * Twenty-seventh (Phase 88.3, 88.3-06): `launch_run` is one whole Play through the Rust launch funnel. It answers when the game's
 * process is over (the funnel waits on the TS `launch` hook over `launchManagerCall` for the session), which can be hours, so no
 * wall-clock value is right for it. The funnel holds its own registrant and the shutdown token ends it, so no entry can outlive
 * the sidecar; a second Play of the same game joins the first rather than starting another.
 *
 * Twenty-eighth (Phase 88.3, 88.3-11): `launch_flight_wait` is the joiner half of the one Rust single-flight table. A joiner waits for
 * the whole dispatch of the leader it joined (a Steam launch or a game session), which can be hours. It ends when the leader settles,
 * when the leader's flight is released because the sidecar went away (the shell answers `abandoned` to every joiner at sidecar EOF)
 * and on the shutdown token. `launch_flight_begin` and `launch_flight_end` are lookups under one lock and stay bounded.
 * (96.4-06: retired; the funnel runs the begin and wait in process.)
 *
 * Twenty-ninth (Phase 88.3, 88.3-13, WR-08 of the 88.3 review): `launch_window_raise` runs `osascript` as a Helper with no time limit of its
 * own, by design: a first run waits on the Automation consent prompt for as long as the person takes. Its loop is bounded (at most 12 attempts
 * 1.5 s apart and one 2.5 s settle re-raise, about 21 s without a prompt), but a prompt on the table outlasts any wall-clock value, and a 60 s
 * cut-off there would log a failed raise while Rust carries on. The shutdown token and the raise's registrant end it, so no entry can outlive
 * the sidecar.
 *
 * Thirtieth (Phase 90.1, 90.1-19, Headline 11 / A3): the long Steam install ops run a whole download, a depot verify, a
 * Steam-side uninstall or verify (`--wait` up to six hours), a MoveApp or a redist download, as `depot_job_run` did. Each
 * holds a Rust registrant and a shutdown watch, `steaminstall_cancel` ends it, and sidecar EOF cancels every one, so none
 * outlives the sidecar.
 *
 * Thirty-first (Phase 90.2, 90.2-20): `steamlaunch_play` and `steamlaunch_launch_without_steam_once` lead or join the one
 * Steam flight. A joiner waits for the leader's whole dispatch, which can hand the flight to the TS bridge arm for as long
 * as a bridge launch takes, as the funnel's in-process wait does; a leader can wait out a Restart Steam now (its 30 s quit wait)
 * and the Play gate. The TS dispatch they replace had no timeout. Each op holds a Rust registrant and runs on the current
 * sidecar session, which sidecar EOF cancels, so none outlives the sidecar. Not dialog channels.
 *
 * Thirty-second (Phase 90.2 code review, CR-01): `steamlaunch_install`, `steamlaunch_update` and `steamlaunch_uninstall` run
 * `steaminstall_install`, `steaminstall_update_native` and `steaminstall_uninstall_native` in process (a whole depot
 * download, a native update, a Steam-side uninstall wait of up to six hours), so each is unbounded for the same reason as
 * the install op it wraps. Under the 10-minute long ceiling a big download would reject on the TS side while Rust carried
 * on. Each holds a Rust registrant on the current sidecar session, which sidecar EOF cancels. Not dialog channels.
 *
 * Thirty-third (Phase 91, 91-19): `legendary_install` and `legendary_update` run `legendary install` and `legendary update` to their end,
 * as long as the download takes (the TS `LegendaryGame.install` and `update` they replace had no timeout either). The run is observed under
 * the app name's abort id, which the TS abort registry forwards to `launch_runner_abort`; the crate's `guarded` registrant and the shutdown
 * token end it, so no entry can outlive the sidecar.
 *
 * Thirty-fourth (Phase 91.1, 91.1-12): `legendary_logout` runs `legendary auth --delete`, then the storage and cookie wipe through the
 * shell's login window (each step waits on a page load or the cookie store) and the credential cleanup. The TS `LegendaryUser.logout`
 * it replaces had no timeout, and a 60 s cut-off would reject the sign-out while Rust still carried on, so the user would see a failed
 * sign-out that then completes. The app shutdown ends it (the crate holds a `legendary-logout` registrant). `legendary_login`
 * runs `legendary auth --code` and the account read; the TS `login` it replaces had no timeout either, and a 60 s cut-off would report
 * a failed sign-in for an account that then signs in. The abort id `legendary-login` and the shutdown end it. `legendary_probe` (ended by
 * the probe's 45 s bound-abort by its id) and `legendary_is_logged_in` (one file existence check) stay bounded.
 *
 * Thirty-fifth (Phase 91.1, 91.1-23): the six long generic legendary ops each run a legendary command (or a file copy) to its end, and the
 * TS they replace had no timeout. `legendary_repair` verifies and re-downloads the files of an install; `legendary_uninstall` has legendary
 * delete an install's files; `legendary_move_install` copies the whole install to its new folder; `legendary_import` verifies the files of
 * the folder it is given; `legendary_sync_saves` uploads or downloads the save files of a cloud sync; `legendary_change_install_path` runs
 * `legendary move --skip-move`, one legendary command to its end. A 60 s cut-off would reject the call while Rust carried on. Each holds
 * the crate's `guarded` registrant and the shutdown token ends it, so no entry can outlive the sidecar (a legendary run is also observed
 * under the app name's abort id, which the TS abort registry forwards to `launch_runner_abort`). The long reads (`get_install_info`, `launch_options`, `refresh`, `list_updateable`, `extra_info`) are in the thirty-sixth note; the single-file reads, `force_uninstall`, `apply_mac_arch` and `library_init` stay bounded.
 *
 * Thirty-sixth (Phase 91.1, 91.1-26, WR-04 of the 91.1 review, UAT gap G-91.1-4): five long read-style legendary ops. `legendary_get_install_info` and `legendary_launch_options` run `legendary info` up to four times (a manifest-less answer is asked for again three times), each a network call. `legendary_refresh` runs legendary's account list and then loads every title's metadata for the whole account; a fresh sign-in is the slow case. `legendary_list_updateable` runs a network update check. `legendary_extra_info` makes up to three sequential HTTP fetches: the product slug, the store-content API and the GraphQL sandbox. The TS they replace had no timeout, and a 60 s cut-off would reject the caller while Rust carried on, the failure-that-then-completes the thirty-fourth note describes. Each holds the crate's `guarded` registrant and the shutdown token ends it, so no entry can outlive the sidecar. The entry holds no timer, so the exit contract is unaffected. `legendary_library_init` stays bounded, because Rust bounds its init and sweep at `LIBRARY_INIT_TIMEOUT` (45 s), inside the generic cap.
 *
 * Thirty-seventh (Phase 91.2, 91.2-09): `legendary_default_save_path` is the save-sync dialog's default path for an Epic title. It runs `legendary sync-saves <app> --skip-upload --skip-download --accept-path`, a network call the TS `getDefaultLegendarySavePath` ran without a timeout, and a 60 s cut-off would answer the dialog an error while Rust carried on and wrote the path. Rust bounds the run's silence (the D-51 idle bound, `ReadBounds::DEFAULT.idle`), the run is observed under the abort id `<app>-savePath`, and the crate's `guarded` registrant and the shutdown token end it at exit, so no entry can outlive the sidecar. The entry holds no timer, so the exit contract is unaffected.
 *
 * Thirty-eighth (Phase 91.2, 91.2-10): `legendary_cleanup` runs `legendary cleanup`, a long runner call the TS `startLegendaryCleanup` ran fire-and-forget with no timeout (the call is not awaited, but its request still waits on the reply, and a 60 s cut-off would log a failure while Rust carried on). Rust bounds the run's silence (the D-51 idle bound, `ReadBounds::DEFAULT.idle`), the run is observed under the logout's abort id `legandary-cleanup`, and the crate's `guarded` registrant and the shutdown token end it at exit, so no entry can outlive the sidecar. The entry holds no timer, so the exit contract is unaffected. `legendary_clear_cache` stays on the generic bound: it clears three stores and runs no child.
 *
 * Thirty-ninth (Phase 95.1, 95.1-07, A4): `steambridge_redist_install` runs a game's shared redistributable pass: a download of
 * the shared depots, then several installers of up to 300 s each, one after another. Together they outlast the 10-minute LONG
 * ceiling, so a finite one would reject on the TS side while Rust carried on. The run registers with the cancel table
 * (`steaminstall_cancel` by app id reaches it) and holds a shutdown registrant, so a quit ends it. Not a dialog channel.
 * (96.4-06: the channel is retired; the bridge install and launch run the pass in process.)
 *
 * Fortieth (Phase 95.2, 95.2-06): `steambridge_install` runs the whole bridge install of one game: the depot download in
 * process, then (95.2-07 onward) the shim placement and the shared redist pass, whose installers run up to 300 s each. Together
 * they outlast the 10-minute LONG ceiling, so a finite one would reject on the TS side while Rust carried on. The op registers
 * with the cancel table (`steaminstall_cancel` by app id reaches it) and holds a shutdown registrant, and one install per app id
 * runs at a time. Not a dialog channel. `steambridge_install_finish` stays on the default ceiling: a marker write, one frame
 * and one toast hand-off.
 *
 * Forty-first (Phase 95.3, 95.3-10): `steambridge_update` and `steambridge_verify` run the unbounded depot jobs in process: an
 * update downloads the delta of a game (and adds or removes opt-in DLC depots), a verify re-reads and repairs the install, then
 * each runs the shim placement and the shared redist pass. Under the 10-minute LONG ceiling a big download would reject on the
 * TS side while Rust carried on. Each registers with the cancel table (`steaminstall_cancel` by app id reaches it) and holds a
 * shutdown registrant, and one op per app id runs at a time. Not dialog channels.
 *
 * Forty-second (Phase 96.2, 96.2-11): `steambridge_launch` runs a bridged Play from its prepared inputs: the helper's Steam
 * wait (up to 60 s) and READY wait (20 s), then the shared redist pass, whose installers run up to 300 s each, before the wine
 * child is spawned and the op answers. Together they outlast the 10-minute LONG ceiling, so a finite one would reject on the TS
 * side while Rust carried on. Each wait is bounded in Rust and ends on shutdown (the op holds a shutdown registrant), and the
 * op answers at the spawn, never when the game ends. Not a dialog channel. `steambridge_session_stop` and
 * `steambridge_session_phase` stay on the default ceiling: a stop is a capped bottle stop and a helper stop, the phase a
 * registry read.
 *
 * Forty-third (Phase 96.3, 96.3-12): `steambridge_remove_all_copies` sweeps every install copy a Steam title has, one after
 * another: the native Steam folder, the shared bottle's copy and the title's own per-game bridge bottle, each a guarded
 * recursive delete whose duration scales with the install tree, not a clock. The TS sweep it replaces had no timeout, and a
 * finite ceiling would answer `sweep failed` to the renderer while Rust carried on deleting. The op holds a shutdown
 * registrant and takes the app's uninstall flight (a second sweep or uninstall of the same app answers `:busy`), so a quit
 * ends it and none outlives the sidecar. Not a dialog channel.
 *
 * Forty-fourth (Phase 97.1, 97.1-11, D-15): `steambridge_drm_prefetch` warms the DRM mode's downloads at the end of a bridge install
 * and update: the CrossOver allowlist, the `lsteamclient` component (300 s), the patched runner clone, whose `cp` alone may take
 * 900 s, and the genuine Valve client (600 s). Together they outlast the 10-minute LONG ceiling, so a finite one would reject on
 * the TS side while Rust carried on. Rust bounds each step; the op holds a `steambridge-drm` shutdown registrant for exactly its
 * run and a quit ends it with no half-built runner, component or Valve client. It never rejects on work failure (a failed step is
 * an `error` reply and Play retries). Not a dialog channel.
 *
 * Forty-fifth (Phase 92.1, 92.1-01): four long GOG library ops. `gog_refresh` lists the whole account and loads every game's metadata (a fresh sign-in is the slow case); `gog_install_info` runs `gogdl info` and the GOG network; `gog_list_updateable` asks GOG for the builds of every installed game; `gog_check_offline_installer` runs gogdl and the network. The TS they replace had no timeout, and a 60 s cut-off would reject a call while Rust carried on. Each holds the crate's `guarded` registrant and the shutdown token ends it, so no entry can outlive the sidecar; the entries hold no timer, so the exit contract is unaffected. The other eight GOG library channels read memory, a file or one short call and stay on the generic bound.
 *
 * Forty-sixth (Phase 92.1, 92.1-02): the long GOG write channels. `gog_uninstall` runs the game's uninstaller (a Windows run waits behind a permission prompt) and then deletes the install folder, `gog_install` and `gog_update` run gogdl downloads that last as long as the game is big, `gog_move_install` copies the install, `gog_repair` verifies and re-downloads it, `gog_import` reads the game folder and runs gogdl, `gog_sync_saves` runs gogdl against GOG's cloud. The TS they replace had no timeout, and a 60 s cut-off would reject a call while Rust carried on. Each holds the crate's `guarded` registrant and the shutdown token ends it, so no entry can outlive the sidecar; the entries hold no timer, so the exit contract is unaffected. The other GOG write and probe channels read a store or one short call and stay on the generic bound.
 */
const UNBOUNDED_RUST_CHANNELS: readonly string[] = [
  RUST_DIALOG_OPEN,
  RUST_DIALOG_MESSAGE,
  RUST_DIALOG_SAVE,
  RUST_STEAMCM_PRODUCT_INFO,
  RUST_STEAMCM_DEPOT_KEY,
  RUST_STEAMCM_MANIFEST_REQUEST_CODE,
  RUST_STEAMCM_CONTENT_SERVERS,
  RUST_STEAMCM_ANON_PRODUCT_INFO,
  RUST_SAFETY_REMOVE_TREE,
  RUST_WINE_RELEASES_INFO_READY,
  RUST_WINE_RUN_COMMAND,
  RUST_WINE_DISCOVER_ALTERNATIVES,
  RUST_WINE_DXVK_INSTALL_REMOVE,
  RUST_ENGINE_BOTTLE_PREPARE,
  RUST_ENGINE_LAUNCH_SELECT,
  RUST_ENGINE_DECIDE_LAUNCH,
  RUST_ENGINE_PREFLIGHT_CROSSOVER,
  RUST_ENGINE_RUN_TOOL,
  RUST_ENGINE_RESOLVE_TOOL_SETTINGS,
  RUST_ENGINE_FALLBACK_ENSURE,
  RUST_WINE_WINETRICKS_APPLY,
  RUST_WINE_WINETRICKS_AVAILABLE,
  RUST_WINE_WINETRICKS_INSTALL,
  RUST_WINE_RUN_COMMAND_FOR_GAME,
  RUST_WINE_TOOL_CALL,
  RUST_LAUNCH_VERIFY_WINE_PREFIX,
  RUST_LAUNCH_PREPARE,
  RUST_LAUNCH_PREPARE_WINE_BEGIN,
  RUST_LAUNCH_PREPARE_WINE_FINISH,
  RUST_LAUNCH_CHECK_WINE_BEFORE_LAUNCH,
  RUST_LAUNCH_RUNNER_CALL,
  RUST_LAUNCH_WINE_COMMAND,
  RUST_LAUNCH_WINE_PATH,
  RUST_LAUNCH_SPAWN_ASYNC,
  RUST_LAUNCH_ASK_FORCE_UNINSTALL,
  RUST_LAUNCH_RUN,
  RUST_LAUNCH_WINDOW_RAISE,
  RUST_STEAMINSTALL_RESUME,
  RUST_STEAMINSTALL_UPDATE_NATIVE,
  RUST_STEAMINSTALL_UNINSTALL_NATIVE,
  RUST_STEAMINSTALL_VALIDATE,
  RUST_STEAMINSTALL_HELPER_REQUEST,
  RUST_STEAMINSTALL_SELECT_FILES,
  RUST_STEAMBRIDGE_DRM_PREFETCH,
  RUST_STEAMBRIDGE_INSTALL,
  RUST_STEAMBRIDGE_LAUNCH,
  RUST_STEAMBRIDGE_REMOVE_ALL_COPIES,
  RUST_STEAMBRIDGE_UPDATE,
  RUST_STEAMBRIDGE_VERIFY,
  RUST_STEAMLAUNCH_PLAY,
  RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE,
  RUST_STEAMLAUNCH_INSTALL,
  RUST_STEAMLAUNCH_UNINSTALL,
  RUST_STEAMLAUNCH_UPDATE,
  RUST_LEGENDARY_INSTALL,
  RUST_LEGENDARY_UPDATE,
  RUST_LEGENDARY_LOGOUT,
  RUST_LEGENDARY_LOGIN,
  RUST_LEGENDARY_REPAIR,
  RUST_LEGENDARY_UNINSTALL,
  RUST_LEGENDARY_MOVE_INSTALL,
  RUST_LEGENDARY_IMPORT,
  RUST_LEGENDARY_SYNC_SAVES,
  RUST_LEGENDARY_CHANGE_INSTALL_PATH,
  RUST_LEGENDARY_GET_INSTALL_INFO,
  RUST_LEGENDARY_LAUNCH_OPTIONS,
  RUST_LEGENDARY_REFRESH,
  RUST_LEGENDARY_LIST_UPDATEABLE,
  RUST_LEGENDARY_EXTRA_INFO,
  RUST_LEGENDARY_DEFAULT_SAVE_PATH,
  RUST_LEGENDARY_CLEANUP,
  RUST_GOG_REFRESH,
  RUST_GOG_INSTALL_INFO,
  RUST_GOG_LIST_UPDATEABLE,
  RUST_GOG_CHECK_OFFLINE_INSTALLER,
  RUST_GOG_UNINSTALL,
  RUST_GOG_INSTALL,
  RUST_GOG_UPDATE,
  RUST_GOG_MOVE_INSTALL,
  RUST_GOG_REPAIR,
  RUST_GOG_IMPORT,
  RUST_GOG_SYNC_SAVES
]

/**
 * Channels that outlast the generic 60 s cap but still get a finite ceiling (WR-07, Phase 88 code review).
 *
 * `knownfix_apply_registry` applies a Steam game's tier-2 registry fixes, one `reg add` helper after another
 * with its own 15 s limit; `knownfix_resolve_overlay_env` installs a known-fix overlay on demand, a download
 * with its own 120 s limit. A 60 s cut-off would fail a launch Rust is still carrying on, so they are out of
 * the generic cap. They are not human-gated, though, and every bridge launch awaits both before the game starts: Rust bounds each step,
 * but the shell's thread, argument decode and reply frame sit outside that bound, so a lost reply would hang
 * the launch with no log line. Ten minutes comfortably exceeds the worst case in Rust (120 s plus several 15 s
 * helpers) and still ends a lost reply with a named rejection, which the settle helpers turn into a warning.
 *
 * Phase 90 (P-08) adds `steamsvc_session_acquire` and `steamsvc_refresh`: an acquire opens a CM logon (and may wait on a
 * Keychain read, which the shell bounds itself) and a Refresh runs the whole library sync. Both outlast the generic cap,
 * and neither is human-gated, so each gets the same finite ceiling instead of the generic 60 s or no bound at all.
 *
 * Phase 90.1 (90.1-19, Headline 11) adds the bounded Steam install ops that still outlast 60 s: the hand-off (its client
 * gate and InstallApp request), an update-detection pass (one batched PICS read per pass) and the prescreen. Rust bounds
 * each; the ceiling only ends a lost reply. (The update estimate and the bridge update context were here too; 95.3-20
 * retired both channels: the bridge update asks for them in process.)
 *
 * Phase 90.2 (90.2-20) adds the Steam route reads (the launch and install reads open an authenticated session and run the
 * CrossOver preflight) and the direct-launch verdict (a PICS read). Rust bounds each step; the ceiling only ends a lost
 * reply. (The install, uninstall and update routes are NOT here: they run the unbounded `steaminstall_*` ops in process, so
 * they are unbounded; see the thirty-second note on `UNBOUNDED_RUST_CHANNELS`.)
 *
 * Phase 90.2 code review (WR-02) adds `steamlaunch_enrich`: the op waits for one of five metadata fetch slots (each fetch is
 * bounded at 15 s in Rust), so a library render that asks about more than about 20 un-enriched games queues each request
 * past the generic 60 s cap, while Rust runs on. Rust bounds each wait; the ceiling only ends a lost reply.
 *
 * Phase 95 gap closure (95-18, WR-03) adds `steambridge_resolve_launch_exe` and `steambridge_place_shim`.
 * resolve_launch_exe can make an anonymous PICS read and then an open-session one (25 s each) plus connect and acquire, so
 * it outlasts the generic 60 s cap; place_shim walks up to 512 PEs and writes. Rust bounds each step and holds the
 * `steambridge` shutdown registrant (95-18), and the ceiling only ends a lost reply. A TS timeout under 60 s used to
 * narrow to "no exe" and fail Play for a title that would have resolved.
 *
 * Phase 95.1 (95.1-14) adds `engine_bottle_remove_bridge`: a Steam game's per-game bridge bottle removal stops the
 * wineserver, runs the capped `cxbottle --delete` and then deletes the bottle tree, which can be gigabytes. Rust bounds each
 * step; the ceiling only ends a lost reply.
 *
 * 95.3-07 adds `steambridge_uninstall`: the uninstall runs the per-game removal, which stops the wineserver, runs the capped
 * `cxbottle --delete` and deletes the tree, which can be gigabytes. Rust bounds each step; the ceiling only ends a lost reply.
 *
 * 96-15 adds `steambridge_helper_ensure`: a bridged Play's helper readiness can hold up to 60 s for Steam plus the last
 * READY wait; Rust bounds each step and ends on shutdown, and the ceiling only ends a lost reply. (`steambridge_other_session`
 * and `steambridge_play_here` stay on the default ceiling: their own bounds are 12 s and 15 s.)
 * (96.4-06: `steambridge_helper_ensure` is retired; the launch op runs the readiness in process.)
 *
 * 96.1-07 adds `steambridge_bottle_provision`: a bottle create runs up to the engine's 120 s cap (the built-in engine's wineboot
 * longer). Rust bounds the create, ends it on `steambridge_bottle_provision_cancel` and on the app shutdown token; the ceiling
 * only ends a lost reply. (`_provision_cancel` and `steambridge_bottle_discard` stay on the default ceiling: one marks a flag
 * and asks the engine to end its create, the other runs one capped removal.)
 */
const LONG_RUST_CHANNELS: readonly string[] = [
  RUST_KNOWNFIX_APPLY_REGISTRY,
  RUST_KNOWNFIX_RESOLVE_OVERLAY_ENV,
  RUST_STEAMSVC_SESSION_ACQUIRE,
  RUST_STEAMSVC_REFRESH,
  RUST_STEAMINSTALL_HANDOFF,
  RUST_STEAMINSTALL_DETECT_UPDATES,
  RUST_STEAMINSTALL_PRESCREEN,
  RUST_STEAMLAUNCH_ROUTE,
  RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT,
  RUST_STEAMLAUNCH_ENRICH,
  RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE,
  RUST_STEAMBRIDGE_PLACE_SHIM,
  RUST_STEAMBRIDGE_UNINSTALL,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION,
  RUST_ENGINE_BOTTLE_REMOVE_BRIDGE
]

/** The ceiling for a [`LONG_RUST_CHANNELS`] channel. */
const RUST_LONG_INVOKE_TIMEOUT_MS = 10 * 60_000

function isValidRequest(value: unknown): value is SidecarRpcRequest {
  if (!value || typeof value !== 'object') return false
  const request = value as Partial<SidecarRpcRequest>
  return (
    typeof request.id === 'string' &&
    (request.kind === 'invoke' ||
      request.kind === 'send' ||
      request.kind === 'openExternal') &&
    typeof request.channel === 'string' &&
    Array.isArray(request.args)
  )
}

export type DispatchRegistry = Pick<IpcRegistry, 'getHandler' | 'getListeners'>

/**
 * The head of an inbound `invoke` frame as the Rust shell serialises it (`SidecarRpcRequest`'s
 * field order puts `id` first, then `kind`), so the id is readable from the first bytes of a
 * frame too large to parse.
 */
const OVERSIZED_INVOKE_HEAD = /^\s*\{"id":"([^"\\]{1,64})","kind":"invoke"/

export interface SidecarRpcDeps {
  /** Inbound-frame validator (Phase 67 D-08..D-11), one per boot. */
  validator: IpcValidator
}

export interface SidecarRpc {
  start: (input: Readable, output: Writable, ipc: DispatchRegistry) => void
  pushFrontendMessage: (channel: string, ...args: unknown[]) => void
  requestOpenExternal: (url: string) => void
  requestRustInvoke: <C extends RustInvokeChannel>(
    channel: C,
    args: RustInvokeArgsOf<C>
  ) => Promise<unknown>
  /**
   * The log forwarder's view of this transport (Phase 84): `kind:"log"` frames on the same output
   * stream, with the write callback and drain signal the forwarder needs for backpressure.
   */
  logTransport: LogTransport
  /**
   * The store mirror's view of this transport (Phase 85): `kind:"store"` frames on the same output
   * stream, written in call order, held (not lost) until `start()` attaches the output. Stdout
   * stays JSON frames only.
   */
  storeFrameSink: StoreFrameSink
}

/**
 * The stdio transport as a per-boot instance (66.4-15, D-05): `rustPending`, the bound output
 * stream and the pre-bind line buffer live in this closure, so two instances never resolve each
 * other's pending ids or share frames. Built by the 'sidecar-rpc' boot step; 'rpc-server' calls
 * `start()`.
 */
export function createSidecarRpc(deps: SidecarRpcDeps): SidecarRpc {
  const { validator } = deps
  /**
   * id -> the pending Promise's settle functions + its timeout handle, for `rustInvoke`.
   * `timer` is `null` for the `UNBOUNDED_RUST_CHANNELS` above.
   */
  const rustPending = new Map<
    string,
    {
      resolve: (value: unknown) => void
      reject: (error: Error) => void
      timer: NodeJS.Timeout | null
    }
  >()

  /**
   * IN-04 (`34.2-REVIEW.md` round 1): NOT defaulted to `process.stdout`.
   *
   * This used to be `let outputStream: Writable = process.stdout`, bound to the
   * real stream only when `startRpcServer()` runs. Anything that pushed a frame
   * BEFORE that bind therefore wrote straight to real stdout, ignoring whatever
   * stream the caller was about to inject. Three producers routinely get in
   * ahead of the bind:
   *
   *   - `bootstrap.ts:40`'s `import './handlers'` runs at MODULE scope and
   *     constructs every store manager long before `init()` is called.
   *   - Until Phase 85 (D-06), `init()` floated the TS migration system's run
   *     well above its own `startRpcServer()` call, and a migration wrote its
   *     applied-ids store -- a real `storeChanged` push in PRODUCTION, not only
   *     under Jest. That system is deleted; the queue stays for the others.
   *   - Test setup that touches a store before starting its sidecar.
   *
   * Under Jest that put 77 transport frames on the real terminal across the
   * backend suite -- including store payloads -- and made every one of them
   * unassertable, since they never reached the suite's injected `PassThrough`.
   * IN-04 saw ONE of them: only the first leak per suite is visible, because
   * after the first `startRpcServer()` the binding points at that test's
   * now-dead stream and later writes are silently discarded instead.
   *
   * Frames are queued until a stream is bound and flushed in order on bind.
   * Production behaviour is unchanged in substance: the bind at
   * `startRpcServer()` happens far above the `READY_SENTINEL` write, so early
   * frames still reach the same pipe ahead of READY, just after the transport
   * exists rather than before it.
   */
  let outputStream: Writable | null = null
  const pendingLines: { line: string; onWritten?: () => void }[] = []
  /** Log-forwarder `onReady` listeners waiting for an output to be attached. */
  const outputReadyListeners: (() => void)[] = []

  function writeLine(value: unknown): void {
    const line = `${JSON.stringify(value)}\n`
    if (outputStream === null) {
      pendingLines.push({ line })
      return
    }
    outputStream.write(line)
  }

  /**
   * Writes one already-serialised frame (the caller built the JSON text) with its newline, through
   * the same hold-until-attached rule as `writeLine`, so a store frame keeps its place in the
   * ordered stream whether or not the output is attached yet.
   */
  function writeSerialized(json: string): void {
    const line = `${json}\n`
    if (outputStream === null) {
      pendingLines.push({ line })
      return
    }
    outputStream.write(line)
  }

  /**
   * Binds the output stream and flushes anything `writeLine` buffered before it
   * existed, in the order it was produced. Called by `start()`.
   */
  function attachOutput(output: Writable): void {
    outputStream = output
    const queued = pendingLines.splice(0, pendingLines.length)
    for (const { line, onWritten } of queued) {
      output.write(line, onWritten)
    }
    for (const listener of outputReadyListeners.splice(0)) listener()
  }

  /**
   * The log forwarder's transport (Phase 84). `send` returns false while no output is attached: the
   * frame is HELD here (not lost) and written, in order, when `start()` attaches the output, which
   * is also when `onReady` fires. Once attached it returns the stream's own `write` result (false =
   * accepted, backed up: wait for 'drain'). Log frames ride the same stream as every other frame,
   * so the sidecar's stdout stays JSON frames only.
   */
  const logTransport: LogTransport = {
    send(frame, onWritten) {
      const line = `${JSON.stringify(frame)}\n`
      if (outputStream === null) {
        pendingLines.push({ line, onWritten })
        return false
      }
      return outputStream.write(line, onWritten)
    },
    onReady(listener) {
      if (outputStream === null) {
        outputReadyListeners.push(listener)
        return
      }
      outputStream.once('drain', listener)
    }
  }

  const storeFrameSink = createStdoutStoreFrameSink(writeSerialized)

  async function dispatchInvoke(
    request: SidecarRpcRequest,
    ipc: DispatchRegistry
  ): Promise<void> {
    const handler = ipc.getHandler(request.channel)
    if (!handler) {
      // Tagged as an expected seam gap rather than a malfunction: in the walking skeleton
      // only a curated handful of channels are registered, so every one of the ~217 unported
      // endpoints lands here by design (SEAM.md § Deferred). The renderer uses this marker to
      // avoid treating a documented gap as a fatal bootstrap error. The response is still
      // ok:false — the promise rejects honestly, only its *reason* is classified.
      const response: SidecarRpcResponse = {
        id: request.id,
        ok: false,
        error: `${UNPORTED_CHANNEL_MARKER} No handler registered for channel '${request.channel}'`
      }
      writeLine(response)
      return
    }
    // Phase 67 D-08/D-11: validate before the handler runs; failure travels the ordinary
    // {id, ok:false, error} path with a typed marker.
    const verdict = validator.validateInbound(
      request.channel,
      'invoke',
      request.args
    )
    if (!verdict.ok) {
      validator.logRejection('invoke', verdict)
      writeLine({
        id: request.id,
        ok: false,
        error: formatIpcInvalidArgsError({
          code: IPC_INVALID_ARGS,
          channel: verdict.channel,
          paths: verdict.paths,
          codes: verdict.codes
        })
      })
      return
    }
    try {
      const result = await handler(undefined, ...request.args)
      const response: SidecarRpcResponse = { id: request.id, ok: true, result }
      writeLine(response)
    } catch (error) {
      const response: SidecarRpcResponse = {
        id: request.id,
        ok: false,
        error: error instanceof Error ? error.message : String(error)
      }
      writeLine(response)
    }
  }

  function dispatchSend(
    request: SidecarRpcRequest,
    ipc: DispatchRegistry
  ): void {
    // Phase 67 D-09: one check before the listener loop; failure is logged and dropped.
    const verdict = validator.validateInbound(
      request.channel,
      'send',
      request.args
    )
    if (!verdict.ok) {
      validator.logRejection('send', verdict)
      return
    }
    const listeners = ipc.getListeners(request.channel)
    for (const listener of listeners) {
      try {
        listener(undefined, ...request.args)
      } catch (error) {
        // Fail-soft (T-27-04): one broken listener must not crash the sidecar.
        process.stderr.write(
          `[sidecarRpc] listener for '${request.channel}' threw: ${String(error)}\n`
        )
      }
    }
  }

  function handleFrame(line: string, ipc: DispatchRegistry): void {
    let value: unknown
    try {
      value = JSON.parse(line)
    } catch {
      process.stderr.write('[sidecarRpc] dropped malformed (non-JSON) frame\n')
      return
    }

    // Response-to-self disambiguation (Phase 28 D-05): a line with an own `ok` property and
    // NO `kind` property is a response to one of OUR OWN outstanding rustInvoke requests, not
    // an inbound request from the shell -- mirrors main.rs's own `value.get("ok").is_some()`
    // check, reversed. Must run before the inbound request shape check below, so a response to
    // our own outstanding request is never mistaken for (or rejected as) an inbound frame.
    if (
      value &&
      typeof value === 'object' &&
      Object.prototype.hasOwnProperty.call(value, 'ok') &&
      !Object.prototype.hasOwnProperty.call(value, 'kind')
    ) {
      const response = value as {
        id?: unknown
        ok: boolean
        result?: unknown
        error?: unknown
      }
      const id = typeof response.id === 'string' ? response.id : undefined
      const pending = id ? rustPending.get(id) : undefined
      if (!pending) {
        // Unknown id -- drop silently (T-28-05 stray-response tolerance), do not throw.
        return
      }
      rustPending.delete(id as string)
      if (pending.timer) clearTimeout(pending.timer)
      if (response.ok) {
        pending.resolve(response.result)
      } else {
        const errorMessage =
          typeof response.error === 'string' ? response.error : 'rust error'
        pending.reject(new Error(errorMessage))
      }
      return
    }

    if (!isValidRequest(value)) {
      process.stderr.write('[sidecarRpc] dropped malformed request frame\n')
      return
    }
    if (value.kind === 'invoke') {
      void dispatchInvoke(value, ipc)
    } else if (value.kind === 'send') {
      dispatchSend(value, ipc)
    } else {
      // Unrecognized inbound frame kind -- diagnostic only, never include args/result
      // (T-28-04, token material travels in those fields). 'openExternal' is only ever
      // emitted BY the sidecar (requestOpenExternal below) -- the shell never sends one
      // inbound, so it also lands here by design, not a regression.
      process.stderr.write(
        `[sidecar] unrecognized frame kind: ${String(value.kind)} (id: ${String(value.id)})\n`
      )
    }
  }

  /**
   * todo 2026-10-05 tauri-rpc-transport-minor-defects (defect 3): an oversized frame used to be
   * dropped with no response, so its invoke waited the shell's 60s timeout -- or forever on a
   * long-running channel. When the dropped frame is an `invoke` whose id is readable, answer it
   * `ok:false` so the caller fails now. A `send` has no caller waiting; nothing to answer.
   */
  function answerOversizedFrame(head: string): void {
    const match = OVERSIZED_INVOKE_HEAD.exec(head.slice(0, 256))
    const id = match?.[1]
    if (id === undefined) return
    const response: SidecarRpcResponse = {
      id,
      ok: false,
      error: `oversized frame dropped: over ${MAX_LINE_LENGTH} characters`
    }
    writeLine(response)
  }

  /**
   * Starts the stdio JSON-RPC loop against the given input/output streams and flushes the
   * frames buffered before it.
   */
  function start(
    input: Readable,
    output: Writable,
    ipc: DispatchRegistry
  ): void {
    attachOutput(output)
    let buffer = ''
    // True from an oversized frame's drop until its terminating newline: the rest of that
    // frame is not a frame and must not be parsed as one.
    let discardingOversized = false
    input.setEncoding('utf-8')
    input.on('data', (chunk: string | Buffer) => {
      buffer += chunk.toString()
      if (discardingOversized) {
        const end = buffer.indexOf('\n')
        if (end === -1) {
          buffer = ''
          return
        }
        buffer = buffer.slice(end + 1)
        discardingOversized = false
      }
      if (buffer.length > MAX_LINE_LENGTH && !buffer.includes('\n')) {
        process.stderr.write(
          '[sidecarRpc] dropped oversized unterminated frame\n'
        )
        answerOversizedFrame(buffer)
        buffer = ''
        discardingOversized = true
        return
      }
      let newlineIndex = buffer.indexOf('\n')
      while (newlineIndex !== -1) {
        const line = buffer.slice(0, newlineIndex)
        buffer = buffer.slice(newlineIndex + 1)
        if (line.trim().length > 0) {
          handleFrame(line, ipc)
        }
        newlineIndex = buffer.indexOf('\n')
      }
    })
  }

  /**
   * Backend->frontend push path. Wired onto platformApi's fake
   * `BrowserWindow.webContents.send` (via `createHostServices`) so the existing,
   * unmodified `backend/ipc.ts`'s `sendFrontendMessage` -> the (removed) main-window accessor
   * chain produces a well-formed `SidecarNotification` frame headlessly.
   */
  function pushFrontendMessage(channel: string, ...args: unknown[]): void {
    const notification: SidecarNotification = {
      kind: 'frontendMessage',
      channel,
      args
    }
    writeLine(notification)
  }

  /**
   * `shell.openExternal` parity path. Wired onto platformApi's `shell.openExternal`
   * (via `createHostServices`).
   */
  function requestOpenExternal(url: string): void {
    const request: SidecarRpcRequest = {
      id: randomUUID(),
      kind: 'openExternal',
      channel: OPEN_EXTERNAL,
      args: [url]
    }
    writeLine(request)
  }

  /**
   * Sidecar→Rust request/response leg (Phase 28 D-05). Emits a `rustInvoke` frame and returns
   * a Promise that resolves/rejects from the correlated `{id, ok, result|error}` response Rust
   * writes back (handled by `handleFrame()`'s response-to-self branch above).
   *
   * Refuses to emit a frame for any channel not in `RUST_INVOKE_CHANNELS` (T-28-03) -- rejects
   * immediately instead. Unanswered requests reject after `RUST_INVOKE_TIMEOUT_MS` (T-28-05). The
   * rejection message below already NAMES the timed-out channel (`` `...: ${channel}` ``), so a
   * `keyring_get` stall is distinguishable in a log line from a cookie/dialog arm's stall without
   * any additional formatting -- see `RUST_KEYRING_GET`'s doc comment (`sidecarTransport.ts`,
   * 34.4.1 gap cycle 2 plan 26) for why this generic message should almost never fire for
   * `keyring_get` specifically after that plan: the Rust side now bounds its own Keychain read and
   * rejects with a distinct, faster `keyring:timeout` first.
   */
  function requestRustInvoke<C extends RustInvokeChannel>(
    channel: C,
    args: RustInvokeArgsOf<C>
  ): Promise<unknown> {
    if (!(RUST_INVOKE_CHANNELS as readonly string[]).includes(channel)) {
      return Promise.reject(
        new Error(`rustInvoke: channel not allowed: ${String(channel)}`)
      )
    }
    return new Promise((resolve, reject) => {
      const id = randomUUID()
      // CR-04: human-in-the-loop channels get no bound at all — see UNBOUNDED_RUST_CHANNELS.
      let timer: NodeJS.Timeout | null = null
      if (!UNBOUNDED_RUST_CHANNELS.includes(channel)) {
        const timeoutMs = LONG_RUST_CHANNELS.includes(channel)
          ? RUST_LONG_INVOKE_TIMEOUT_MS
          : RUST_INVOKE_TIMEOUT_MS
        timer = setTimeout(() => {
          rustPending.delete(id)
          reject(
            new Error(`rustInvoke timed out after ${timeoutMs}ms: ${channel}`)
          )
        }, timeoutMs)
        // Don't let a pending rustInvoke keep the process alive on its own -- the sidecar's
        // stdin listener is what actually keeps the event loop running; this timer should
        // never be the reason the process can't exit (e.g. Jest teardown, graceful shutdown).
        timer.unref()
      }
      rustPending.set(id, {
        resolve: (value: unknown) => {
          if (timer) clearTimeout(timer)
          resolve(value)
        },
        reject: (error: Error) => {
          if (timer) clearTimeout(timer)
          reject(error)
        },
        timer
      })
      const request: SidecarRpcRequest = {
        id,
        kind: 'rustInvoke',
        channel,
        args
      }
      writeLine(request)
    })
  }

  return {
    start,
    pushFrontendMessage,
    requestOpenExternal,
    requestRustInvoke,
    logTransport,
    storeFrameSink
  }
}
