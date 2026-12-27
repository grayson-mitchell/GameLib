//! The bridge verify op (95.3-09, STM-03): the Rust twin of `verifyBridgeGame` (`verifyBridge.ts`), the chunk-level
//! verify of a bridge-installed game. Mac Steam never sees a bridge bottle's `steamapps`, so GameLib is the only
//! verifier.
//!
//! The flow, in the TypeScript order ([`verify_op_with`]):
//!
//! 1. the per-game rule (the bottle is the one `bridge_bottle_name_for(appId)` names and is never an argument,
//!    T-95.2-10), shutdown and the platform gate (off macOS the op answers [`NOT_MACOS`] and touches nothing);
//! 2. the running refusal, then the in-flight refusal (the TS driver sends `busy` when an install or update of the
//!    app is in flight there; a Rust flight for the app answers the same copy through the flight table's
//!    `steambridge_verify:busy`): an error answer with no call;
//! 3. `track_op` for the whole op (a cancel by app id and a quit reach it) and one flight per app;
//! 4. the context (a context the op cannot read answers its error), the installed depots (none answers
//!    `manifestUnreadable`);
//! 5. the parked originals (95.3-22): the in-place `steam_api(64).dll` of a bridge game is GameLib's shim, which the
//!    depot job would fail against the manifest on every run, so the op first puts each parked genuine DLL
//!    (`<dll>.gamelib-orig`) back over its shim (`restore_parked_originals`), then runs the verify job;
//! 6. the shared follow-ups ALWAYS, with a full reconcile (Pitfall 5): the op itself put the genuine `steam_api` DLL
//!    back before the job, so the shim is re-placed after every job whatever its outcome (clean, repaired, failed or
//!    cancelled), and the game launches through the shim;
//! 7. the mapping: cancelled, error, follow-up errors, verified.
//!
//! The op answers one of three shapes, all carrying the follow-ups' `drmPrefetch` for the TS driver's tail (95.3-14):
//! `{ outcome: "verified", repaired, report, drmPrefetch }`, `{ outcome: "cancelled", drmPrefetch }` and
//! `{ outcome: "error", error, drmPrefetch }`. `repaired` is `null` when the job skipped a depot and repaired
//! nothing: it cannot say the tree is clean (95.3 WR-03). A verified answer of a job that skipped a depot also
//! carries `partial: true`, whatever it repaired, and no `partial` key otherwise. A verify owes no finish (OD-C): `dispatch.repair` sends `repairing`
//! before and `done` after, so the op sends no frame.
//!
//! Three differences from the TypeScript, the first two documented in `verify_flow/deltas.json`: a verify the user
//! stopped answers `cancelled` (the TypeScript threw, so the dispatcher toasted `Error Repairing` for a stop), and a
//! verified answer says whether anything was repaired (`repaired`, from the job's answer), which the report text
//! cannot (owner decision 2: the dispatcher shows "All files verified" or "Repaired damaged files", no count). The
//! third: the TypeScript verify re-fetched the genuine DLL over the shim on every run and could not tell real damage
//! from the shim, so the Rust restores the parked original first, and `repaired` means real damage (a missing,
//! refused or damaged parked original included, all of which the job re-fetches).
//!
//! The restore reaches the placement's own walk roots: the install root to `RUNTIME_WALK_MAX_DEPTH`, plus the
//! Unreal Steamworks folder. A shim deeper than that outside the Unreal layout is not restored: that title's verify
//! keeps re-fetching its genuine DLL and reading repaired, which loses no data. Every write goes through
//! `restore_original_if_backed_up` (containment in the per-game bottle, link-leaf refusal, atomic write, the parked
//! original kept and never restored when it carries shim bytes).
//!
//! Every refusal and failure is a localised catalogue copy, rendered with the title unescaped (it is value text a
//! log line and the thrown error read, owner decision 3b).
//!
//! Secret hygiene (T-28-04, T-95.3-16): the log lines name the app id (digits only, the per-game rule), a branch
//! word, counts and fixed words (the restore's line is an app id and a count). Nothing here logs an argument, a
//! path, a copy or an error text.

use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use gamelib_steaminstall::bridge_facts::{
    bottle_dir, bottle_steamapps_dir, bridge_bottle_name_for,
};
use gamelib_steaminstall::location::sanitize_installdir;
use gamelib_steaminstall::ops::track_op;
use gamelib_steaminstall::plan::CancelToken;
use serde::Deserialize;
use serde_json::{json, Value};

use super::followups::{run_followups, RedistInput};
use super::update::{
    params, parse_context, parse_outcome, safe_word, title_of, JobStatus, UpdateContext,
};
use super::MaintenanceCtx;
use crate::flight::{single_flight, FlightKind};
use crate::install::flow::generic_install_error;
use crate::install::{self, InstallCtx, REDIST_SKIPPED_MAX};
use crate::ops::{ID_MAX, NOT_READY, SHUTTING_DOWN};
use crate::originals::{restore_original_if_backed_up, RestoreOutcome};
use crate::ports::BridgeCtx;
use crate::walk::{find_runtime_loaded_steam_api_dlls, find_unreal_layout, lexical_resolve};

/// `steambridge_verify`'s channel name.
pub const VERIFY_OP: &str = "steambridge_verify";

/// What the op answers off macOS: it touched nothing.
pub const NOT_MACOS: &str = "steambridge_verify:not-macos";

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn bad_args() -> String {
    format!("{VERIFY_OP}:bad-args")
}

