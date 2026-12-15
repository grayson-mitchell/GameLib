/**
 * Quick task 260902-8wc. Pins the three fixes that close the residue of the folded todo
 * `2026-08-24-opendialog-is-missing-from-long-running-channels-...`:
 *
 *  1. `main.rs`'s `dialog_open` arm honours the caller's `title` / `defaultPath` / `filters`
 *     rather than reading `properties` and discarding the rest.
 *  2. `sidecarRpc.ts`'s `UNBOUNDED_RUST_CHANNELS` covers all three human-gated dialog channels,
 *     not just `dialog_open`.
 *  3. No frontend file calls `window.api.openDialog` directly — every call site goes through
 *     the total `useOpenDialog` hook, so a rejected picker can never be an unhandled rejection.
 *
 * Item 1 of that todo (`openDialog` on `LONG_RUNNING_CHANNELS`) is NOT pinned here — it shipped
 * in Phase 35 plan 07 and is already covered by `longRunningChannels.test.ts`.
 *
 * Every source-shape assertion below carries a SELF-TEST that feeds the matcher the pre-fix text
 * and requires it to fail. A gate whose vocabulary was never measured against a known-bad input
 * is not evidence, and this repo has repeatedly shipped ones that convict correct code or
 * acquit broken code.
 */
import {
  readHandlerBody,
  readTauriShellProductionSource
} from 'backend/testUtils/tauriShellSource'
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { stripSourceComments } from '../testUtils/stripSourceComments'
import { defined } from './helpers/defined'

const REPO_ROOT = join(__dirname, '..', '..', '..')
const SIDECAR_RPC_PATH = join(
  REPO_ROOT,
  'src',
  'backend',
  'sidecar',
  'sidecarRpc.ts'
)
const FRONTEND_ROOT = join(REPO_ROOT, 'src', 'frontend')

/** Dispatcher variant -> `rpc_<wire>` handler for the three dialog channels (Phase 71 D-04). */
const DIALOG_VARIANT_TO_WIRE = {
  DialogOpen: 'dialog_open',
  DialogMessage: 'dialog_message',
  DialogSave: 'dialog_save'
} as const

/**
 * Returns the body of the `rpc_<channel>` handler the dispatcher arm delegates to. The arm itself
 * is a one-line call, so the router line must exist exactly once, and `readHandlerBody` throws on
 * a missing, duplicated or empty handler, so this cannot pass on an empty body.
 */
function extractMatchArm(source: string, channel: string): string {
  const entry = Object.entries(DIALOG_VARIANT_TO_WIRE).find(
    ([, wire]) => wire === channel
  )
  if (!entry) throw new Error(`no dialog variant maps to "${channel}"`)
  const router = source.match(
    new RegExp(
      `^ {8}RustInvokeChannel::${entry[0]} => rpc_${channel}\\(.*\\),$`,
      'gm'
    )
  )
  if (router?.length !== 1) {
    throw new Error(`router line for "${channel}" not found exactly once`)
  }
  return readHandlerBody(source, channel)
}

describe('main.rs dialog_open arm forwards the caller options (quick task 260902-8wc)', () => {
  const arm = extractMatchArm(
    stripSourceComments(readTauriShellProductionSource()),
    'dialog_open'
  )

  test('reads the `title` key and applies it via set_title', () => {
    expect(arm).toContain('options.title')
    expect(arm).toContain('set_title')
  })

  test('reads the `defaultPath` key and applies it via set_directory', () => {
    expect(arm).toContain('options.default_path')
    expect(arm).toContain('set_directory')
  })

  test('reads the `filters` key and applies them via add_filter', () => {
    expect(arm).toContain('options.filters')
    expect(arm).toContain('add_filter')
  })

  test('still honours `properties` — the pre-existing WR-01 behaviour is not regressed', () => {
    expect(arm).toContain('options')
    expect(arm).toContain('.properties')
    expect(arm).toContain('openDirectory')
    expect(arm).toContain('openFile')
  })

  // Phase 67 (D-13): the wire keys are read by the generated `DialogOpenArgs`, so the key names
  // live there (serde renames) and the arm must go through it.
  test('the arm reads its options through the generated DialogOpenArgs, whose wire keys are title/defaultPath/properties/filters', () => {
    expect(arm).toContain('DialogOpenArgs::from_args(args)')
    const contract = readFileSync(
      join(REPO_ROOT, 'src-tauri', 'src', 'ipc_contract.rs'),
      'utf-8'
    )
    const struct = contract.slice(
      contract.indexOf('pub(crate) struct DialogOpenArgs {'),
      contract.indexOf('impl DialogOpenArgs')
    )
    expect(struct).toContain('#[serde(rename = "defaultPath")]')
    for (const field of ['title', 'properties', 'filters']) {
      expect(struct).toContain(`pub(crate) ${field}:`)
    }
  })

  // The extractor must read the WHOLE arm. `defaultPath` handling sits inside a nested
  // `if let` + `if`/`else`, so a brace-naive extractor would stop short and these assertions
  // would fail for the wrong reason -- or, worse, a future regression inside a nested block
  // would go unseen.
  test('the extractor reads past nested blocks, not just to the first inner brace', () => {
    expect(arm).toContain('blocking_pick_folder')
    expect(arm).toContain('blocking_pick_file')
  })

  // SELF-TEST: the exact pre-fix arm body. Every assertion above must fail against it,
  // otherwise this gate would pass on the very code it exists to outlaw.
  const PRE_FIX_ARM = [
    '            let wants_file = args',
    '                .first()',
    '                .and_then(|v| v.get("properties"))',
    '                .and_then(|v| v.as_array())',
    '                .map(|props| {',
    '                    let has_dir = props.iter().any(|p| p.as_str() == Some("openDirectory"));',
    '                    let has_file = props.iter().any(|p| p.as_str() == Some("openFile"));',
    '                    has_file && !has_dir',
    '                })',
    '                .unwrap_or(false);',
    '            let picked = if wants_file {',
    '                app.dialog().file().blocking_pick_file()',
    '            } else {',
    '                app.dialog().file().blocking_pick_folder()',
    '            };',
    '            match picked {',
    '                Some(path) => Ok(Value::String(path.to_string())),',
    '                None => Ok(Value::Null),',
    '            }'
  ].join('\n')

  test('self-test: the pre-fix arm satisfies NONE of the three option assertions', () => {
    expect(PRE_FIX_ARM).not.toContain('options.title')
    expect(PRE_FIX_ARM).not.toContain('set_title')
    expect(PRE_FIX_ARM).not.toContain('options.default_path')
    expect(PRE_FIX_ARM).not.toContain('set_directory')
    expect(PRE_FIX_ARM).not.toContain('options.filters')
    expect(PRE_FIX_ARM).not.toContain('add_filter')
  })

  test('self-test: the pre-fix arm DOES satisfy the properties assertion, so the gate discriminates rather than rejecting everything', () => {
    expect(PRE_FIX_ARM).toContain('"properties"')
    expect(PRE_FIX_ARM).toContain('openDirectory')
  })

  // `buttonLabel` is deliberately NOT forwarded: tauri-plugin-dialog 2.7.2's FileDialogBuilder
  // has no confirm-button-label setter. Pinning its ABSENCE would be pinning a limitation of a
  // third-party crate, which is not this gate's business -- but the arm must keep SAYING why,
  // so the next reader does not re-derive it or "fix" it with a method that does not exist.
  test('the arm documents why buttonLabel is not forwarded', () => {
    const raw = readTauriShellProductionSource()
    expect(raw).toContain('buttonLabel')
    expect(raw).toMatch(/tauri-plugin-dialog 2\.7\.2/)
  })
})

