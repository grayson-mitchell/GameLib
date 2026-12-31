//! The helper spawn with its stderr and stdout relay and line handling (`helperSpawn.ts` twin, D-02, D-51-01).
//!
//! [`ensure_spawned`] starts a helper for an appId when, and only when, no live one exists for that SAME appId
//! (D-51-01: a live entry is reused whatever its identity-only flag, so an already-live identity-only fallback
//! is never respawned just to retry full mode). Two appIds get two entries and two state dirs, with no lock
//! between them (D-51-03). The child itself is started by the [`HelperSpawner`] port: the production one runs it
//! through `gamelib-proc` (`prod::ProcHelperSpawner`), so this module never starts a process.
//!
//! The per-appId state dir keeps two helpers from racing on one `steam_appid.txt`: `<state_root>/<appId>`, and
//! `<state_root>/<appId>/identity` for the 480 fallback (D-51-04), created `0700`. The appId is digits only
//! before any path is built (T-96-09), and the helper binary is `HelperCtx.helper_path`, which only the shell
//! fills (T-96-08).
//!
//! Each helper line is relayed as `bridge helper [<appId>]: <line>` (stdout at INFO, stderr at WARN), because the
//! D-02 census reads `gamelib.log`. The stderr lines also feed three parsers against the id THIS spawn was
//! started with (`480` for identity-only): LISTEN sets the entry's port, READY its init outcome, and an INIT
//! failure its err text. They write to the spawn's own entry (the own-stream rule), never one looked up by
//! appId. A trailing unterminated line is flushed when the child is gone.
//!
//! Secret hygiene (T-28-04): the per-spawn secret rides the env only, and no log line names it, a path or the
//! pinned dylib (a deliberate delta from `helperSpawn.ts`, which logged both paths). Errors are fixed words.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::cloud_sync::CloudVerdict;
use super::lines::{
    parse_init_failed, parse_listen, parse_ready, relay_line, LineRelay, Pipe, RelayLevel,
};
use super::ports::{HelperCtx, HelperExit, SpawnRequest};
use super::protocol::BRIDGE_SECRET_ENV;
use super::registry::{Entry, StopStamp};
use super::secret::new_secret;

/// The label the helper child carries in the process table and the logs.
const HELPER_LABEL: &str = "steam-bridge-helper";

/// The appId the identity-only fallback is started with (D-51-04).
const IDENTITY_APP_ID: &str = "480";

/// Why a helper was not spawned. Every one is a fixed word (T-28-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnError {
    /// The appId is not digits only.
    BadAppId,
    /// This build has no helper binary: no path (`HelperCtx.helper_path` is `None`), or no file at the path when a
    /// spawn is tried.
    HelperMissing,
    /// The per-appId state dir could not be created.
    StateDir,
    /// The OS RNG failed, so no secret could be made.
    NoRng,
    /// The crate-owned runtime could not be built.
    NoRuntime,
    /// The spawner refused.
    SpawnFailed,
    /// A stop of this appId (or of every helper) happened after the ensure that asked for this spawn began (WR-03):
    /// nothing was spawned or registered. Only [`ensure_spawned_for`] answers it.
    Stopped,
}

impl SpawnError {
    /// The fixed error word.
    pub fn word(self) -> &'static str {
        match self {
            SpawnError::BadAppId => "helper:bad-app-id",
            SpawnError::HelperMissing => "helper:helper-missing",
            SpawnError::StateDir => "helper:state-dir",
            SpawnError::NoRng => "helper:no-rng",
            SpawnError::NoRuntime => "helper:no-runtime",
            SpawnError::SpawnFailed => "helper:spawn-failed",
            SpawnError::Stopped => "helper:stopped",
        }
    }
}