/// `steambridge_verify`'s one argument object. The bottle is not an argument: it is derived from the numeric app
/// id, and `bottleSettings.wineCrossoverBottle` is only checked against it.
///
/// The `Debug` derive is deliberately absent (T-28-04): `bottleSettings` can carry paths.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VerifyArgs {
    pub app_id: String,
    /// Whether the game's bottle runs it or a bridge launch is in flight (`isBridgeGameRunning`), read by the TS
    /// driver, which owns the monitors.
    pub running: bool,
    /// Whether an install or update of the app is in flight on the TS side (`nativeInstallsInFlight`).
    pub busy: bool,
    /// The game's bottle settings, an object. Opaque but for `wineCrossoverBottle`. Exactly one of this and
    /// [`VerifyArgs::redist_skipped`] is sent.
    #[serde(default)]
    pub bottle_settings: Option<Value>,
    /// Why the redist pass is skipped (the caller's reason), sent instead of `bottle_settings`.
    #[serde(default)]
    pub redist_skipped: Option<String>,
}

impl VerifyArgs {
    /// Every string within its bound (UTF-16 code units, as zod counts); exactly one of `bottleSettings` and
    /// `redistSkipped`.
    pub fn within_bounds(&self) -> bool {
        utf16_len(&self.app_id) <= ID_MAX
            && self.bottle_settings.is_some() != self.redist_skipped.is_some()
            && self
                .redist_skipped
                .as_deref()
                .is_none_or(|reason| utf16_len(reason) <= REDIST_SKIPPED_MAX)
    }

    /// The per-game rule: the per-game bottle name the numeric app id names, `None` unless `bottleSettings`, when
    /// sent, names exactly that bottle in `wineCrossoverBottle`. A non-numeric app id names no bottle.
    pub fn per_game_bottle(&self) -> Option<String> {
        let name = bridge_bottle_name_for(&self.app_id)?;
        let Some(settings) = &self.bottle_settings else {
            return Some(name);
        };
        let given = settings.as_object()?.get("wineCrossoverBottle")?.as_str()?;
        (given == name).then_some(name)
    }

    /// The bottle name when every entry rule that needs no context holds.
    fn valid_bottle(&self) -> Option<String> {
        if !self.within_bounds() {
            return None;
        }
        self.per_game_bottle()
    }
}

/// `steambridge_verify` over the installed install and maintenance contexts (`NOT_READY` while either is missing,
/// before the shell's boot). The per-game rule runs first, so a payload naming another bottle is `bad-args`
/// whether or not a context exists.
pub fn verify_op(bridge: &BridgeCtx, args: &VerifyArgs) -> Result<Value, String> {
    args.valid_bottle().ok_or_else(bad_args)?;
    let ictx = install::current().ok_or_else(|| NOT_READY.to_string())?;
    let mctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    verify_op_with(bridge, &ictx, &mctx, args)
}

/// [`verify_op`] over explicit contexts (a test's own). Answers `{ outcome, .. }` as the module documents.
pub fn verify_op_with(
    bridge: &BridgeCtx,
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &VerifyArgs,
) -> Result<Value, String> {
    // The per-game rule first, on every platform: a payload naming any other bottle is refused the same way
    // everywhere, and the refusal reads no context.
    let Some(bottle) = args.valid_bottle() else {
        return Err(bad_args());
    };
    if ictx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    if ictx.platform != "darwin" {
        return Err(NOT_MACOS.to_string());
    }
    let app = args.app_id.as_str();
    if args.running {
        return Ok(error_answer(refused_running(ictx, mctx, app), Value::Null));
    }
    if args.busy {
        return Ok(error_answer(busy(ictx, mctx, app), Value::Null));
    }
    // Registered before any read or spawn: a cancel by app id and a quit both reach the run from here.
    let tracked = track_op(&ictx.shutdown, "bridge verify", app);
    let flown = single_flight(FlightKind::Verify, app, || {
        // A panic anywhere in the flow becomes the op's `panic` word, so a caller gets an answer.
        catch_unwind(AssertUnwindSafe(|| {
            run(bridge, ictx, mctx, args, &bottle, tracked.token())
        }))
        .map_err(|_| {
            log::error!("{VERIFY_OP}: the verify panicked for {app}");
            format!("{VERIFY_OP}:panic")
        })
    });
    match flown {
        // Another op of the app is in flight in Rust: the same refusal the TS driver's `busy` argument gets.
        Err(word) if word == FlightKind::Verify.op().to_string() + ":busy" => {
            log::info!("{VERIFY_OP}: appId {app} refused, another op is in flight");
            Ok(error_answer(busy(ictx, mctx, app), Value::Null))
        }
        other => other,
    }
}

/// `{ outcome: "error", error, drmPrefetch }`.
fn error_answer(error: String, drm_prefetch: Value) -> Value {
    json!({ "outcome": "error", "error": error, "drmPrefetch": drm_prefetch })
}

/// `{ outcome: "cancelled", drmPrefetch }`.
fn cancelled_answer(drm_prefetch: Value) -> Value {
    json!({ "outcome": "cancelled", "drmPrefetch": drm_prefetch })
}

fn refused_running(ictx: &InstallCtx, mctx: &MaintenanceCtx, app: &str) -> String {
    mctx.copies.t_unescaped(
        "gamelib:steam.verify.refusedRunning",
        "Quit {{title}} before verifying it.",
        &params(&[("title", title_of(ictx, app))]),
    )
}

fn busy(ictx: &InstallCtx, mctx: &MaintenanceCtx, app: &str) -> String {
    mctx.copies.t_unescaped(
        "gamelib:steam.verify.busy",
        "{{title}} is installing or updating; verify it when that finishes.",
        &params(&[("title", title_of(ictx, app))]),
    )
}

fn manifest_unreadable(mctx: &MaintenanceCtx) -> String {
    mctx.copies.t_unescaped(
        "gamelib:steam.verify.manifestUnreadable",
        "The install manifest could not be read",
        &params(&[]),
    )
}