describe('sidecarRpc UNBOUNDED_RUST_CHANNELS covers every human-gated dialog channel', () => {
  const code = stripSourceComments(readFileSync(SIDECAR_RPC_PATH, 'utf-8'))
  const match = code.match(
    /const UNBOUNDED_RUST_CHANNELS[^=]*=\s*\[([\s\S]*?)\]/
  )
  if (!match) {
    throw new Error('UNBOUNDED_RUST_CHANNELS array not found in sidecarRpc.ts')
  }
  const members = defined(match[1], 'array members')
    .split(',')
    .map((entry) => entry.trim())
    .filter(Boolean)

  const EXPECTED = [
    'RUST_DIALOG_OPEN',
    'RUST_DIALOG_MESSAGE',
    'RUST_DIALOG_SAVE',
    // Phase 73 plan 12 (D-06) and Phase 75 plan 19 (D-03) listed the depot job and finalize channels
    // here (RUST_DEPOT_JOB_RUN, RUST_DEPOT_FINALIZE). Phase 90.1 plan 27 (2026-12-04, SC2) retired both
    // channels: depot jobs run in process in gamelib-steaminstall, and the steaminstall entries below
    // are their successors.
    // Phase 79 plan 15: the Rust CM lease-bound reads bound themselves (COMMAND_DEADLINE 120 s); the
    // generic 60 s cap would cut a reconnect short. Not dialog channels either. (The session, sign-in and
    // wrap ops left the list in Phase 90, P-11: they are `steamsvc_*` or the shell's own.)
    'RUST_STEAMCM_PRODUCT_INFO',
    'RUST_STEAMCM_DEPOT_KEY',
    'RUST_STEAMCM_MANIFEST_REQUEST_CODE',
    'RUST_STEAMCM_CONTENT_SERVERS',
    'RUST_STEAMCM_ANON_PRODUCT_INFO',
    // Phase 82 WR-03: safety_remove_tree runs a guarded recursive delete whose duration scales
    // with the install tree, not a clock; a 60 s cut-off would report failed while Rust keeps
    // deleting (rustInvokeChannel.test.ts proves the channel is unbounded). The read-only
    // safety_check_removal stays bounded. Not a dialog channel either.
    'RUST_SAFETY_REMOVE_TREE',
    // Phase 87 plan 20: the refresh and the releases-info check walk up to seven feeds in turn. Not dialog
    // channels either. (The runtime download and the manager install lost their sidecar callers in 88.1-19.)
    'RUST_WINE_RELEASES_INFO_READY',
    // Phase 87 plan 24: wine_run_command runs a wine command with no time limit of its own (winetricks,
    // an installer), ended by its own exit, a cancel or the shutdown. The existence check wine_valid stays
    // bounded. Not a dialog channel either.
    'RUST_WINE_RUN_COMMAND',
    // Phase 87 plan 26: wine_discover_alternatives refreshes an empty wine release list first (up to seven feeds
    // in turn, like wine_manager_refresh) before it looks at the disk. wine_discover_crossover is one mdfind with
    // its own 10 s limit and stays bounded. Not a dialog channel either.
    'RUST_WINE_DISCOVER_ALTERNATIVES',
    // Phase 87 plan 34: wine_dxvk_install_remove downloads a DXVK-family release when it is not cached and
    // runs the prefix's registry commands, so it has no limit of its own beyond the shutdown. Not a dialog
    // channel either.
    'RUST_WINE_DXVK_INSTALL_REMOVE',
    // Phase 87 plan 42: engine_bottle_prepare may download DXVK, so it has no limit of its own beyond the shutdown.
    // Not a dialog channel either. (96.1-09: engine_bottle_create_fallback is no longer a TS-facing channel.)
    'RUST_ENGINE_BOTTLE_PREPARE',
    // Phase 87 plan 52: engine_launch_select is the whole launch-time engine step, which may download the 228 MB
    // pinned engine and run the bottle switch: no limit of its own beyond the shutdown. Not a dialog channel either.
    'RUST_ENGINE_LAUNCH_SELECT',
    // Phase 87 plan 54: engine_decide_launch and engine_preflight_crossover run the G29 pre-flight, up to two 15 s probes
    // each followed by a capped wineserver stop, which together can pass the sidecar's 60 s cap. Not dialog channels.
    'RUST_ENGINE_DECIDE_LAUNCH',
    'RUST_ENGINE_PREFLIGHT_CROSSOVER',
    // Phase 87 plan 55: engine_run_tool runs one allowlisted tool with the caller's own timeoutMs (a CrossOver runner clone is a
    // multi-minute cp -R), which can pass the sidecar's 60 s cap. Not a dialog channel.
    'RUST_ENGINE_RUN_TOOL',
    // Phase 87 plan 56a: engine_resolve_tool_settings with ensureBottle may create the game's bottle (wineboot and the pinned
    // engine download, which the TS had no cap on); ended by its creation timeout or the shutdown. Not a dialog channel.
    'RUST_ENGINE_RESOLVE_TOOL_SETTINGS',
    // Phase 87 plan 56a: engine_fallback_ensure is the first-need ~228 MB pinned-engine download, ended by its own result, the
    // caller's engine_cancel or the shutdown (D-17). Not a dialog channel.
    'RUST_ENGINE_FALLBACK_ENSURE',
    // Phase 87 plan 35: wine_winetricks_apply and wine_winetricks_available read the catalog, whose first read
    // downloads the winetricks script and lists it; wine_winetricks_install runs one winetricks per verb. None
    // has a limit of its own beyond the shutdown. Not a dialog channel either.
    'RUST_WINE_WINETRICKS_APPLY',
    'RUST_WINE_WINETRICKS_AVAILABLE',
    'RUST_WINE_WINETRICKS_INSTALL',
    // Phase 87 plan 36: wine_run_command_for_game runs one wine command on a game (an installer, a known-fix
    // program with wait true), ended by the program or the shutdown. Not a dialog channel either.
    'RUST_WINE_RUN_COMMAND_FOR_GAME',
    // Phase 87 plan 36: wine_tool_call is the same for the Wine tool buttons (winecfg, Run EXE in prefix).
    'RUST_WINE_TOOL_CALL',
    // Phase 88.1 plan 08: launch_verify_wine_prefix may wait on a wineboot for a cold prefix (haveToWait), past the generic
    // 60 s cap; the wine command core bounds and reaps it and the shutdown cancels it. Not a dialog channel either.
    'RUST_LAUNCH_VERIFY_WINE_PREFIX',
    // Phase 88.1 plan 15: launch_prepare may download the umu runtime and probe Gamescope; launch_prepare_wine_begin may create a
    // prefix with a wineboot; launch_prepare_wine_finish may install a verb, a DXVK tool, a runtime or a known-fix overlay. Rust
    // bounds each step and the shutdown ends them. Not dialog channels either.
    'RUST_LAUNCH_PREPARE',
    'RUST_LAUNCH_PREPARE_WINE_BEGIN',
    'RUST_LAUNCH_PREPARE_WINE_FINISH',
    // Phase 88.1 plan 16: launch_check_wine_before_launch asks the user a question through a native dialog (a human answers,
    // no limit) and may download a default wine; the shutdown ends both. Not a dialog-open channel of its own.
    'RUST_LAUNCH_CHECK_WINE_BEFORE_LAUNCH',
    // Phase 88.2 plan 15: launch_runner_call runs one store CLI command to its end, as long as the install or game it hosts takes
    // (the TS callRunner it replaces had no timeout); ended by its abort id, launch_runner_kill or the shutdown. Not a dialog channel.
    'RUST_LAUNCH_RUNNER_CALL',
    // Phase 88.2 plan 17: launch_wine_command runs one wine command for as long as the game or installer it hosts takes, launch_wine_path
    // runs winepath through the same core (the TS each replaces had no timeout); ended by the tracked kill or the shutdown. Not dialog
    // channels. (launch_script_run, a game's launch script, was retired in 88.3-19: the Rust funnel runs the scripts in process.)
    'RUST_LAUNCH_WINE_COMMAND',
    'RUST_LAUNCH_WINE_PATH',
    // Phase 88.2 plan 17: launch_spawn_async runs one program (an installer, an archive move) to its end, as long as it takes (the TS
    // spawnAsync it replaces had no timeout unless the caller passed one); ended by the stream-id kill or the shutdown. The four registry
    // channels (launch_tracked_kill, launch_tracked_kill_all, launch_games_running, and launch_games_list from quick
    // 261204-l6w) are bounded and are not listed.
    'RUST_LAUNCH_SPAWN_ASYNC',
    // Phase 88.2 plan 20: launch_ask_force_uninstall asks the user through a native dialog (a human answers, no limit) whether to
    // remove a game whose folder is gone, and on Yes waits on the manager hooks; the shutdown ends it. Not a dialog-open channel of
    // its own.
    'RUST_LAUNCH_ASK_FORCE_UNINSTALL',
    // Phase 88.3 plan 06: launch_run is one whole Play through the Rust launch funnel; it answers when the game's process is over, which
    // can be hours (the TS launch it replaces had no timeout). The funnel's registrant and the shutdown end it. Not a dialog channel.
    'RUST_LAUNCH_RUN',
    // Phase 88.3 plan 11: launch_flight_end is a lookup under one lock and stays bounded. (96.4-06: launch_flight_begin and
    // launch_flight_wait, the joiner half, retired with no TS sender; the funnel runs them in process.) Not dialog channels.
    // Phase 88.3 plan 13 (WR-08): launch_window_raise runs osascript with no time limit of its own, because a first run waits on the
    // Automation consent prompt for as long as the person takes; the shutdown token ends it. Not a dialog channel.
    'RUST_LAUNCH_WINDOW_RAISE',
    // Phase 90.1 plan 19 (2026-12-04, Headline 11): the long Steam install ops run a whole download, a depot verify, a Steam-side
    // uninstall or verify, a MoveApp or a redist download, as depot_job_run did. Each holds a registrant and a shutdown watch,
    // steaminstall_cancel ends it and sidecar EOF cancels every one. Not dialog channels. (96.4-06: steaminstall_install itself
    // retired as a channel; its op runs in process under the steamlaunch and steambridge channels below.)
    'RUST_STEAMINSTALL_RESUME',
    'RUST_STEAMINSTALL_UPDATE_NATIVE',
    'RUST_STEAMINSTALL_UNINSTALL_NATIVE',
    'RUST_STEAMINSTALL_VALIDATE',
    'RUST_STEAMINSTALL_HELPER_REQUEST',
    'RUST_STEAMINSTALL_SELECT_FILES',
    // 95.3-20: RUST_STEAMINSTALL_DOWNLOAD_DEPOTS and RUST_STEAMINSTALL_VERIFY are retired; steambridge_update and steambridge_verify run
    // the depot jobs in process and carry the unbounded ceiling below.
    // 95.1-20: RUST_STEAMINSTALL_SHARED_REDIST is retired; the bridge runner downloads in process.
    // 96.4-06: steambridge_redist_install is retired (the bridge install and launch run the pass in process).
    // 95.2-06: steambridge_install runs the whole bridge install (the in-process depot download, and from 95.2-07 the shim
    // placement and the redist pass with its 300 s installers), so it outlasts the 10-minute long ceiling. It registers with the
    // cancel table, holds a shutdown registrant and runs one install per app id. Not a dialog channel.
    // steambridge_install_finish is not here and not long: a marker write, one frame and one toast hand-off.
    'RUST_STEAMBRIDGE_INSTALL',
    // 97.1-11 (listed by 97.2-10): steambridge_drm_prefetch downloads and verifies the Valve components and builds the DRM
    // clone ahead of the first Play, so it outlasts the 10-minute long ceiling. It holds a shutdown registrant. Not a dialog
    // channel.
    'RUST_STEAMBRIDGE_DRM_PREFETCH',
    // 96.2-11: steambridge_launch runs a bridged Play: the helper's Steam wait (up to 60 s) and READY wait (20 s), then the shared
    // redist pass with its 300 s installers, before the wine child is spawned and the op answers, so it outlasts the 10-minute long
    // ceiling. Each wait is bounded in Rust, ends on shutdown, and the op holds a shutdown registrant. Not a dialog channel.
    // steambridge_session_stop and steambridge_session_phase are not here and not long: a capped bottle stop and a registry read.
    'RUST_STEAMBRIDGE_LAUNCH',
    // 95.3-10: steambridge_update and steambridge_verify run the unbounded depot jobs in process (a delta download, a verify that
    // re-reads and repairs the install), then the shim placement and the redist pass, so both outlast the 10-minute long ceiling. Each
    // registers with the cancel table, holds a shutdown registrant and runs one op per app id. Not dialog channels.
    'RUST_STEAMBRIDGE_UPDATE',
    'RUST_STEAMBRIDGE_VERIFY',
    // 96.3-12: steambridge_remove_all_copies sweeps every install copy of a title in turn (a guarded recursive delete each, then
    // the per-game bottle), so the sweep outlasts the 10-minute long ceiling like the uninstalls it joins; a finite one would
    // answer 'sweep failed' while Rust carried on. It holds a shutdown registrant and the app's uninstall flight. Not a dialog channel.
    'RUST_STEAMBRIDGE_REMOVE_ALL_COPIES',
    // Phase 90.2 plan 20 (2026-12-05): steamlaunch_play and steamlaunch_launch_without_steam_once lead or join the one Steam
    // flight; a joiner waits the leader's whole dispatch, as launch_flight_wait does. Each holds a registrant on a sidecar
    // session that EOF cancels. Not dialog channels.
    'RUST_STEAMLAUNCH_PLAY',
    'RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE',
    // Phase 90.2 code review CR-01: steamlaunch_install, steamlaunch_update and steamlaunch_uninstall run steaminstall_install,
    // steaminstall_update_native and steaminstall_uninstall_native in process (a whole download, a native update, a Steam-side
    // uninstall wait), so each is unbounded like the op it wraps. Under the 10-minute long ceiling a big download rejected on
    // the TS side while Rust carried on. Not dialog channels.
    'RUST_STEAMLAUNCH_INSTALL',
    'RUST_STEAMLAUNCH_UNINSTALL',
    'RUST_STEAMLAUNCH_UPDATE',
    // Phase 91 plan 19: legendary_install and legendary_update run one legendary install or update to its end, as long as the download
    // takes (the TS install and update they replace had no timeout); ended by the app name's abort id or the shutdown. Not dialog channels.
    'RUST_LEGENDARY_INSTALL',
    'RUST_LEGENDARY_UPDATE',
    // Phase 91.1 plan 12: legendary_logout runs `auth --delete`, the login-window wipe and the credential cleanup to their end (the TS
    // sign-out it replaces had no timeout); ended by the app shutdown. Not a dialog channel.
    'RUST_LEGENDARY_LOGOUT',
    // Phase 91.1 plan 12: legendary_login runs `legendary auth --code` and the account read to their end (the TS sign-in it replaces had no
    // timeout); ended by the abort id `legendary-login` or the app shutdown. Not a dialog channel. `legendary_probe` and `legendary_is_logged_in`
    // stay bounded.
    'RUST_LEGENDARY_LOGIN',
    // Phase 91.1 plan 23: the six long generic legendary ops (repair, uninstall, move_install, import, sync_saves, change_install_path) each
    // run a legendary command or a file copy to its end (the TS they replace had no timeout); ended by the app shutdown. Not dialog channels.
    'RUST_LEGENDARY_REPAIR',
    'RUST_LEGENDARY_UNINSTALL',
    'RUST_LEGENDARY_MOVE_INSTALL',
    'RUST_LEGENDARY_IMPORT',
    'RUST_LEGENDARY_SYNC_SAVES',
    'RUST_LEGENDARY_CHANGE_INSTALL_PATH',
    // Phase 91.1 plan 26 (G-91.1-4, WR-04 of the 91.1 review): the five long read-style legendary ops run `legendary info` up to
    // four times, the whole account's metadata load, a network update check or up to three sequential fetches, with no timeout in
    // the TS they replace; the app shutdown ends them. Not dialog channels.
    'RUST_LEGENDARY_GET_INSTALL_INFO',
    'RUST_LEGENDARY_LAUNCH_OPTIONS',
    'RUST_LEGENDARY_REFRESH',
    'RUST_LEGENDARY_LIST_UPDATEABLE',
    'RUST_LEGENDARY_EXTRA_INFO',
    // Phase 91.2 plan 09 (research gap 1): legendary_default_save_path runs `legendary sync-saves --accept-path`, a network call the TS
    // ran without a timeout; Rust bounds its silence (D-51's idle bound) and the app shutdown ends it. Not a dialog channel.
    'RUST_LEGENDARY_DEFAULT_SAVE_PATH',
    // Phase 91.2 plan 10 (research gap 2): legendary_cleanup runs `legendary cleanup`, a runner call the TS ran fire-and-forget with no
    // timeout; Rust bounds its silence (D-51's idle bound) and the app shutdown ends it. Not a dialog channel. legendary_clear_cache
    // stays on the generic bound (three store clears).
    'RUST_LEGENDARY_CLEANUP',
    // Phase 92.1 plan 01: four long GOG library ops. gog_refresh lists the whole account and loads every game's metadata, gog_install_info
    // runs `gogdl info` and the GOG network, gog_list_updateable asks GOG for the builds of every installed game, and
    // gog_check_offline_installer runs gogdl and the network, with no timeout in the TS they replace; the app shutdown ends them. Not
    // dialog channels. The other eight GOG library channels stay on the generic bound.
    'RUST_GOG_REFRESH',
    'RUST_GOG_INSTALL_INFO',
    'RUST_GOG_LIST_UPDATEABLE',
    'RUST_GOG_CHECK_OFFLINE_INSTALLER',
    // Phase 92.1 plan 02 (2026-12-13): gog_uninstall, the first GOG write channel. PROVEN: gog_dispatch::tests drives the host append, the strict census and the reply after the installed-list frame.
    'RUST_GOG_UNINSTALL',
    // Phase 92.1 plan 02 (2026-12-13): ten more GOG channels (install, update, move_install, repair, import, force_uninstall, default_save_paths, sync_saves, redist_queue_element, probe_session). PROVEN: gog_dispatch::tests drives the strict install and update objects, the save shapes, the host append and the fixed bad-args of each; the six long ones are unbounded (a download, a copy, a verify, a gogdl cloud run).
    'RUST_GOG_INSTALL',
    'RUST_GOG_UPDATE',
    'RUST_GOG_MOVE_INSTALL',
    'RUST_GOG_REPAIR',
    'RUST_GOG_IMPORT',
    'RUST_GOG_SYNC_SAVES'
  ]

  test('contains exactly the dialog, depot, Rust CM, safety remove, wine runtime download and wine manager channels', () => {
    // Set equality AND length, not `toContain`: `toContain` catches deletion but is blind to
    // EXTENSION, and an unrelated channel silently acquiring an unbounded timeout is exactly
    // as much of a defect as a dialog channel losing one.
    expect(new Set(members)).toEqual(new Set(EXPECTED))
    expect(members).toHaveLength(EXPECTED.length)
  })

  test('each expected member is imported, so the array cannot reference an undefined binding', () => {
    for (const member of EXPECTED) {
      expect(code).toMatch(
        new RegExp(
          `import[\\s\\S]*?${member}[\\s\\S]*?from 'common/types/sidecarTransport'`
        )
      )
    }
  })

  // WR-07: the two known-fix channels outlast the generic 60 s cap but are not unbounded; they carry a finite
  // ceiling so a lost reply cannot hang a launch.
  test('the two known-fix channels are out of the unbounded list and carry a finite long ceiling', () => {
    const KNOWNFIX = [
      'RUST_KNOWNFIX_APPLY_REGISTRY',
      'RUST_KNOWNFIX_RESOLVE_OVERLAY_ENV'
    ]
    // Phase 90 (P-08): the Steam services' acquire and Refresh share the same finite ceiling.
    const STEAMSVC = ['RUST_STEAMSVC_SESSION_ACQUIRE', 'RUST_STEAMSVC_REFRESH']
    // Phase 90.1 plan 19 (2026-12-04, Headline 11): the bounded Steam install ops that still outlast the generic 60 s cap.
    // 95.3-20: the update estimate and the bridge update context are retired; the bridge update asks for them in process.
    const STEAMINSTALL = [
      'RUST_STEAMINSTALL_HANDOFF',
      'RUST_STEAMINSTALL_DETECT_UPDATES',
      'RUST_STEAMINSTALL_PRESCREEN'
    ]
    // Phase 90.2 plan 20 (2026-12-05): the route reads and the direct-launch verdict, each bounded in Rust and outlasting the
    // generic 60 s cap. (The install, uninstall and update routes are unbounded since the code review's CR-01.)
    // Phase 90.2 code review (WR-02): steamlaunch_enrich queues for one of five fetch slots, so a render of many un-enriched
    // games passes the generic 60 s cap.
    const STEAMLAUNCH = [
      'RUST_STEAMLAUNCH_ROUTE',
      'RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT',
      'RUST_STEAMLAUNCH_ENRICH'
    ]
    // Phase 95 gap closure (G-95-2, WR-03): resolve_launch_exe can make two 25 s PICS reads plus connect and acquire,
    // and place_shim walks up to 512 PEs and writes, so both outlast the generic 60 s cap.
    // 95.3-07: steambridge_uninstall runs the per-game removal (stops the wineserver, the capped cxbottle, deletes the tree, which
    // can be gigabytes), so it outlasts the generic 60 s cap too. Rust bounds each step; the ceiling only ends a lost reply.
    // 96.4-06: steambridge_helper_ensure is retired (the launch op ensures the helper in process).
    // 96.1-07: steambridge_bottle_provision runs a bottle create (the engine's 120 s cap, the built-in engine's wineboot longer);
    // Rust bounds it and ends it on a cancel or the shutdown token, so it is long and not unbounded.
    const STEAMBRIDGE = [
      'RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE',
      'RUST_STEAMBRIDGE_PLACE_SHIM',
      'RUST_STEAMBRIDGE_UNINSTALL',
      'RUST_STEAMBRIDGE_BOTTLE_PROVISION'
    ]
    // 95.1-14: a Steam game's per-game bridge bottle removal stops the wineserver, runs the capped cxbottle and deletes
    // the bottle tree, so it outlasts the generic 60 s cap too.
    const ENGINE = ['RUST_ENGINE_BOTTLE_REMOVE_BRIDGE']
    for (const channel of [
      ...KNOWNFIX,
      ...STEAMSVC,
      ...STEAMINSTALL,
      ...STEAMLAUNCH,
      ...STEAMBRIDGE,
      ...ENGINE
    ]) {
      expect(members).not.toContain(channel)
    }
    const long = code.match(/const LONG_RUST_CHANNELS[^=]*=\s*\[([\s\S]*?)\]/)
    if (!long) throw new Error('LONG_RUST_CHANNELS array not found')
    const longMembers = defined(long[1], 'long members')
      .split(',')
      .map((entry) => entry.trim())
      .filter(Boolean)
    expect(new Set(longMembers)).toEqual(
      new Set([
        ...KNOWNFIX,
        ...STEAMSVC,
        ...STEAMINSTALL,
        ...STEAMLAUNCH,
        ...STEAMBRIDGE,
        ...ENGINE
      ])
    )
    expect(code).toMatch(/RUST_LONG_INVOKE_TIMEOUT_MS = 10 \* 60_000/)
  })

  // CR-01 (Phase 90.2 code review): a steamlaunch_* channel that runs an unbounded steaminstall_* op in process must itself be
  // unbounded. The wrapped op is named from the Rust source, so a wrapper that stops wrapping (or starts) fails here and the
  // channel's class is re-decided on purpose instead of drifting.
  test('every steamlaunch_* channel wrapping an unbounded steaminstall_* op is unbounded and not long', () => {
    const WRAPS: ReadonlyArray<{
      channel: string
      /** The wrapped op's channel constant, or `null` once that channel retired (the op still runs in process). */
      op: string | null
      rustFile: string
      call: RegExp
    }> = [
      {
        channel: 'RUST_STEAMLAUNCH_INSTALL',
        // 96.4-06: steaminstall_install is no channel any more; the route still runs its op in process (checked below).
        op: null,
        rustFile: 'install_route.rs',
        call: /ctx\s*\.install\s*\.install\(/
      },
      {
        channel: 'RUST_STEAMLAUNCH_UPDATE',
        op: 'RUST_STEAMINSTALL_UPDATE_NATIVE',
        rustFile: 'update_route.rs',
        call: /\.update_native\(/
      },
      {
        channel: 'RUST_STEAMLAUNCH_UNINSTALL',
        op: 'RUST_STEAMINSTALL_UNINSTALL_NATIVE',
        rustFile: 'adoption.rs',
        call: /\.uninstall_native\(/
      }
    ]
    const longMatch = code.match(
      /const LONG_RUST_CHANNELS[^=]*=\s*\[([\s\S]*?)\]/
    )
    if (!longMatch) throw new Error('LONG_RUST_CHANNELS array not found')
    const longMembers = defined(longMatch[1], 'long members')
      .split(',')
      .map((entry) => entry.trim())
      .filter(Boolean)
    for (const { channel, op, rustFile, call } of WRAPS) {
      const rust = readFileSync(
        join(
          REPO_ROOT,
          'src-tauri',
          'crates',
          'gamelib-steamlaunch',
          'src',
          rustFile
        ),
        'utf-8'
      )
      expect({ rustFile, wraps: call.test(rust) }).toEqual({
        rustFile,
        wraps: true
      })
      if (op !== null) expect(members).toContain(op)
      expect(members).toContain(channel)
      expect(longMembers).not.toContain(channel)
    }
  })

  // 95.2-06: steambridge_install runs steaminstall_install in process (the depot leg), so it is unbounded like the op it wraps and
  // not long; steambridge_install_finish is a marker write, one frame and one toast, so it is on the default ceiling (in neither
  // list). The wrapped op is named from the Rust source, so a wrapper that stops wrapping fails here and the class is re-decided.
  test('steambridge_install wraps the unbounded steaminstall_install and is unbounded and not long; steambridge_install_finish is in neither list', () => {
    const rust = readFileSync(
      join(
        REPO_ROOT,
        'src-tauri',
        'crates',
        'gamelib-steambridge',
        'src',
        'prod.rs'
      ),
      'utf-8'
    )
    const wrapped = /ops::dispatch\(\s*"steaminstall_install"/.test(rust)
    expect({ file: 'prod.rs (SteaminstallDepot)', wrapped }).toEqual({
      file: 'prod.rs (SteaminstallDepot)',
      wrapped: true
    })
    expect(members).toContain('RUST_STEAMBRIDGE_INSTALL')
    const longMatch = code.match(
      /const LONG_RUST_CHANNELS[^=]*=\s*\[([\s\S]*?)\]/
    )
    if (!longMatch) throw new Error('LONG_RUST_CHANNELS array not found')
    const longMembers = defined(longMatch[1], 'long members')
      .split(',')
      .map((entry) => entry.trim())
      .filter(Boolean)
    expect(longMembers).not.toContain('RUST_STEAMBRIDGE_INSTALL')
    expect(members).not.toContain('RUST_STEAMBRIDGE_INSTALL_FINISH')
    expect(longMembers).not.toContain('RUST_STEAMBRIDGE_INSTALL_FINISH')
    // 95.3-07: the uninstall is long (the removal can delete gigabytes) and not unbounded (Rust bounds each step).
    expect(longMembers).toContain('RUST_STEAMBRIDGE_UNINSTALL')
    expect(members).not.toContain('RUST_STEAMBRIDGE_UNINSTALL')
    // 95.3-10: the update and verify wrap the unbounded depot jobs, so both are unbounded members and neither is long.
    expect(members).toContain('RUST_STEAMBRIDGE_UPDATE')
    expect(members).toContain('RUST_STEAMBRIDGE_VERIFY')
    expect(longMembers).not.toContain('RUST_STEAMBRIDGE_UPDATE')
    expect(longMembers).not.toContain('RUST_STEAMBRIDGE_VERIFY')
    // 96.3-12: the sweep deletes every install copy of a title in turn, so it is an unbounded member and not long.
    expect(members).toContain('RUST_STEAMBRIDGE_REMOVE_ALL_COPIES')
    expect(longMembers).not.toContain('RUST_STEAMBRIDGE_REMOVE_ALL_COPIES')
    // 96.2-11: the launch runs the helper's Steam wait and the redist installers, so it is an unbounded member and not long.
    expect(members).toContain('RUST_STEAMBRIDGE_LAUNCH')
    expect(longMembers).not.toContain('RUST_STEAMBRIDGE_LAUNCH')
    // 96.1-07: the provision is long and not unbounded; its cancel marks a flag and asks the engine to end its create, and the
    // discard runs one capped removal, so both stay on the default ceiling.
    expect(longMembers).toContain('RUST_STEAMBRIDGE_BOTTLE_PROVISION')
    expect(members).not.toContain('RUST_STEAMBRIDGE_BOTTLE_PROVISION')
    // 96.1-06: a bottle stop's kill is capped at 15 s plus a 2 s reap grace and a settle cancel waits at most 10 s, so
    // both bottle channels stay on the default 60 s ceiling: neither unbounded nor long.
    for (const channel of [
      'RUST_STEAMBRIDGE_OTHER_SESSION',
      'RUST_STEAMBRIDGE_PLAY_HERE',
      'RUST_STEAMBRIDGE_BOTTLE_STOP',
      'RUST_STEAMBRIDGE_BOTTLE_SETTLE',
      'RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL',
      'RUST_STEAMBRIDGE_BOTTLE_DISCARD',
      // 96.2-11: a session Stop is a capped bottle stop and a helper stop, the phase a registry read.
      'RUST_STEAMBRIDGE_SESSION_STOP',
      'RUST_STEAMBRIDGE_SESSION_PHASE'
    ]) {
      expect(members).not.toContain(channel)
      expect(longMembers).not.toContain(channel)
    }
  })

  // SELF-TEST: the pre-fix single-member list must fail the equality assertion.
  test('self-test: the pre-fix one-member list does NOT satisfy the membership assertion', () => {
    const preFix = ['RUST_DIALOG_OPEN']
    expect(new Set(preFix)).not.toEqual(new Set(EXPECTED))
  })

  // SELF-TEST: a FOURTH, unrelated member must also fail -- proving the gate is bidirectional.
  test('self-test: an extra unrelated member also fails, so the gate is not one-directional', () => {
    const overreach = [...EXPECTED, 'RUST_KEYRING_GET']
    expect(new Set(overreach)).not.toEqual(new Set(EXPECTED))
    expect(overreach).not.toHaveLength(EXPECTED.length)
  })
})

describe('every frontend openDialog call site goes through the total useOpenDialog hook', () => {
  const HOOK_RELATIVE = join('hooks', 'useOpenDialog.ts')

  function collectSourceFiles(dir: string, acc: string[] = []): string[] {
    for (const entry of readdirSync(dir)) {
      const full = join(dir, entry)
      if (statSync(full).isDirectory()) {
        if (entry === '__tests__' || entry === 'node_modules') continue
        collectSourceFiles(full, acc)
      } else if (/\.tsx?$/.test(entry) && !/\.test\.tsx?$/.test(entry)) {
        acc.push(full)
      }
    }
    return acc
  }

  // Enumerated by scanning the tree, never from a hardcoded list: a NEW unguarded call site is
  // precisely the regression this gate exists to catch, and a fixed list would be blind to it.
  const files = collectSourceFiles(FRONTEND_ROOT)

  test('the scan actually found the frontend tree (guards against a silently empty census)', () => {
    expect(files.length).toBeGreaterThan(100)
    expect(files.some((f) => f.endsWith(HOOK_RELATIVE))).toBe(true)
  })

  test('no frontend file outside the hook calls window.api.openDialog directly', () => {
    const offenders = files
      .filter((file) => !file.endsWith(HOOK_RELATIVE))
      .filter((file) =>
        stripSourceComments(readFileSync(file, 'utf-8')).includes(
          'window.api.openDialog'
        )
      )
      .map((file) => file.slice(REPO_ROOT.length + 1))

    expect(offenders).toEqual([])
  })

  test('every file that calls openDialog(...) imports the hook', () => {
    const unguarded = files
      .filter((file) => !file.endsWith(HOOK_RELATIVE))
      .filter((file) => {
        const code = stripSourceComments(readFileSync(file, 'utf-8'))
        return /\bopenDialog\(/.test(code) && !code.includes('useOpenDialog')
      })
      .map((file) => file.slice(REPO_ROOT.length + 1))

    expect(unguarded).toEqual([])
  })

  test('the census is non-vacuous: the known call sites are actually seen', () => {
    const callers = files
      .filter((file) => !file.endsWith(HOOK_RELATIVE))
      .filter((file) =>
        /\bopenDialog\(/.test(stripSourceComments(readFileSync(file, 'utf-8')))
      )
      .map((file) => file.slice(REPO_ROOT.length + 1))

    // Five files, seven calls: useInstallLocationActions (moveInstall +
    // changeInstallPath) and SideloadDialog (local image + run-exe) carry two
    // each, the other three one apiece.
    expect(callers).toHaveLength(5)
    expect(callers).toEqual(
      expect.arrayContaining([
        join(
          'src',
          'frontend',
          'components',
          'UI',
          'PathSelectionBox',
          'index.tsx'
        ),
        join(
          'src',
          'frontend',
          'screens',
          'Game',
          'GamePage',
          'actions',
          'useInstallLocationActions.ts'
        ),
        join(
          'src',
          'frontend',
          'screens',
          'Settings',
          'components',
          'CustomWineProton.tsx'
        ),
        join(
          'src',
          'frontend',
          'screens',
          'Settings',
          'components',
          'Tools',
          'index.tsx'
        ),
        join(
          'src',
          'frontend',
          'screens',
          'Library',
          'components',
          'InstallModal',
          'SideloadDialog',
          'index.tsx'
        )
      ])
    )
  })

  test('the hook is total: it catches, logs, surfaces a dialog, and resolves false', () => {
    const hook = readFileSync(join(FRONTEND_ROOT, HOOK_RELATIVE), 'utf-8')
    const code = stripSourceComments(hook)
    expect(code).toContain('catch')
    expect(code).toContain('window.api.logError')
    expect(code).toContain('showDialogModal')
    expect(code).toContain('return false')
    // It must not re-throw: a rethrow would reinstate the unhandled rejection this whole
    // change exists to remove, while leaving every assertion above green.
    expect(code).not.toMatch(/\bthrow\b/)
  })
})