/// `true` for a non-empty run of ASCII digits: the only appId that may become a directory name.
pub fn is_valid_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The helper's argv: `--appid <id> --port 0`, or for the identity-only fallback `--appid 480 --port 0
/// --identity-only --report-appid <id>`, then `--cloud ready` when `cloud_ready` (never for the fallback: the
/// helper serves cloud calls only with it, 261230-vn4 D-04), then `--steam-api-dylib <path>` when a non-empty pin
/// is given.
pub fn spawn_argv(
    app_id: &str,
    identity_only: bool,
    cloud_ready: bool,
    steam_api_dylib: Option<&Path>,
) -> Vec<String> {
    let mut argv: Vec<String> = if identity_only {
        [
            "--appid",
            IDENTITY_APP_ID,
            "--port",
            "0",
            "--identity-only",
            "--report-appid",
            app_id,
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    } else {
        ["--appid", app_id, "--port", "0"]
            .into_iter()
            .map(str::to_string)
            .collect()
    };
    if cloud_ready && !identity_only {
        argv.push("--cloud".to_string());
        argv.push("ready".to_string());
    }
    if let Some(pin) = steam_api_dylib.filter(|p| !p.as_os_str().is_empty()) {
        argv.push("--steam-api-dylib".to_string());
        argv.push(pin.to_string_lossy().into_owned());
    }
    argv
}

/// The helper's working directory: `<state_root>/<appId>`, or `<state_root>/<appId>/identity` for the fallback,
/// so its `steam_appid.txt` (always `480`) never collides with a full-mode helper's for the same appId. The
/// appId must already be checked by [`is_valid_app_id`].
pub fn state_dir_for(state_root: &Path, app_id: &str, identity_only: bool) -> PathBuf {
    let dir = state_root.join(app_id);
    if identity_only {
        dir.join("identity")
    } else {
        dir
    }
}

/// Creates `dir` and any missing parents, mode `0700` on unix.
fn create_state_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)
    }
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What one spawn does with the text its child writes: reassembles lines per pipe, relays each one, and feeds
/// the stderr ones to the three parsers, all against this spawn's own entry.
struct LineHandler {
    app_id: String,
    expected_app_id: String,
    entry: Arc<Entry>,
    stdout: LineRelay,
    stderr: LineRelay,
}

impl LineHandler {
    fn chunk(&mut self, pipe: Pipe, text: &str) {
        let lines = match pipe {
            Pipe::Stdout => self.stdout.push(text),
            Pipe::Stderr => self.stderr.push(text),
        };
        for line in lines {
            self.line(pipe, &line);
        }
    }

    /// Emits the carried partial line of each pipe, as the TS does when stdio closes.
    fn flush(&mut self) {
        if let Some(rest) = self.stdout.flush() {
            self.line(Pipe::Stdout, &rest);
        }
        if let Some(rest) = self.stderr.flush() {
            self.line(Pipe::Stderr, &rest);
        }
    }

    fn line(&self, pipe: Pipe, line: &str) {
        if let Some((level, text)) = relay_line(&self.app_id, pipe, line) {
            match level {
                RelayLevel::Info => log::info!("{text}"),
                RelayLevel::Warn => log::warn!("{text}"),
            }
        }
        if pipe == Pipe::Stderr {
            self.stderr_line(line);
        }
    }

    /// The three stderr parsers, in the order `handleStderrLine` runs them. A line counts only for the id this
    /// spawn was started with, and only on this spawn's own entry.
    fn stderr_line(&self, line: &str) {
        if let Some(port) = parse_listen(line, &self.expected_app_id) {
            self.entry.set_port(port);
        }
        if let Some(text) = parse_init_failed(line, &self.expected_app_id) {
            self.entry.set_init_error(text);
        }
        if let Some(outcome) = parse_ready(line, &self.expected_app_id) {
            self.entry.set_init_outcome(outcome);
        }
    }
}

fn shown(n: Option<i32>) -> String {
    n.map_or_else(|| "null".to_string(), |n| n.to_string())
}