/// What `parseAcfInstalledDepotsReply` narrows `readAcfInstalledDepots` to, as the job's `installed` object: the
/// optional build and each depot's strings, exact (a GID exceeds 2^53). A reply the op cannot read is `None`: no
/// verify runs over guessed depots.
fn narrow_installed(reply: &Value) -> Option<Value> {
    let object = reply.as_object()?;
    let buildid = match object.get("buildid") {
        None => None,
        Some(Value::String(build)) => Some(build.clone()),
        Some(_) => return None,
    };
    let mut depots = Vec::new();
    for depot in object.get("installedDepots")?.as_array()? {
        let depot = depot.as_object()?;
        let text = |member: &str| depot.get(member)?.as_str().map(str::to_string);
        let mut narrowed = json!({
            "depotId": text("depotId")?,
            "manifest": text("manifest")?,
            "size": text("size")?,
        });
        match depot.get("dlcAppId") {
            None => {}
            Some(Value::String(dlc)) => narrowed["dlcAppId"] = json!(dlc),
            Some(_) => return None,
        }
        depots.push(narrowed);
    }
    let mut installed = json!({ "depots": depots });
    if let Some(buildid) = buildid {
        installed["buildid"] = json!(buildid);
    }
    Some(installed)
}

/// The flow, once the flight is led.
fn run(
    bridge: &BridgeCtx,
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &VerifyArgs,
    bottle: &str,
    cancel: &CancelToken,
) -> Value {
    let app = args.app_id.as_str();
    let title = title_of(ictx, app);

    let context = match parse_context(&mctx.depot.update_context(app)) {
        Ok(context) => context,
        Err(error) => {
            log::info!("{VERIFY_OP}: appId {app} no usable context");
            return error_answer(error, Value::Null);
        }
    };
    // A context naming any bottle but the app's own per-game one is not trusted (T-95.2-10, T-95.3-16).
    if context.bridge_bottle_name != bottle {
        log::warn!("{VERIFY_OP}: the context names another bottle for {app}");
        let generic = generic_install_error();
        return error_answer(
            failed(mctx, &title, generic["error"].as_str().unwrap_or_default()),
            Value::Null,
        );
    }
    let Some(installed) = mctx
        .depot
        .installed_depots(&context.steamapps_dir, app)
        .as_ref()
        .and_then(narrow_installed)
    else {
        log::info!("{VERIFY_OP}: appId {app} install manifest unreadable");
        return error_answer(manifest_unreadable(mctx), Value::Null);
    };

    // The depot job SHA-1-checks every manifest file and the in-place `steam_api(64).dll` is our shim, so put the
    // parked genuine bytes back first: the job then verifies the genuine DLL, and `repaired` means real damage.
    // The follow-ups below re-place the shim after every outcome.
    let restored = restore_parked_originals(ictx, &context, app, bottle, cancel);
    if restored > 0 {
        log::info!(
            "{VERIFY_OP}: appId {app} restored {restored} parked steam_api original(s) before the job"
        );
    }

    log::info!(
        "{VERIFY_OP}: appId {app} starting verify (branch {}, build {}, {} depot(s))",
        safe_word(&context.branch),
        installed["buildid"].as_str().map_or("unknown", safe_word),
        installed["depots"].as_array().map_or(0, Vec::len)
    );
    // A panic in the job must not skip the follow-ups: the restore above took the shim off (95.3 IN-01).
    let job = catch_unwind(AssertUnwindSafe(|| {
        parse_outcome(&mctx.depot.verify(
            json!({
                "appId": app,
                "opts": {
                    "os": "windows",
                    "branch": context.branch,
                    "targetSteamappsDir": context.steamapps_dir,
                    "installdir": context.installdir,
                    "defaultSteamPath": mctx.depot.default_steam_path(),
                },
                "installed": installed,
            }),
            cancel,
        ))
    }));

    // The job was attempted: re-place the shim and re-check the shared-redist ledger whatever the outcome.
    let report = run_followups(
        bridge,
        ictx,
        app,
        bottle,
        RedistInput {
            settings: args.bottle_settings.as_ref(),
            skipped: args.redist_skipped.as_deref(),
        },
        true,
        &[],
    );
    let prefetch = report.drm_prefetch.clone();
    // The shim is back, so the panic goes on to the op's guard, which answers `panic`.
    let outcome = job.unwrap_or_else(|panic| resume_unwind(panic));

    // An abort that raced a finished job still reports cancelled: a stop, not an error.
    if outcome.status == JobStatus::Cancelled || cancel.is_cancelled() {
        log::info!("{VERIFY_OP}: appId {app} cancelled");
        return cancelled_answer(prefetch);
    }
    if outcome.status == JobStatus::Error {
        log::warn!("{VERIFY_OP}: appId {app} failed");
        let generic = generic_install_error();
        let error = outcome
            .error
            .or_else(|| generic["error"].as_str().map(str::to_string))
            .unwrap_or_default();
        return error_answer(failed(mctx, &title, &error), prefetch);
    }
    if !report.errors.is_empty() {
        log::warn!(
            "{VERIFY_OP}: appId {app} follow-ups reported {} error(s)",
            report.errors.len()
        );
        let error = mctx.copies.t_unescaped(
            "gamelib:steam.verify.followUpsFailed",
            "Verified {{title}}, but the bridge follow-ups failed: {{errors}}",
            &params(&[("title", title), ("errors", report.errors.join("; "))]),
        );
        return error_answer(error, prefetch);
    }

    let mut lines = Vec::new();
    if !outcome.skipped_depots.is_empty() {
        lines.push(format!(
            "skipped depots: {}",
            outcome.skipped_depots.join(", ")
        ));
    }
    lines.push(format!(
        "follow-ups: shimTouched={} redistRan={} drmPrefetched={}",
        report.shim_touched, report.redist_ran, report.drm_scanned
    ));
    log::info!(
        "{VERIFY_OP}: appId {app} verified (repaired={}, skippedDepots={})",
        outcome.repaired,
        outcome.skipped_depots.len()
    );
    // 95.3 WR-03: a skipped depot's files were never checked, so a run that repaired nothing cannot claim a clean
    // tree. A repair it did make is still true.
    let repaired =
        (outcome.repaired || outcome.skipped_depots.is_empty()).then_some(outcome.repaired);
    let mut answer = json!({
        "outcome": "verified",
        "repaired": repaired,
        "report": lines.join("\n"),
        "drmPrefetch": prefetch,
    });
    if !outcome.skipped_depots.is_empty() {
        answer["partial"] = json!(true);
    }
    answer
}

/// Puts the parked genuine bytes (`<dll>.gamelib-orig`) back over every in-place GameLib shim the placement's own
/// walk reaches (the install root to `RUNTIME_WALK_MAX_DEPTH`, plus the Unreal Steamworks folder), and answers how
/// many it restored. Every write goes through [`restore_original_if_backed_up`], with the per-game bottle as the
/// containment root (T-95.3-44); a backup carrying shim bytes is never restored (T-95.3-45). Nothing is written
/// when the token is already cancelled, when the context's `steamapps` is not the bottle's own, or when the job
/// would refuse the installdir: the job would check a tree this did not prepare.
fn restore_parked_originals(
    ictx: &InstallCtx,
    context: &UpdateContext,
    app: &str,
    bottle: &str,
    cancel: &CancelToken,
) -> usize {
    if cancel.is_cancelled() {
        return 0;
    }
    let steamapps = bottle_steamapps_dir(&ictx.user_home, bottle);
    if lexical_resolve(&steamapps) != lexical_resolve(Path::new(&context.steamapps_dir)) {
        log::warn!(
            "{VERIFY_OP}: appId {app} context steamapps is not the bottle's own; nothing restored"
        );
        return 0;
    }
    // The job's own sanitising of the same installdir (`verify_inner`), so both prepare and check one tree.
    let Ok(installdir) = sanitize_installdir(Some(&context.installdir), app, &steamapps) else {
        return 0;
    };
    let install_root = steamapps.join("common").join(installdir);
    let bottle_root = bottle_dir(&ictx.user_home, bottle);
    // The placement's two walk roots (`place_runtime_or_none`).
    let extra_roots: Vec<PathBuf> = find_unreal_layout(&bottle_root, &install_root)
        .and_then(|layout| layout.steamworks_dir)
        .into_iter()
        .collect();
    find_runtime_loaded_steam_api_dlls(&install_root, &extra_roots)
        .iter()
        .filter(|dll| dll.is_gamelib_shim)
        .filter(|dll| {
            restore_original_if_backed_up(&bottle_root, &dll.path) == RestoreOutcome::Restored
        })
        .count()
}