/// Spawns a helper for `app_id` unless a live one exists for that same appId, and answers its entry.
///
/// The appId is checked first, before any path or spawn. A live entry is returned as it is. Otherwise the
/// entry is built (state dir, secret), inserted in one critical section, and only then handed to the spawner,
/// so the registry lock is never held across the spawn. A spawner that refuses leaves no entry behind.
pub fn ensure_spawned(
    ctx: &HelperCtx,
    app_id: &str,
    identity_only: bool,
    steam_api_dylib: Option<&Path>,
) -> Result<Arc<Entry>, SpawnError> {
    let cloud = CloudVerdict::NOT_ASKED;
    ensure_spawned_for(ctx, app_id, identity_only, steam_api_dylib, None, cloud)
}

/// [`ensure_spawned`] for an ensure that holds the [`StopStamp`] it started under (WR-03). The stamp is checked
/// before anything is built, again inside the registry's insert (the same critical section that inserts, so a stop
/// cannot slip between the check and the entry), and once more just before the spawner is handed the request. A
/// stamp a stop has moved past answers [`SpawnError::Stopped`] with nothing spawned and nothing left registered.
/// `None` is an ensure with no stamp (the plain [`ensure_spawned`]).
///
/// `cloud` is what the Steam Cloud download said for this play session (261230-vn4): a new spawn gets `--cloud
/// ready` only when it is [`CloudVerdict::Ready`], and keeps the verdict on its entry. The identity-only fallback
/// is never ready. A live entry is answered as it is, with the verdict it was spawned with (D-05).
pub fn ensure_spawned_for(
    ctx: &HelperCtx,
    app_id: &str,
    identity_only: bool,
    steam_api_dylib: Option<&Path>,
    stamp: Option<StopStamp>,
    cloud: CloudVerdict,
) -> Result<Arc<Entry>, SpawnError> {
    if !is_valid_app_id(app_id) {
        return Err(SpawnError::BadAppId);
    }
    if stamp.is_some_and(|stamp| !ctx.registry.is_current(app_id, stamp)) {
        return Err(SpawnError::Stopped);
    }
    if let Some(live) = ctx.registry.get(app_id) {
        return Ok(live);
    }
    let Some(helper_path) = ctx.helper_path.clone() else {
        return Err(SpawnError::HelperMissing);
    };

    let cwd = state_dir_for(&ctx.state_root, app_id, identity_only);
    if create_state_dir(&cwd).is_err() {
        return Err(SpawnError::StateDir);
    }
    let secret = new_secret().map_err(|_| SpawnError::NoRng)?;
    let env = vec![(BRIDGE_SECRET_ENV.to_string(), secret.as_str().to_string())];
    let cloud = if identity_only {
        cloud.identity_only()
    } else {
        cloud
    };
    let argv = spawn_argv(app_id, identity_only, cloud.is_ready(), steam_api_dylib);
    let pinned = steam_api_dylib.is_some_and(|p| !p.as_os_str().is_empty());
    let dylib_note = if pinned {
        "pinned libsteam_api"
    } else {
        "Steam client libsteam_api"
    };

    let make = || Arc::new(Entry::new(app_id, identity_only, secret).with_cloud(cloud));
    let (entry, made) = match stamp {
        Some(stamp) => ctx
            .registry
            .insert_if_absent_at(app_id, stamp, make)
            .map_err(|_| SpawnError::Stopped)?,
        None => ctx.registry.insert_if_absent(app_id, make),
    };
    if !made {
        // Another caller inserted this appId's entry between the check above and now.
        return Ok(entry);
    }

    if identity_only {
        log::info!(
            "ensureHelperSpawned: spawning an identity-only (480) fallback bridge helper for appId {app_id} with the {dylib_note} (D-51-04)"
        );
    } else {
        log::info!(
            "ensureHelperSpawned: spawning a bridge helper for appId {app_id} with the {dylib_note} (D-51-01)"
        );
    }

    // D-51-04: the helper's own LISTEN line echoes the `--appid` it was given: 480 for the fallback.
    let handler = Arc::new(Mutex::new(LineHandler {
        app_id: app_id.to_string(),
        expected_app_id: if identity_only {
            IDENTITY_APP_ID.to_string()
        } else {
            app_id.to_string()
        },
        entry: entry.clone(),
        stdout: LineRelay::new(),
        stderr: LineRelay::new(),
    }));

    let on_line = {
        let handler = handler.clone();
        Box::new(move |pipe: Pipe, text: &str| locked(&handler).chunk(pipe, text))
    };
    let on_exit = {
        let (registry, entry, app_id) = (ctx.registry.clone(), entry.clone(), app_id.to_string());
        Box::new(move |exit: HelperExit| {
            locked(&handler).flush();
            entry.mark_exited();
            log::warn!(
                "bridge helper [{app_id}] exited (code={} signal={}) -- a future ensureBridgeHelperReady() call will respawn it",
                shown(exit.code),
                shown(exit.signal)
            );
            registry.remove_if_same(&app_id, &entry);
        })
    };

    // A stop that landed between the insert and here has already removed the entry and fired its token: spawn
    // nothing for a helper that is already stopped.
    if entry.stop.is_cancelled() {
        ctx.registry.remove_if_same(app_id, &entry);
        return Err(SpawnError::Stopped);
    }

    let request = SpawnRequest {
        program: helper_path,
        argv,
        cwd,
        env,
        label: HELPER_LABEL,
    };
    if let Err(reason) = ctx
        .spawner
        .spawn(request, on_line, on_exit, entry.stop.clone())
    {
        ctx.registry.remove_if_same(app_id, &entry);
        log::warn!("ensureHelperSpawned: the spawn for appId {app_id} failed: {reason}");
        let named = [SpawnError::NoRuntime, SpawnError::HelperMissing];
        return Err(named
            .into_iter()
            .find(|error| error.word() == reason)
            .unwrap_or(SpawnError::SpawnFailed));
    }
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helper::cloud_sync::{CloudOff, HasCloud};
    use crate::helper::lines::InitOutcome;
    use crate::helper::test_ports::{helper_ctx, ScriptedSpawner};

    const SECRET_HEX: usize = 64;

    fn ctx_over(spawner: &Arc<ScriptedSpawner>) -> (HelperCtx, tempfile::TempDir) {
        let root = tempfile::tempdir().expect("temp state root");
        (helper_ctx(spawner.clone(), root.path()), root)
    }

    #[test]
    fn the_first_call_spawns_with_the_full_mode_request_and_a_second_reuses_it() {
        let spawner = ScriptedSpawner::new();
        let (ctx, root) = ctx_over(&spawner);
        let first = ensure_spawned(&ctx, "206060", false, None).expect("spawns");
        let requests = spawner.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].argv, ["--appid", "206060", "--port", "0"]);
        assert_eq!(requests[0].cwd, root.path().join("206060"));
        assert_eq!(requests[0].env.len(), 1);
        assert_eq!(requests[0].env[0].0, BRIDGE_SECRET_ENV);
        let secret = &requests[0].env[0].1;
        assert_eq!(secret.len(), SECRET_HEX);
        assert!(secret
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        assert_eq!(secret, first.secret());
        assert_eq!(requests[0].label, "steam-bridge-helper");

        let second = ensure_spawned(&ctx, "206060", false, None).expect("reuses");
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(
            spawner.requests().len(),
            1,
            "nothing spawned the second time"
        );
    }

    #[test]
    fn a_live_entry_is_reused_whatever_the_identity_only_flag() {
        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        let live = ensure_spawned(&ctx, "206060", true, None).expect("spawns");
        let again = ensure_spawned(&ctx, "206060", false, None).expect("reuses");
        assert!(Arc::ptr_eq(&live, &again));
        assert!(again.identity_only);
        assert_eq!(spawner.requests().len(), 1);
    }

    #[test]
    fn identity_only_uses_the_480_argv_and_its_own_state_dir() {
        let spawner = ScriptedSpawner::new();
        let (ctx, root) = ctx_over(&spawner);
        ensure_spawned(&ctx, "206060", true, None).expect("spawns");
        let req = &spawner.requests()[0];
        assert_eq!(
            req.argv,
            [
                "--appid",
                "480",
                "--port",
                "0",
                "--identity-only",
                "--report-appid",
                "206060"
            ]
        );
        assert_eq!(req.cwd, root.path().join("206060").join("identity"));
    }

    #[test]
    fn a_pinned_dylib_is_appended_and_an_empty_pin_is_not() {
        let pin = Path::new("/pinned/libsteam_api.dylib");
        assert_eq!(
            spawn_argv("7", false, false, Some(pin)),
            [
                "--appid",
                "7",
                "--port",
                "0",
                "--steam-api-dylib",
                "/pinned/libsteam_api.dylib"
            ]
        );
        assert_eq!(
            spawn_argv("7", false, false, Some(Path::new(""))),
            ["--appid", "7", "--port", "0"]
        );
        assert_eq!(
            spawn_argv("7", true, false, Some(pin))
                .last()
                .map(String::as_str),
            Some("/pinned/libsteam_api.dylib")
        );
        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        ensure_spawned(&ctx, "7", false, Some(pin)).expect("spawns");
        assert_eq!(spawner.requests()[0].argv.len(), 6);
    }

    #[test]
    fn only_a_ready_verdict_on_a_full_spawn_adds_the_cloud_argument() {
        let ready = CloudVerdict::Ready {
            has_cloud: HasCloud::Yes,
        };
        assert_eq!(
            spawn_argv("7", false, true, Some(Path::new("/pin"))),
            [
                "--appid",
                "7",
                "--port",
                "0",
                "--cloud",
                "ready",
                "--steam-api-dylib",
                "/pin"
            ]
        );
        assert!(!spawn_argv("7", true, true, None).contains(&"--cloud".to_string()));

        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        let full = ensure_spawned_for(&ctx, "7", false, None, None, ready).expect("spawns");
        assert_eq!(full.cloud, ready);
        // A reused entry keeps its own verdict, whatever the caller brings (D-05).
        let off = CloudVerdict::off(CloudOff::Conflict);
        let again = ensure_spawned_for(&ctx, "7", false, None, None, off).expect("reuses");
        assert_eq!(again.cloud, ready);
        let fallback = ensure_spawned_for(&ctx, "8", true, None, None, ready).expect("spawns");
        assert!(!fallback.cloud.is_ready());
        let requests = spawner.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(
            requests[0].argv,
            ["--appid", "7", "--port", "0", "--cloud", "ready"]
        );
        assert!(!requests[1].argv.contains(&"--cloud".to_string()));
    }

    #[test]
    fn a_listen_line_for_this_spawns_id_sets_the_port_and_another_does_not() {
        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        let entry = ensure_spawned(&ctx, "206060", false, None).expect("spawns");
        spawner.deliver(
            0,
            Pipe::Stderr,
            "[ts] LISTEN 127.0.0.1:40000 appid=480 mode=full\n",
        );
        assert_eq!(
            entry.snapshot().port,
            None,
            "a line naming 480 is not this spawn's"
        );
        spawner.deliver(
            0,
            Pipe::Stderr,
            "[ts] LISTEN 127.0.0.1:50001 appid=206060 mode=full\n",
        );
        assert_eq!(entry.snapshot().port, Some(50001));
        assert_eq!(ctx.registry.connection("206060").map(|c| c.0), Some(50001));
    }

    #[test]
    fn an_identity_only_spawn_expects_480_in_its_lines() {
        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        let entry = ensure_spawned(&ctx, "206060", true, None).expect("spawns");
        spawner.deliver(
            0,
            Pipe::Stderr,
            "[ts] LISTEN 127.0.0.1:50001 appid=206060\n",
        );
        assert_eq!(entry.snapshot().port, None);
        spawner.deliver(0, Pipe::Stderr, "[ts] LISTEN 127.0.0.1:50002 appid=480\n");
        spawner.deliver(0, Pipe::Stderr, "[ts] READY  init=ok appid=480\n");
        let s = entry.snapshot();
        assert_eq!(s.port, Some(50002));
        assert_eq!(s.init_outcome, Some(InitOutcome::Ok));
    }

    #[test]
    fn a_line_split_across_chunks_is_reassembled_and_stdout_does_not_feed_the_parsers() {
        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        let entry = ensure_spawned(&ctx, "9", false, None).expect("spawns");
        spawner.deliver(0, Pipe::Stderr, "[ts] LISTEN 127.0.0.1:600");
        assert_eq!(
            entry.snapshot().port,
            None,
            "an unterminated line is carried"
        );
        spawner.deliver(0, Pipe::Stderr, "01 appid=9\n");
        assert_eq!(entry.snapshot().port, Some(60001));
        spawner.deliver(0, Pipe::Stdout, "[ts] LISTEN 127.0.0.1:60002 appid=9\n");
        assert_eq!(
            entry.snapshot().port,
            Some(60001),
            "stdout is relayed, never parsed"
        );
    }

    #[test]
    fn a_trailing_init_line_flushes_on_exit_onto_the_own_entry_even_after_it_left_the_map() {
        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        let entry = ensure_spawned(&ctx, "206060", false, None).expect("spawns");
        // No trailing newline: the line is carried until the child is gone.
        spawner.deliver(
            0,
            Pipe::Stderr,
            "[ts] INIT   InitFlat failed r=1 err=ConnectToGlobalUser failed appid=206060 (is Steam running + signed in?) -- serving",
        );
        assert_eq!(entry.snapshot().init_error, None);
        // The entry is stopped (left the map) before the exit callback runs, as a stop then exit would.
        assert!(ctx.registry.stop("206060"));
        spawner.exit(
            0,
            HelperExit {
                code: Some(1),
                signal: None,
            },
        );
        assert_eq!(
            entry.snapshot().init_error.as_deref(),
            Some("ConnectToGlobalUser failed")
        );
        assert!(entry.snapshot().exited);
    }

    #[test]
    fn a_spawn_under_a_stamp_a_stop_has_overtaken_spawns_and_registers_nothing() {
        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        let stamp = ctx.registry.stamp("42");
        // A current stamp spawns as ever.
        let live = ensure_spawned_for(
            &ctx,
            "42",
            false,
            None,
            Some(stamp),
            CloudVerdict::NOT_ASKED,
        )
        .expect("current");
        assert_eq!(spawner.requests().len(), 1);
        // The stop lands; the same stamp is now stale.
        assert!(ctx.registry.stop("42"));
        assert!(live.stop.is_cancelled());
        let stale = ensure_spawned_for(
            &ctx,
            "42",
            false,
            None,
            Some(stamp),
            CloudVerdict::NOT_ASKED,
        );
        assert_eq!(stale.err(), Some(SpawnError::Stopped));
        assert_eq!(spawner.requests().len(), 1, "no second spawn");
        assert!(!ctx.registry.has_live(), "and nothing registered");
        // A Stop with nothing registered does the same to a stamp taken after the first stop.
        let stamp = ctx.registry.stamp("42");
        assert!(!ctx.registry.stop("42"));
        assert_eq!(
            ensure_spawned_for(
                &ctx,
                "42",
                false,
                None,
                Some(stamp),
                CloudVerdict::NOT_ASKED
            )
            .err(),
            Some(SpawnError::Stopped)
        );
        assert_eq!(spawner.requests().len(), 1);
        assert!(!ctx.registry.has_live());
        // The plain call has no stamp and is never stale.
        ensure_spawned(&ctx, "42", false, None).expect("an unstamped spawn");
        assert_eq!(spawner.requests().len(), 2);
    }

    #[test]
    fn an_exit_removes_its_own_entry_and_leaves_a_newer_one() {
        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        let first = ensure_spawned(&ctx, "5", false, None).expect("spawns");
        spawner.exit(
            0,
            HelperExit {
                code: Some(0),
                signal: None,
            },
        );
        assert!(ctx.registry.get("5").is_none());
        assert!(!ctx.registry.has_live());

        let second = ensure_spawned(&ctx, "5", false, None).expect("respawns");
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(spawner.requests().len(), 2);
        // The first child's callbacks fire again late (a double exit): the newer entry stays.
        let late = ctx.registry.remove_if_same("5", &first);
        assert!(!late);
        assert!(Arc::ptr_eq(&ctx.registry.get("5").expect("kept"), &second));
    }

    #[test]
    fn stop_cancels_the_entrys_token_and_unknown_app_ids_do_nothing() {
        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        let entry = ensure_spawned(&ctx, "206060", false, None).expect("spawns");
        assert!(ctx.registry.has_live());
        assert!(!ctx.registry.stop("1"));
        assert!(!entry.stop.is_cancelled());
        assert!(ctx.registry.stop("206060"));
        assert!(entry.stop.is_cancelled());
        assert!(!ctx.registry.has_live());
        assert!(
            spawner.stop_tokens()[0].is_cancelled(),
            "the spawner holds the same token"
        );
    }

    #[test]
    fn two_app_ids_run_at_once_with_their_own_state_dirs() {
        let spawner = ScriptedSpawner::new();
        let (ctx, root) = ctx_over(&spawner);
        let a = ensure_spawned(&ctx, "1000", false, None).expect("a");
        let b = ensure_spawned(&ctx, "2000", false, None).expect("b");
        assert!(!Arc::ptr_eq(&a, &b));
        assert_ne!(a.secret(), b.secret());
        let requests = spawner.requests();
        assert_eq!(requests[0].cwd, root.path().join("1000"));
        assert_eq!(requests[1].cwd, root.path().join("2000"));
    }

    #[test]
    fn a_bad_app_id_is_refused_before_any_path_or_spawn() {
        let spawner = ScriptedSpawner::new();
        let (ctx, root) = ctx_over(&spawner);
        for bad in ["20a", "", "../x", "1/2", "12 ", "\u{0664}"] {
            let err = ensure_spawned(&ctx, bad, false, None)
                .err()
                .expect("refused");
            assert_eq!(err, SpawnError::BadAppId);
            assert_eq!(err.word(), "helper:bad-app-id");
        }
        assert!(spawner.requests().is_empty());
        assert_eq!(
            std::fs::read_dir(root.path()).unwrap().count(),
            0,
            "no dir was made"
        );
    }

    #[test]
    fn a_missing_helper_inserts_nothing() {
        let spawner = ScriptedSpawner::new();
        let (mut ctx, root) = ctx_over(&spawner);
        ctx.helper_path = None;
        let err = ensure_spawned(&ctx, "206060", false, None)
            .err()
            .expect("refused");
        assert_eq!(err.word(), "helper:helper-missing");
        assert!(!ctx.registry.has_live());
        assert!(spawner.requests().is_empty());
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_refusing_spawner_removes_the_entry_and_answers_spawn_failed() {
        let spawner = ScriptedSpawner::refusing("helper:test");
        let (ctx, _root) = ctx_over(&spawner);
        let err = ensure_spawned(&ctx, "206060", false, None)
            .err()
            .expect("refused");
        assert_eq!(err.word(), "helper:spawn-failed");
        assert!(!ctx.registry.has_live());

        let spawner = ScriptedSpawner::refusing("helper:no-runtime");
        let (ctx, _root) = ctx_over(&spawner);
        let err = ensure_spawned(&ctx, "206060", false, None)
            .err()
            .expect("refused");
        assert_eq!(err.word(), "helper:no-runtime");
        assert!(!ctx.registry.has_live());

        // 96 IN-08: the production spawner's answer for a helper file that is not there.
        let spawner = ScriptedSpawner::refusing("helper:helper-missing");
        let (ctx, _root) = ctx_over(&spawner);
        let err = ensure_spawned(&ctx, "206060", false, None)
            .err()
            .expect("refused");
        assert_eq!(err, SpawnError::HelperMissing);
        assert!(!ctx.registry.has_live());
    }

    #[cfg(unix)]
    #[test]
    fn the_state_dir_is_created_0700() {
        use std::os::unix::fs::PermissionsExt;
        let spawner = ScriptedSpawner::new();
        let (ctx, root) = ctx_over(&spawner);
        ensure_spawned(&ctx, "206060", true, None).expect("spawns");
        for dir in [
            root.path().join("206060"),
            root.path().join("206060").join("identity"),
        ] {
            let mode = std::fs::metadata(&dir)
                .expect("dir exists")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o700, "{}", dir.display());
        }
    }

    #[test]
    fn each_line_is_relayed_with_the_census_prefix_and_the_exit_line_is_the_ts_text() {
        use crate::helper::test_ports::{capture_logs, captured_containing};
        use log::Level;
        capture_logs();
        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        ensure_spawned(&ctx, "777001", false, None).expect("spawns");
        spawner.deliver(0, Pipe::Stdout, "  hello from stdout  \n\n");
        spawner.deliver(0, Pipe::Stderr, "[ts] HELLO  shim attached\nsecond");
        spawner.exit(
            0,
            HelperExit {
                code: None,
                signal: Some(15),
            },
        );

        let secret = spawner.requests()[0].env[0].1.clone();
        let lines = captured_containing("777001");
        let has = |level: Level, text: &str| lines.iter().any(|(l, t)| *l == level && t == text);
        assert!(has(
            Level::Info,
            "ensureHelperSpawned: spawning a bridge helper for appId 777001 with the Steam client libsteam_api (D-51-01)"
        ));
        assert!(has(
            Level::Info,
            "bridge helper [777001]: hello from stdout"
        ));
        assert!(has(
            Level::Warn,
            "bridge helper [777001]: [ts] HELLO  shim attached"
        ));
        assert!(
            has(Level::Warn, "bridge helper [777001]: second"),
            "the trailing unterminated line is flushed when the run ends"
        );
        assert!(has(
            Level::Warn,
            "bridge helper [777001] exited (code=null signal=15) -- a future ensureBridgeHelperReady() call will respawn it"
        ));
        assert_eq!(
            lines
                .iter()
                .filter(|(_, t)| t.contains("bridge helper [777001]: "))
                .count(),
            3,
            "an empty line relays nothing"
        );
        assert!(
            lines
                .iter()
                .all(|(_, t)| !t.contains(HELPER_PATH_TEXT) && !t.contains(&secret)),
            "no log line names the helper path or the secret (T-28-04)"
        );
    }

    #[test]
    fn stopping_logs_the_ts_stop_text() {
        use crate::helper::test_ports::{capture_logs, captured_containing};
        capture_logs();
        let spawner = ScriptedSpawner::new();
        let (ctx, _root) = ctx_over(&spawner);
        ensure_spawned(&ctx, "777002", false, None).expect("spawns");
        assert!(ctx.registry.stop("777002"));
        assert!(captured_containing("777002").iter().any(|(_, t)| {
            t == "stopBridgeHelper: terminating the bridge helper for appId 777002"
        }));
    }

    #[test]
    fn the_app_id_rule_is_digits_only() {
        assert!(is_valid_app_id("206060"));
        assert!(!is_valid_app_id("20a"));
        assert_eq!(shown(None), "null");
        assert_eq!(shown(Some(3)), "3");
    }

    const HELPER_PATH_TEXT: &str = "bridge_helper";
}