/// `Could not verify {{title}}: {{error}}`.
fn failed(mctx: &MaintenanceCtx, title: &str, error: &str) -> String {
    mctx.copies.t_unescaped(
        "gamelib:steam.verify.failed",
        "Could not verify {{title}}: {{error}}",
        &params(&[("title", title.to_string()), ("error", error.to_string())]),
    )
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::channel;
    use std::sync::Arc;
    use std::time::Duration;

    use super::super::test_fakes::{MFake, CALL_INSTALLED, CALL_VERIFY};
    use super::*;
    use crate::install::test_fakes::{bridge_ctx_over, Fake, Gate, MemStore};
    use gamelib_steaminstall::bridge_facts::bottle_steamapps_dir;

    fn args(v: Value) -> VerifyArgs {
        serde_json::from_value(v).expect("a good payload decodes")
    }

    fn call(app: &str) -> Value {
        json!({ "appId": app, "running": false, "busy": false, "redistSkipped": "no engine" })
    }

    struct Rig {
        fake: Arc<Fake>,
        m: Arc<MFake>,
        store: Arc<MemStore>,
    }

    impl Rig {
        fn new(app: &str) -> Rig {
            let fake = Fake::new();
            *fake.title.lock().unwrap() = Some("Synthetic Game".to_string());
            Rig {
                fake,
                m: MFake::new(),
                store: MemStore::with_entries(&[app]),
            }
        }

        fn run_args(&self, platform: &'static str, a: &VerifyArgs) -> Result<Value, String> {
            verify_op_with(
                &bridge_ctx_over(self.store.clone()),
                &self.fake.ctx(platform),
                &self.m.ctx(),
                a,
            )
        }

        fn run(&self, app: &str) -> Value {
            self.run_args("darwin", &args(call(app)))
                .expect("the op answered")
        }
    }

    /// Shim bytes: ASCII carrying the shim marker, as the placement writes.
    const SHIM: &[u8] = b"MZ shim GameLibSteamBridgeShim/2 shim shim";
    /// A game's genuine `steam_api.dll`: no shim marker, no loopback marker.
    const GENUINE: &[u8] = b"MZ genuine steam api bytes";

    /// A canonicalised temp home (macOS hands out `/var` -> `/private/var` and the restore resolves real parents).
    fn temp_home() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::Builder::new()
            .prefix("gamelib-verify-")
            .tempdir()
            .expect("temp home");
        let root = std::fs::canonicalize(dir.path()).expect("canonical home");
        (dir, root)
    }

    fn put(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
        std::fs::write(path, bytes).expect("write");
    }

    fn get(path: &Path) -> Vec<u8> {
        std::fs::read(path).expect("read")
    }

    fn orig(dll: &Path) -> PathBuf {
        crate::originals::backup_path_for(dll)
    }

    impl Rig {
        /// Points the maintenance context at the per-game bottle under `home` and answers its install root.
        fn arrange(&self, app: &str, home: &Path, installdir: &str) -> PathBuf {
            let bottle = bridge_bottle_name_for(app).expect("a numeric app id");
            let steamapps = bottle_steamapps_dir(home, &bottle);
            std::fs::create_dir_all(&steamapps).expect("steamapps");
            let mut context = MFake::good_context(app);
            context["steamappsDir"] = json!(steamapps.to_string_lossy());
            context["installdir"] = json!(installdir);
            *self.m.context_answer.lock().unwrap() = Some(context);
            steamapps.join("common").join(installdir)
        }

        /// The job's content-aware model: these genuine bytes at these paths.
        fn expect_genuine(&self, expected: &[(&Path, &[u8])]) {
            *self.m.verify_model.lock().unwrap() = Some(
                expected
                    .iter()
                    .map(|(path, bytes)| (path.to_path_buf(), bytes.to_vec()))
                    .collect(),
            );
        }

        fn run_home(
            &self,
            home: &Path,
            platform: &'static str,
            a: &VerifyArgs,
        ) -> Result<Value, String> {
            let mut ictx = self.fake.ctx(platform);
            ictx.user_home = home.to_path_buf();
            verify_op_with(
                &bridge_ctx_over(self.store.clone()),
                &ictx,
                &self.m.ctx(),
                a,
            )
        }

        fn saw(&self) -> Vec<(PathBuf, Vec<u8>)> {
            self.m.verify_saw.lock().unwrap().clone()
        }
    }

    #[test]
    fn a_shim_placed_intact_tree_verifies_clean() {
        let app = "850020";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let install = rig.arrange(app, &home, "Game");
        let dll = install.join("steam_api.dll");
        put(&dll, SHIM);
        put(&orig(&dll), GENUINE);
        rig.expect_genuine(&[(&dll, GENUINE)]);
        let out = rig
            .run_home(&home, "darwin", &args(call(app)))
            .expect("the op answered");
        assert_eq!(out["outcome"], "verified");
        assert_eq!(out["repaired"], false, "a shim-placed intact tree is clean");
        assert_eq!(
            rig.saw(),
            vec![(dll.clone(), GENUINE.to_vec())],
            "the job compared the genuine bytes, not the shim"
        );
        assert_eq!(
            get(&orig(&dll)),
            GENUINE,
            "the parked original is untouched"
        );
        assert_eq!(rig.fake.place_calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_clean_verify_answers_verified_not_repaired_with_the_follow_ups_report() {
        let app = "850001";
        let rig = Rig::new(app);
        let out = rig.run(app);
        assert_eq!(out["outcome"], "verified");
        assert_eq!(out["repaired"], false);
        assert_eq!(out.get("partial"), None, "every depot was checked");
        assert_eq!(
            out["report"],
            "follow-ups: shimTouched=true redistRan=false drmPrefetched=true"
        );
        assert_eq!(out["drmPrefetch"], Value::Null);
        assert_eq!(rig.m.call_names(), ["context", "installed", "verify"]);
        assert!(
            rig.fake.nothing_sent(),
            "a verify owes no frame and no finish"
        );
    }

    #[test]
    fn a_repaired_verify_says_so_and_skipped_depots_lead_the_report() {
        let app = "850002";
        let rig = Rig::new(app);
        *rig.m.verify_answer.lock().unwrap() =
            json!({ "status": "done", "repaired": true, "skippedDepots": ["1003", "1004"] });
        let out = rig.run(app);
        assert_eq!(out["repaired"], true);
        assert_eq!(out["partial"], true);
        assert_eq!(
            out["report"],
            "skipped depots: 1003, 1004\nfollow-ups: shimTouched=true redistRan=false drmPrefetched=true"
        );
    }

    #[test]
    fn a_verify_that_skipped_depots_and_repaired_nothing_does_not_claim_a_clean_tree() {
        let app = "850040";
        let rig = Rig::new(app);
        *rig.m.verify_answer.lock().unwrap() =
            json!({ "status": "done", "repaired": false, "skippedDepots": ["1003"] });
        let out = rig.run(app);
        assert_eq!(out["outcome"], "verified");
        assert_eq!(out["repaired"], Value::Null);
        assert_eq!(out["partial"], true);
    }

    #[test]
    fn a_job_that_panics_still_gets_the_shim_placed_again() {
        let app = "850041";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let install = rig.arrange(app, &home, "Game");
        let dll = install.join("steam_api.dll");
        put(&dll, SHIM);
        put(&orig(&dll), GENUINE);
        rig.m
            .verify_panics
            .store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            rig.run_home(&home, "darwin", &args(call(app))),
            Err("steambridge_verify:panic".to_string())
        );
        assert_eq!(get(&dll), GENUINE, "the restore ran before the job");
        assert_eq!(rig.fake.place_calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_job_gets_the_contexts_opts_and_the_narrowed_installed_depots() {
        let app = "850003";
        let rig = Rig::new(app);
        rig.run(app);
        let job = rig.m.call_arg(CALL_VERIFY).expect("a job ran");
        assert_eq!(
            job,
            json!({
                "appId": app,
                "opts": {
                    "os": "windows",
                    "branch": "public",
                    "targetSteamappsDir": "/gamelib-steambridge-test-home/steamapps",
                    "installdir": "Game",
                    "defaultSteamPath": "/gamelib-steambridge-test-home/steam"
                },
                "installed": {
                    "buildid": "321",
                    "depots": [
                        { "depotId": "1001", "manifest": "11", "size": "0" },
                        { "depotId": "1002", "manifest": "22", "size": "0" }
                    ]
                }
            })
        );
        assert_eq!(
            rig.m.call_arg(CALL_INSTALLED),
            Some(json!({
                "steamappsDir": "/gamelib-steambridge-test-home/steamapps",
                "appId": app
            }))
        );
    }

    #[test]
    fn a_running_game_and_a_busy_app_answer_their_copies_with_no_call() {
        let app = "850004";
        let rig = Rig::new(app);
        let mut running = call(app);
        running["running"] = json!(true);
        assert_eq!(
            rig.run_args("darwin", &args(running.clone())),
            Ok(json!({
                "outcome": "error",
                "error": "Quit Synthetic Game before verifying it.",
                "drmPrefetch": null
            }))
        );
        let mut busy = call(app);
        busy["busy"] = json!(true);
        assert_eq!(
            rig.run_args("darwin", &args(busy)),
            Ok(json!({
                "outcome": "error",
                "error": "Synthetic Game is installing or updating; verify it when that finishes.",
                "drmPrefetch": null
            }))
        );
        assert!(rig.m.call_names().is_empty());
        assert!(rig.fake.nothing_sent());
        // With no library title the app id stands in.
        *rig.fake.title.lock().unwrap() = None;
        let out = rig.run_args("darwin", &args(running)).expect("answered");
        assert_eq!(out["error"], "Quit 850004 before verifying it.");
    }

    #[test]
    fn verifying_a_clean_tree_twice_answers_clean_twice_with_the_same_follow_ups() {
        let app = "850005";
        let rig = Rig::new(app);
        let first = rig.run(app);
        let second = rig.run(app);
        assert_eq!(first, second);
        assert_eq!(first["outcome"], "verified");
        assert_eq!(first["repaired"], false);
        assert_eq!(
            rig.m.call_names(),
            [
                "context",
                "installed",
                "verify",
                "context",
                "installed",
                "verify"
            ]
        );
        assert_eq!(
            rig.fake.place_calls.lock().unwrap().len(),
            2,
            "the follow-ups ran both times"
        );
    }

    #[test]
    fn the_follow_ups_run_after_a_failed_and_after_a_cancelled_job() {
        let app = "850006";
        let rig = Rig::new(app);
        *rig.m.verify_answer.lock().unwrap() = json!({ "status": "error", "error": "cdn down" });
        let out = rig.run(app);
        assert_eq!(
            out,
            json!({
                "outcome": "error",
                "error": "Could not verify Synthetic Game: cdn down",
                "drmPrefetch": null
            })
        );
        assert_eq!(rig.fake.place_calls.lock().unwrap().len(), 1);
        *rig.m.verify_answer.lock().unwrap() = json!({ "status": "cancelled" });
        let out = rig.run(app);
        assert_eq!(out, json!({ "outcome": "cancelled", "drmPrefetch": null }));
        assert_eq!(rig.fake.place_calls.lock().unwrap().len(), 2);
    }

    #[test]
    fn an_unreadable_job_reply_is_the_generic_failure() {
        let app = "850007";
        let rig = Rig::new(app);
        *rig.m.verify_answer.lock().unwrap() = json!({ "status": "verified" });
        assert_eq!(
            rig.run(app)["error"],
            "Could not verify Synthetic Game: The Steam download failed."
        );
        assert_eq!(rig.fake.place_calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_stop_that_raced_a_finished_job_still_answers_cancelled() {
        let app = "850008";
        let rig = Rig::new(app);
        *rig.m.cancel_after.lock().unwrap() = Some(CALL_VERIFY);
        let out = rig.run(app);
        assert_eq!(out["outcome"], "cancelled");
        assert_eq!(
            rig.fake.place_calls.lock().unwrap().len(),
            1,
            "the follow-ups ran before the mapping"
        );
    }

    #[test]
    fn follow_up_errors_after_a_done_job_answer_the_follow_ups_copy() {
        let app = "850009";
        let rig = Rig::new(app);
        rig.fake
            .no_exe
            .store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            rig.run(app),
            json!({
                "outcome": "error",
                "error": "Verified Synthetic Game, but the bridge follow-ups failed: resolve-launch-exe: no Windows launch executable resolved",
                "drmPrefetch": null
            })
        );
    }

    #[test]
    fn an_unreadable_manifest_or_context_makes_no_job() {
        let app = "850010";
        let rig = Rig::new(app);
        *rig.m.installed_answer.lock().unwrap() = None;
        assert_eq!(
            rig.run(app)["error"],
            "The install manifest could not be read"
        );
        assert_eq!(rig.m.call_names(), ["context", "installed"]);
        *rig.m.installed_answer.lock().unwrap() =
            Some(json!({ "installedDepots": [{ "depotId": 5 }] }));
        assert_eq!(
            rig.run(app)["error"],
            "The install manifest could not be read"
        );
        *rig.m.context_answer.lock().unwrap() = Some(json!({ "error": "No bridge install found" }));
        assert_eq!(rig.run(app)["error"], "No bridge install found");
        // A context naming another app's bottle is not trusted.
        *rig.m.context_answer.lock().unwrap() = Some(MFake::good_context("850011"));
        let out = rig.run(app);
        assert_eq!(out["outcome"], "error");
        assert!(!rig.m.call_names().contains(&CALL_VERIFY));
        assert!(rig.fake.place_calls.lock().unwrap().is_empty());
    }

    #[test]
    fn the_entry_rules_run_before_any_read() {
        let app = "850012";
        let rig = Rig::new(app);
        // The per-game rule: another bottle, no redist input, both are bad args on every platform.
        let mut other = call(app);
        other.as_object_mut().unwrap().remove("redistSkipped");
        other["bottleSettings"] = json!({ "wineCrossoverBottle": "Somebody-Else" });
        assert_eq!(
            rig.run_args("linux", &args(other)),
            Err("steambridge_verify:bad-args".to_string())
        );
        let none = json!({ "appId": app, "running": false, "busy": false });
        assert_eq!(
            rig.run_args("darwin", &args(none)),
            Err("steambridge_verify:bad-args".to_string())
        );
        assert_eq!(
            rig.run_args("linux", &args(call(app))),
            Err(NOT_MACOS.to_string())
        );
        assert!(
            serde_json::from_value::<VerifyArgs>(json!({
                "appId": app, "running": false, "busy": false, "redistSkipped": "x", "extra": 1
            }))
            .is_err(),
            "an unknown member is refused"
        );
        assert!(rig.m.call_names().is_empty());
    }

    #[test]
    fn a_second_verify_of_the_app_in_flight_is_refused_with_the_busy_copy() {
        let app = "850013";
        let rig = Arc::new(Rig::new(app));
        let (entered_tx, entered_rx) = channel();
        let (release_tx, release_rx) = channel::<()>();
        *rig.m.verify_gate.lock().unwrap() = Some(Gate {
            entered: entered_tx,
            release: release_rx,
        });
        let leader = {
            let rig = rig.clone();
            std::thread::spawn(move || rig.run(app))
        };
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the first verify is inside its job");
        let second = rig.run_args("darwin", &args(call(app))).expect("answered");
        assert_eq!(second["outcome"], "error");
        assert_eq!(
            second["error"],
            "Synthetic Game is installing or updating; verify it when that finishes."
        );
        release_tx.send(()).unwrap();
        assert_eq!(leader.join().unwrap()["outcome"], "verified");
    }

    /// Seeds a shim at `dll` with `backup` parked beside it (`None` parks nothing).
    fn seed_shim(dll: &Path, backup: Option<&[u8]>) {
        put(dll, SHIM);
        if let Some(bytes) = backup {
            put(&orig(dll), bytes);
        }
    }

    /// What [`restore_parked_originals`] answers over the rig's current context, called directly.
    fn restored_count(rig: &Rig, home: &Path, app: &str) -> usize {
        let mut ictx = rig.fake.ctx("darwin");
        ictx.user_home = home.to_path_buf();
        let context = parse_context(
            &rig.m
                .context_answer
                .lock()
                .unwrap()
                .clone()
                .expect("a context"),
        )
        .map_err(|e| e.to_string())
        .expect("a good context");
        let bottle = bridge_bottle_name_for(app).expect("a numeric app id");
        restore_parked_originals(&ictx, &context, app, &bottle, &CancelToken::new())
    }

    /// Runs the op over `home` and answers its answer, which must be a verify of the intact tree.
    fn verified_clean(rig: &Rig, home: &Path, app: &str) {
        let out = rig
            .run_home(home, "darwin", &args(call(app)))
            .expect("the op answered");
        assert_eq!(out["outcome"], "verified");
        assert_eq!(out["repaired"], false, "the intact tree is clean");
        assert_eq!(rig.fake.place_calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_unity_steam_api64_under_plugins_is_put_back_too() {
        let app = "850021";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let install = rig.arrange(app, &home, "Game");
        let dll = install.join("Game_Data/Plugins/x86_64/steam_api64.dll");
        seed_shim(&dll, Some(GENUINE));
        rig.expect_genuine(&[(&dll, GENUINE)]);
        verified_clean(&rig, &home, app);
        assert_eq!(rig.saw(), vec![(dll.clone(), GENUINE.to_vec())]);
        // A fresh seed: the helper alone restores exactly one.
        let (_dir2, home2) = temp_home();
        let rig2 = Rig::new(app);
        let dll2 = rig2
            .arrange(app, &home2, "Game")
            .join("Game_Data/Plugins/x86_64/steam_api64.dll");
        seed_shim(&dll2, Some(GENUINE));
        assert_eq!(restored_count(&rig2, &home2, app), 1);
        assert_eq!(get(&dll2), GENUINE);
    }

    #[test]
    fn both_shims_in_one_tree_are_put_back() {
        let app = "850022";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let install = rig.arrange(app, &home, "Game");
        let first = install.join("steam_api.dll");
        let second = install.join("bin/steam_api64.dll");
        seed_shim(&first, Some(GENUINE));
        seed_shim(&second, Some(GENUINE));
        rig.expect_genuine(&[(&first, GENUINE), (&second, GENUINE)]);
        verified_clean(&rig, &home, app);
        assert_eq!(rig.saw().len(), 2);
        assert!(rig.saw().iter().all(|(_, bytes)| bytes == GENUINE));
        let (_dir2, home2) = temp_home();
        let rig2 = Rig::new(app);
        let install2 = rig2.arrange(app, &home2, "Game");
        seed_shim(&install2.join("steam_api.dll"), Some(GENUINE));
        seed_shim(&install2.join("bin/steam_api64.dll"), Some(GENUINE));
        assert_eq!(restored_count(&rig2, &home2, app), 2);
    }

    #[test]
    fn an_unreal_steamworks_shim_is_put_back() {
        let app = "850023";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let install = rig.arrange(app, &home, "Game");
        let dll =
            install.join("Engine/Binaries/ThirdParty/Steamworks/Steamv153/Win64/steam_api64.dll");
        seed_shim(&dll, Some(GENUINE));
        rig.expect_genuine(&[(&dll, GENUINE)]);
        verified_clean(&rig, &home, app);
        assert_eq!(rig.saw(), vec![(dll.clone(), GENUINE.to_vec())]);
    }

    #[test]
    fn a_shim_with_no_parked_original_still_reads_repaired() {
        let app = "850024";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let dll = rig.arrange(app, &home, "Game").join("steam_api.dll");
        seed_shim(&dll, None);
        rig.expect_genuine(&[(&dll, GENUINE)]);
        let out = rig
            .run_home(&home, "darwin", &args(call(app)))
            .expect("the op answered");
        assert_eq!(out["outcome"], "verified");
        assert_eq!(out["repaired"], true, "the genuine original is missing");
        assert_eq!(
            rig.saw(),
            vec![(dll.clone(), SHIM.to_vec())],
            "nothing was restored: the job saw the shim"
        );
        assert!(!orig(&dll).exists(), "no backup was invented");
    }

    #[test]
    fn a_parked_original_carrying_shim_bytes_is_never_restored() {
        let app = "850025";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let dll = rig.arrange(app, &home, "Game").join("steam_api.dll");
        seed_shim(&dll, Some(SHIM));
        rig.expect_genuine(&[(&dll, GENUINE)]);
        let out = rig
            .run_home(&home, "darwin", &args(call(app)))
            .expect("the op answered");
        assert_eq!(out["repaired"], true);
        assert_eq!(
            rig.saw(),
            vec![(dll.clone(), SHIM.to_vec())],
            "the in-place bytes were unchanged at job time"
        );
        assert_eq!(get(&orig(&dll)), SHIM, "the backup is kept as it was");
    }

    #[test]
    fn a_damaged_parked_original_reads_repaired() {
        let app = "850026";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let dll = rig.arrange(app, &home, "Game").join("steam_api.dll");
        let damaged: &[u8] = b"MZ damaged steam api bytes";
        seed_shim(&dll, Some(damaged));
        rig.expect_genuine(&[(&dll, GENUINE)]);
        let out = rig
            .run_home(&home, "darwin", &args(call(app)))
            .expect("the op answered");
        assert_eq!(out["repaired"], true, "damage is reported, not hidden");
        assert_eq!(
            rig.saw(),
            vec![(dll.clone(), damaged.to_vec())],
            "the damaged parked bytes were restored and the job compared them"
        );
        assert_eq!(
            get(&orig(&dll)),
            damaged,
            "the restore never edits the backup"
        );
    }

    #[test]
    fn a_genuine_dll_in_place_is_left_alone() {
        let app = "850027";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let dll = rig.arrange(app, &home, "Game").join("steam_api.dll");
        put(&dll, GENUINE);
        put(&orig(&dll), b"MZ some other genuine bytes");
        rig.expect_genuine(&[(&dll, GENUINE)]);
        verified_clean(&rig, &home, app);
        assert_eq!(rig.saw(), vec![(dll.clone(), GENUINE.to_vec())]);
        assert_eq!(get(&dll), GENUINE);
        assert_eq!(get(&orig(&dll)), b"MZ some other genuine bytes");
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_steam_api_dll_is_not_written_through() {
        let app = "850028";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let install = rig.arrange(app, &home, "Game");
        let outside = home.join("outside-shim.dll");
        put(&outside, SHIM);
        let link = install.join("steam_api.dll");
        std::fs::create_dir_all(&install).expect("install root");
        std::os::unix::fs::symlink(&outside, &link).expect("symlink");
        put(&orig(&link), GENUINE);
        rig.expect_genuine(&[]);
        let out = rig
            .run_home(&home, "darwin", &args(call(app)))
            .expect("the op answered");
        assert_eq!(out["outcome"], "verified");
        assert_eq!(get(&outside), SHIM, "the link target was never written");
        assert!(
            std::fs::symlink_metadata(&link)
                .expect("the link")
                .file_type()
                .is_symlink(),
            "the link is still a link"
        );
        assert_eq!(restored_count(&rig, &home, app), 0);
    }

    #[test]
    fn a_foreign_steamapps_or_unsafe_installdir_restores_nothing() {
        let app = "850029";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let install = rig.arrange(app, &home, "Game");
        let dll = install.join("steam_api.dll");
        seed_shim(&dll, Some(GENUINE));
        // A context whose steamapps is not the bottle's own.
        let mut foreign = MFake::good_context(app);
        foreign["steamappsDir"] = json!(home.join("elsewhere/steamapps").to_string_lossy());
        *rig.m.context_answer.lock().unwrap() = Some(foreign);
        rig.expect_genuine(&[(&dll, GENUINE)]);
        let out = rig
            .run_home(&home, "darwin", &args(call(app)))
            .expect("the op answered");
        assert_eq!(out["repaired"], true);
        assert_eq!(rig.saw(), vec![(dll.clone(), SHIM.to_vec())]);
        assert_eq!(restored_count(&rig, &home, app), 0);

        // An installdir the job's own sanitising refuses: a shim at the escaped place is left untouched.
        let (_dir2, home2) = temp_home();
        let rig2 = Rig::new(app);
        rig2.arrange(app, &home2, "../escape");
        let steamapps =
            bottle_steamapps_dir(&home2, &bridge_bottle_name_for(app).expect("a bottle"));
        let escaped = steamapps.join("escape/steam_api.dll");
        seed_shim(&escaped, Some(GENUINE));
        rig2.expect_genuine(&[(&escaped, GENUINE)]);
        rig2.run_home(&home2, "darwin", &args(call(app)))
            .expect("the op answered");
        assert_eq!(rig2.saw(), vec![(escaped.clone(), SHIM.to_vec())]);
        assert_eq!(restored_count(&rig2, &home2, app), 0);
    }

    #[test]
    fn the_entry_refusals_write_nothing() {
        let app = "850030";
        let (_dir, home) = temp_home();
        let rig = Rig::new(app);
        let dll = rig.arrange(app, &home, "Game").join("steam_api.dll");
        seed_shim(&dll, Some(GENUINE));
        rig.expect_genuine(&[(&dll, GENUINE)]);
        let untouched = |rig: &Rig| {
            assert_eq!(get(&dll), SHIM, "the shim is untouched");
            assert_eq!(get(&orig(&dll)), GENUINE, "the backup is untouched");
            assert!(!rig.m.call_names().contains(&CALL_VERIFY), "no job ran");
            assert!(rig.saw().is_empty());
            assert!(rig.fake.place_calls.lock().unwrap().is_empty());
        };
        let mut running = call(app);
        running["running"] = json!(true);
        rig.run_home(&home, "darwin", &args(running))
            .expect("answered");
        untouched(&rig);
        let mut busy = call(app);
        busy["busy"] = json!(true);
        rig.run_home(&home, "darwin", &args(busy))
            .expect("answered");
        untouched(&rig);
        assert_eq!(
            rig.run_home(&home, "linux", &args(call(app))),
            Err(NOT_MACOS.to_string())
        );
        untouched(&rig);
        // A context naming another app's bottle, its steamapps being the right one.
        let mut other = MFake::good_context("850031");
        other["steamappsDir"] = rig
            .m
            .context_answer
            .lock()
            .unwrap()
            .clone()
            .expect("a context")["steamappsDir"]
            .clone();
        *rig.m.context_answer.lock().unwrap() = Some(other);
        let out = rig
            .run_home(&home, "darwin", &args(call(app)))
            .expect("answered");
        assert_eq!(out["outcome"], "error");
        untouched(&rig);
        // An installed-depots reply the op cannot read.
        *rig.m.context_answer.lock().unwrap() = None;
        rig.arrange(app, &home, "Game");
        *rig.m.installed_answer.lock().unwrap() = None;
        let out = rig
            .run_home(&home, "darwin", &args(call(app)))
            .expect("answered");
        assert_eq!(out["error"], "The install manifest could not be read");
        untouched(&rig);
    }
}
