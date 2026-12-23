//! The write side of the clone core: one [`ensure_runner`] for both policies (`runnerClone.ts` and the build half of
//! `overlayRunnerClone.ts`, Phase 97.1-05, D-07).
//!
//! A runner is an APFS clone of the installed CrossOver's inner `Contents/SharedSupport/CrossOver`, built under GameLib's
//! own runners root and modified only there. The installed CrossOver is read and never written (D-07, T-97.1-14): the
//! `cp` source is its one appearance in any argv, and every other path is inside the partial directory the clone is built
//! in, which is renamed into place only after every check passed (T-97.1-15). A path inside the partial can still lead out
//! of it through a link, so two checks enforce that claim (WR-05): the clone's root must be a real directory before
//! anything in it is changed (`cp` copies a linked source as a link), and the fallback copy runs only when nothing is left
//! of the first one (`cp -R -p` follows a link at its destination). A linked parent folder of the installed CrossOver is
//! allowed: `cp` resolves it.
//!
//! The order of [`ensure_runner`], as the TypeScript's `runFront` ran it:
//!
//! 1. a cached runner that [`verify_runner`] accepts is the answer (`source: cache`, no `cp`);
//! 2. one that does not is removed (a refusal naming "in use" when a process runs from it), then built;
//! 3. a build is a partial directory, the clone ([`clone_crossover_tree`]: `cp -c -R`, then `cp -R -p`), the clone checks
//!    (the `bin` link, the executables, and for the DRM policy the cloned ntdll's hash and the pinned `wine.inf` mtime),
//!    the DRM policy's ntdll patch and builtins, the loader re-sign, the `bin/wineloader` re-sign, the xattr scrub, the
//!    marker (`create_new`, 0600) and the rename;
//! 4. the fresh runner is verified, then the stale runners and partials are pruned ([`prune_stale`]).
//!
//! Where the two policies differ is [`Policy`]'s table and nothing else: the checks and steps above that only the DRM
//! policy runs are the ones [`Policy::patches_ntdll`] and [`Policy::installs_builtins`] name, and the wording of a refusal
//! is the TypeScript's own for each mode (`runner-clone` / `runner-patch` for DRM, `clone` / `resign` for the overlay).
//!
//! **Single flight.** Two concurrent calls for one runner directory share one build ([`RunnerFlights::share`]).
//!
//! **Quit.** Every tool call races [`CloneCtx::token`]. The long `cp` is cancelled through its cancel id
//! (`drm-runner-clone:<build>` or `overlay-runner-clone:<build>`, so the engine ends the child); the call then answers
//! [`CloneOutcome::Cancelled`] within [`CANCEL_GRACE`]. Every removal of more than one file runs on the blocking pool,
//! through the flights' `Removals` (WR-02): a quit does not wait for one that is running, and starts no other. A cancelled
//! build leaves its partial directory where it is: a 1 GB removal does not fit the exit budget, and an [`ensure_runner`]
//! that comes an hour after the partial was last touched prunes it (a sooner one leaves it, since the TypeScript clone
//! shares the directory and the names, WR-01). Nothing is ever renamed into place once the token fired.
//!
//! **Registrant.** The build holds none: the caller that runs the whole step (the DRM setup, the overlay prepare) holds a
//! `gamelib_core::shutdown::global()` registrant for as long as the step is in flight and passes `global().token()` as
//! [`CloneCtx::token`], so exit waits for the step to answer and the answer comes within the exit budget. No removal holds
//! one either: it is safe to cut anywhere, because a half-deleted runner fails its next verify, or is pruned again.
//!
//! **Causes.** A cause is a fixed word or a fixed shape, never a path (T-28-04); where the TypeScript passed Node's
//! `ENOENT: ... '<path>'` text through, the Rust says what could not be read.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use regex::Regex;
use tokio_util::sync::CancellationToken;

use super::detect::CrossoverAllowed;
use super::flights::{Removal, Removals};
use super::fs::{
    basename, dirname, is_abandoned, is_path_in_use, join, ps_listing, remove_inside, safe_remove,
    sha256_file, stat_regular,
};
use super::ntdll_patch::{sha256_hex, NtdllPatchResult};
use super::patch_table::NtdllPatchRow;
use super::ports::{RunToolPort, ToolRun};
use super::sign::scrub_clone_xattrs;
use super::verify::{
    verify_runner, DrmExpect, OverlayExpect, RunnerReady, RunnerSource, VerifyExpect,
    MTIME_PINNED_PATHS, RUNNER_MARKER_FILE,
};
use super::{
    is_crossover_build, CloneCtx, CloneMarker, DrmMarker, OverlayMarker, Policy, RunnerInput,
    DLL_REL, DRM_MARKER_SCHEMA, LOADER_REL, MAX_DLL_BYTES, MAX_NTDLL_BYTES, MAX_SO_BYTES,
    NTDLL_REL, OVERLAY_MARKER_SCHEMA, RUNNER_TIMEOUTS, SO_REL, TOOL_CODESIGN, TOOL_CP,
    WINELOADER_REL,
};
use crate::head::notices::normalise_cause;

/// `CLONE_ARGV_PRIMARY`: an APFS clone (`clonefile`), instant on one volume.
pub const CLONE_ARGV_PRIMARY: [&str; 2] = ["-c", "-R"];

/// `CLONE_ARGV_FALLBACK`: a plain copy that keeps modification times, for a volume that cannot clone.
pub const CLONE_ARGV_FALLBACK: [&str; 2] = ["-R", "-p"];

/// What a DRM clone's `cp` is named by, so a quit can cancel it (`abortId` of the TypeScript).
pub const DRM_CLONE_CANCEL: &str = "drm-runner-clone:";

/// What an overlay clone's `cp` is named by.
pub const OVERLAY_CLONE_CANCEL: &str = "overlay-runner-clone:";

/// How long a cancelled `cp` is given to end before the call answers `Cancelled` anyway. The exit's child grace
/// (1.5 s) kills what is left.
pub const CANCEL_GRACE: Duration = Duration::from_millis(500);

/// What the `bin` link of a clone must point at.
const BIN_LINK_TARGET: &str = "CrossOver-Hosted Application";

/// How a runner clone was made (`cloneMethod` of the marker).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloneMethod {
    /// `cp -c -R`.
    CpC,
    /// `cp -R -p`, after `cp -c -R` failed.
    CpR,
}

impl CloneMethod {
    /// The marker's text.
    pub fn as_str(self) -> &'static str {
        match self {
            CloneMethod::CpC => "cp -c",
            CloneMethod::CpR => "cp -R",
        }
    }
}

/// What [`ensure_runner`] answered. The ready arm is the one that is read; an answer is made once per runner, so its size
/// costs nothing and the shape stays the plain `Ready(RunnerReady)` the launch code matches on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum CloneOutcome {
    /// A runner the launch can use: from the cache or built now.
    Ready(RunnerReady),
    /// The runner could not be made: the step word (`runner-clone` or `runner-patch` for the DRM policy, `clone` or
    /// `resign` for the overlay) and a normalised cause.
    Failed { step: &'static str, cause: String },
    /// GameLib is quitting: the running clone was cancelled and nothing was renamed into place.
    Cancelled,
}

/// What a clone of the tree went wrong with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeFailure {
    /// `cp` failed, timed out or was aborted, with the TypeScript's cause.
    Failed(String),
    /// The quit token fired.
    Cancelled,
}

/// Which of the two step words a failure is under: the clone itself, and everything done to the clone after it
/// (`runner-patch` for the DRM policy; for the overlay only the loader re-sign, `resign`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Clone,
    Patch,
}

fn step_word(policy: Policy, stage: Stage) -> &'static str {
    match (policy, stage) {
        (Policy::Drm, Stage::Clone) => "runner-clone",
        (Policy::Drm, Stage::Patch) => "runner-patch",
        (Policy::Overlay, Stage::Clone) => "clone",
        (Policy::Overlay, Stage::Patch) => "resign",
    }
}

/// A build that did not finish.
enum Fail {
    Step(Stage, String),
    Cancelled,
}

fn clone_fail<T>(cause: impl Into<String>) -> Result<T, Fail> {
    Err(Fail::Step(Stage::Clone, cause.into()))
}

fn patch_fail<T>(cause: impl Into<String>) -> Result<T, Fail> {
    Err(Fail::Step(Stage::Patch, cause.into()))
}

fn failed(policy: Policy, stage: Stage, cause: &str) -> CloneOutcome {
    CloneOutcome::Failed {
        step: step_word(policy, stage),
        cause: normalise_cause(cause),
    }
}

/// What a finished build says about itself.
struct Built {
    clone_method: CloneMethod,
    provenance_remaining: bool,
    wineloader_resigned: bool,
}

/// A tool port that gives up a tool run when the quit token fires: the run ends as an aborted [`ToolRun`], and the caller
/// finds the token cancelled. The long `cp` is not run through this: it is cancelled by its id ([`clone_crossover_tree`]).
struct Raced<'a> {
    inner: &'a dyn RunToolPort,
    token: &'a CancellationToken,
}

impl RunToolPort for Raced<'_> {
    fn run(
        &self,
        tool: &str,
        args: Vec<String>,
        timeout_ms: u64,
        cancel_id: Option<String>,
    ) -> gamelib_core::process::BoxFuture<ToolRun> {
        let run = self.inner.run(tool, args, timeout_ms, cancel_id);
        let token = self.token.clone();
        Box::pin(async move {
            tokio::select! {
                biased;
                () = token.cancelled() => ToolRun { aborted: true, ..ToolRun::default() },
                done = run => done,
            }
        })
    }

    fn cancel(&self, cancel_id: &str) {
        self.inner.cancel(cancel_id);
    }
}

/// `mkdtemp`'s six random characters.
pub fn random_partial_suffix() -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut bytes = [0_u8; 6];
    if getrandom::getrandom(&mut bytes).is_err() {
        // No OS randomness: the clock still gives names that differ between calls.
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = nanos.to_le_bytes()[i % 4].wrapping_add(i as u8);
        }
    }
    bytes
        .iter()
        .map(|b| char::from(ALPHABET[usize::from(*b) % ALPHABET.len()]))
        .collect()
}

/// Milliseconds since the epoch on the system clock (the production [`CloneCtx::clock`]).
pub fn system_clock_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// `new Date(ms).toISOString()`: `2026-11-29T12:00:00.000Z`.
pub fn iso8601_millis(ms: u64) -> String {
    let secs = ms / 1000;
    let millis = ms % 1000;
    let rem = secs % 86_400;
    // Days since 1970-01-01 to a civil date (H. Hinnant's algorithm).
    let z = i64::try_from(secs / 86_400).unwrap_or(0) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn stale_clone_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^crossover-[0-9]{1,4}(\.[0-9]{1,6}){2,4}$")
            .expect("the stale-clone pattern is valid")
    })
}

fn stale_partial_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\.crossover-([0-9.]+)\.partial-[A-Za-z0-9]+$")
            .expect("the stale-partial pattern is valid")
    })
}

fn cancel_id_of(policy: Policy, build: &str) -> String {
    match policy {
        Policy::Drm => format!("{DRM_CLONE_CANCEL}{build}"),
        Policy::Overlay => format!("{OVERLAY_CLONE_CANCEL}{build}"),
    }
}

/// The runner input for `app_folder`: the policy's runners root, or the TypeScript's refusal for an app folder that is
/// empty, not absolute or holds a control character (`invalid runner path`).
#[allow(clippy::result_large_err)]
pub fn runner_input(
    policy: Policy,
    app_folder: &Path,
    crossover: CrossoverAllowed,
    component_dir: Option<std::path::PathBuf>,
) -> Result<RunnerInput, CloneOutcome> {
    match policy.runners_root(app_folder) {
        Some(root) => Ok(RunnerInput {
            crossover,
            component_dir,
            runners_root: root.into(),
        }),
        None => Err(failed(policy, Stage::Clone, invalid_path(policy))),
    }
}

fn invalid_path(policy: Policy) -> &'static str {
    match policy {
        Policy::Drm => "invalid runner path",
        Policy::Overlay => "invalid overlay runner path",
    }
}

// ---------------------------------------------------------------------------------------------
// The entry point
// ---------------------------------------------------------------------------------------------

/// The 'runner' step for either policy (`ensureRunnerClone` and `ensureOverlayRunnerClone`). Never panics and never
/// errors: every failure is a [`CloneOutcome`].
///
/// Concurrent calls for one runner directory share one build ([`RunnerFlights`]); the answer is the same value for each.
pub async fn ensure_runner(
    ctx: &CloneCtx<'_>,
    policy: Policy,
    input: &RunnerInput,
) -> CloneOutcome {
    let build = input.crossover.crossover_build.as_str();
    let root = input.runners_root.to_string_lossy().into_owned();
    if !is_crossover_build(build) {
        return failed(policy, Stage::Clone, invalid_path(policy));
    }
    let runner_dir = join(&root, &format!("crossover-{build}"));
    let key = runner_dir.clone();
    ctx.flights
        .share(&key, move || front(ctx, policy, input, root, runner_dir))
        .await
}

/// The DRM and overlay expectations a verify of the runner is held to.
#[allow(clippy::result_large_err)]
fn expectation(policy: Policy, input: &RunnerInput) -> Result<VerifyExpect, CloneOutcome> {
    let crossover = &input.crossover;
    match policy {
        Policy::Overlay => Ok(VerifyExpect::Overlay(OverlayExpect {
            crossover_build: crossover.crossover_build.clone(),
            cx_root: crossover.cx_root.clone(),
        })),
        Policy::Drm => {
            let Some(dir) = input.component_dir.as_deref() else {
                return Err(failed(policy, Stage::Clone, "component missing"));
            };
            let dir = dir.to_string_lossy();
            let component_id = basename(&dir).to_string();
            DrmExpect::from_detected(
                crossover,
                &component_id,
                &join(&dir, "lsteamclient.dll"),
                &join(&dir, "lsteamclient.so"),
            )
            .map(VerifyExpect::Drm)
            .ok_or_else(|| CloneOutcome::Failed {
                step: policy.detect_step(),
                cause: normalise_cause("CrossOver was not read for the DRM policy"),
            })
        }
    }
}

async fn front(
    ctx: &CloneCtx<'_>,
    policy: Policy,
    input: &RunnerInput,
    root: String,
    runner_dir: String,
) -> CloneOutcome {
    let tools = Raced {
        inner: ctx.tools,
        token: ctx.token,
    };
    let build = input.crossover.crossover_build.as_str();
    let expect = match expectation(policy, input) {
        Ok(expect) => expect,
        Err(outcome) => return outcome,
    };

    // A removal a dropped caller left behind must end before anything here is looked at: it could delete what this call
    // builds (WR-02).
    if !ctx.flights.removals().settled(ctx.token).await {
        return CloneOutcome::Cancelled;
    }

    // The runners root may be absent; it is not created yet.
    if let Ok(meta) = fs::symlink_metadata(&root) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return failed(policy, Stage::Clone, "runners root is not a real directory");
        }
    }

    let mut ready = None;
    if fs::symlink_metadata(&runner_dir).is_ok() {
        match verify_runner(&tools, &runner_dir, &expect).await {
            Ok(verified) => ready = Some(verified),
            Err(refusal) => {
                if ctx.token.is_cancelled() {
                    return CloneOutcome::Cancelled;
                }
                log::warn!(
                    "clone core: crossover-{build} failed verification: {}",
                    refusal.0
                );
                if is_path_in_use(&tools, &runner_dir).await {
                    if ctx.token.is_cancelled() {
                        return CloneOutcome::Cancelled;
                    }
                    return failed(policy, Stage::Clone, &in_use_cause(policy, &refusal.0));
                }
                match remove_runner(ctx, &root, &runner_dir).await {
                    Removal::Done(true) => {}
                    Removal::Done(false) => {
                        return failed(policy, Stage::Clone, could_not_remove(policy));
                    }
                    Removal::Cancelled => return CloneOutcome::Cancelled,
                }
            }
        }
    }

    let ready = match ready {
        Some(cached) => cached,
        None => {
            let built = match build_runner(ctx, &tools, policy, input, &root, &runner_dir).await {
                Ok(built) => built,
                Err(Fail::Cancelled) => return CloneOutcome::Cancelled,
                Err(Fail::Step(stage, cause)) => {
                    if ctx.token.is_cancelled() {
                        return CloneOutcome::Cancelled;
                    }
                    return failed(policy, stage, &cause);
                }
            };
            match verify_runner(&tools, &runner_dir, &expect).await {
                Ok(mut verified) => {
                    verified.source = RunnerSource::Clone;
                    verified.clone_method = Some(built.clone_method.as_str().to_string());
                    verified.provenance_remaining = Some(built.provenance_remaining);
                    if policy == Policy::Drm {
                        verified.wineloader_resigned = Some(built.wineloader_resigned);
                    }
                    verified
                }
                Err(refusal) => {
                    if ctx.token.is_cancelled() {
                        return CloneOutcome::Cancelled;
                    }
                    if remove_runner(ctx, &root, &runner_dir).await == Removal::Cancelled {
                        return CloneOutcome::Cancelled;
                    }
                    return failed(
                        policy,
                        Stage::Clone,
                        &fresh_failed_cause(policy, &refusal.0),
                    );
                }
            }
        }
    };

    let mut ready = ready;
    if !ctx.token.is_cancelled() {
        let pruned = prune_stale(ctx, policy, &root, build).await;
        ready.pruned = pruned.pruned;
        ready.prune_skipped = pruned.skipped;
    }
    CloneOutcome::Ready(ready)
}

/// [`safe_remove`] through the flights' [`Removals`].
async fn remove_runner(ctx: &CloneCtx<'_>, root: &str, dir: &str) -> Removal {
    let (root, dir) = (root.to_string(), dir.to_string());
    ctx.flights
        .removals()
        .run(ctx.token, move || safe_remove(&root, &dir))
        .await
}

fn in_use_cause(policy: Policy, reason: &str) -> String {
    match policy {
        Policy::Drm => format!(
            "runner clone failed verification ({reason}) and is in use; quit the game and retry"
        ),
        Policy::Overlay => format!("overlay runner in use ({reason}): quit the game and retry"),
    }
}

fn could_not_remove(policy: Policy) -> &'static str {
    match policy {
        Policy::Drm => "could not remove the stale runner",
        Policy::Overlay => "could not remove the stale overlay runner",
    }
}

fn fresh_failed_cause(policy: Policy, reason: &str) -> String {
    match policy {
        Policy::Drm => format!("fresh runner failed verification: {reason}"),
        Policy::Overlay => format!("fresh overlay runner failed verification: {reason}"),
    }
}

fn concurrent_cause(policy: Policy) -> &'static str {
    match policy {
        Policy::Drm => "runner dir appeared concurrently",
        Policy::Overlay => "overlay runner dir appeared concurrently",
    }
}

// ---------------------------------------------------------------------------------------------
// The prune
// ---------------------------------------------------------------------------------------------

/// What [`prune_stale`] did: the names removed and the names it kept (in use, or not removable).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pruned {
    pub pruned: Vec<String>,
    pub skipped: Vec<String>,
}

/// `pruneStale`: removes the runners of other builds and the partial directories no build is making, directly under
/// `runners_root` and nowhere else (T-97.1-17). The current build's runner is kept. A runner a process runs from is
/// skipped, and so is every candidate when `ps` failed (fail closed). A partial is stale only when
/// [`is_abandoned`] says nothing has touched it for an hour (WR-01, T-97.1-48): the TypeScript `runnerClone.ts` clones into
/// the same directory under the same names until 97.3 and no flight table of this process can see it. Of the abandoned
/// ones, a partial of the current build is stale (inside Rust this prune runs after the build, so it is a leftover of a
/// cancelled or failed run) and a partial of another build is kept while that build is in this process's flight table. A
/// young partial is in neither list. The finished runners of other builds are unchanged: still guarded by `ps`.
///
/// Names come back sorted (the TypeScript's order was the directory's); `ps` is asked once, and not at all when nothing
/// is stale.
pub async fn prune_stale(
    ctx: &CloneCtx<'_>,
    policy: Policy,
    runners_root: &str,
    keep_build: &str,
) -> Pruned {
    let mut out = Pruned::default();
    let names = match fs::read_dir(runners_root) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .collect::<Vec<_>>(),
        Err(_) => {
            log::warn!("clone core ({policy:?}): prune could not list the runners root");
            return out;
        }
    };
    let in_flight = ctx.flights.in_flight_keys();
    let keep = format!("crossover-{keep_build}");
    let mut stale: Vec<String> = names
        .into_iter()
        .filter(|name| {
            if stale_clone_re().is_match(name) {
                return *name != keep;
            }
            let Some(caps) = stale_partial_re().captures(name) else {
                return false;
            };
            // A partial is stale only once nothing has touched it for an hour, whatever build it is for (WR-01): the
            // flight table below sees this process's flights only, and the TypeScript `runnerClone.ts` clones into the
            // same directory under the same names.
            if !is_abandoned(Path::new(&join(runners_root, name))) {
                return false;
            }
            let build = &caps[1];
            if build == keep_build {
                return true;
            }
            !in_flight.iter().any(|key| {
                dirname(key) == runners_root && basename(key) == format!("crossover-{build}")
            })
        })
        .collect();
    if stale.is_empty() {
        return out;
    }
    stale.sort();
    let tools = Raced {
        inner: ctx.tools,
        token: ctx.token,
    };
    let listing = ps_listing(&tools, RUNNER_TIMEOUTS.ps).await;
    for name in stale {
        let dir = join(runners_root, &name);
        let in_use = listing
            .as_deref()
            .is_none_or(|text| text.contains(&format!("{dir}/")));
        // A removal asked for after the quit answers `Cancelled` and never runs: the name is kept.
        if !in_use && remove_runner(ctx, runners_root, &dir).await == Removal::Done(true) {
            out.pruned.push(name);
        } else {
            out.skipped.push(name);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// The clone of the tree
// ---------------------------------------------------------------------------------------------

/// `cloneCrossoverTree`: `cp -c -R <src> <dest>` (an APFS clone), then `cp -R -p` when that fails for a reason that is not
/// a timeout or a cancel. The partial directory's half-made `dest` is removed between the two, and a `dest` that cannot be
/// removed fails the clone. A timeout or a cancel does
/// not retry. The run is named `cancel_id`, so a quit ends it: the call cancels it, gives it [`CANCEL_GRACE`] to end, and
/// answers [`TreeFailure::Cancelled`].
pub(crate) async fn clone_crossover_tree(
    tools: &dyn RunToolPort,
    token: &CancellationToken,
    removals: &Removals,
    src: &str,
    dest: &str,
    partial: &str,
    cancel_id: &str,
) -> Result<CloneMethod, TreeFailure> {
    let cp = |flags: [&str; 2]| {
        let mut args: Vec<String> = flags.iter().map(|f| (*f).to_string()).collect();
        args.push(src.to_string());
        args.push(dest.to_string());
        args
    };
    let first = run_cp(tools, token, cp(CLONE_ARGV_PRIMARY), cancel_id).await?;
    let mut method = CloneMethod::CpC;
    let mut last = first.clone();
    if first.code != Some(0) && !first.timed_out && !first.aborted {
        let (root, half) = (partial.to_string(), dest.to_string());
        let cleared = removals
            .run(token, move || {
                remove_inside(&root, &half);
                true
            })
            .await;
        if cleared == Removal::Cancelled {
            return Err(TreeFailure::Cancelled);
        }
        // `cp -R -p` copies into an existing destination, and follows it when it is a link (WR-05): nothing may be left.
        if !matches!(fs::symlink_metadata(dest), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
        {
            return Err(TreeFailure::Failed(
                "clone failed (the first copy could not be cleared)".to_string(),
            ));
        }
        method = CloneMethod::CpR;
        last = run_cp(tools, token, cp(CLONE_ARGV_FALLBACK), cancel_id).await?;
        if last.code != Some(0) && !last.timed_out && !last.aborted {
            // The two exit codes only: `cp`'s stderr names the source and the partial directory, and the cause reaches the
            // `[bridge-notice]` log line (T-28-04, 97.2-09; a recorded delta of the TypeScript's `.slice(0, 120)` of it).
            return Err(TreeFailure::Failed(format!(
                "clone failed (cp -c {}, cp -R {})",
                code_text(first.code),
                code_text(last.code),
            )));
        }
    }
    if last.timed_out {
        return Err(TreeFailure::Failed("clone timed out".to_string()));
    }
    if last.aborted {
        return Err(TreeFailure::Failed("clone aborted".to_string()));
    }
    if last.code != Some(0) {
        return Err(TreeFailure::Failed(format!(
            "clone failed (cp {})",
            code_text(last.code)
        )));
    }
    Ok(method)
}

fn code_text(code: Option<i32>) -> String {
    code.map_or_else(|| "null".to_string(), |c| c.to_string())
}

/// One `cp`, raced against the quit token and cancelled by its id when the token wins.
async fn run_cp(
    tools: &dyn RunToolPort,
    token: &CancellationToken,
    args: Vec<String>,
    cancel_id: &str,
) -> Result<ToolRun, TreeFailure> {
    if token.is_cancelled() {
        return Err(TreeFailure::Cancelled);
    }
    let mut run = tools.run(
        TOOL_CP,
        args,
        RUNNER_TIMEOUTS.cp,
        Some(cancel_id.to_string()),
    );
    tokio::select! {
        biased;
        () = token.cancelled() => {
            tools.cancel(cancel_id);
            // The engine ends the child on the cancel; a moment to let it, then the answer does not wait any longer.
            let _ = tokio::time::timeout(CANCEL_GRACE, &mut run).await;
            Err(TreeFailure::Cancelled)
        }
        done = &mut run => Ok(done),
    }
}

// ---------------------------------------------------------------------------------------------
// The build
// ---------------------------------------------------------------------------------------------

#[cfg(unix)]
fn is_executable(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_meta: &fs::Metadata) -> bool {
    true
}

/// A directory made private (0700) where the platform has modes.
fn make_private_dir(path: &str) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    set_mode(path, 0o700)
}

#[cfg(unix)]
fn set_mode(path: &str, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &str, _mode: u32) -> std::io::Result<()> {
    Ok(())
}

/// A directory builder whose directories only their owner can use, where the platform has modes.
#[cfg(unix)]
fn owner_only_builder() -> fs::DirBuilder {
    use std::os::unix::fs::DirBuilderExt;
    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    builder
}

#[cfg(not(unix))]
fn owner_only_builder() -> fs::DirBuilder {
    fs::DirBuilder::new()
}

/// `mkdtemp(<prefix>)`: a new directory, 0700, whose name is the prefix and a suffix; a taken name tries the next.
fn make_partial(prefix: &str, suffix: &dyn Fn() -> String) -> std::io::Result<String> {
    let mut last = None;
    for _ in 0..16 {
        let path = format!("{prefix}{}", suffix());
        match owner_only_builder().create(&path) {
            Ok(()) => {
                set_mode(&path, 0o700)?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no free partial name")))
}

/// Writes `bytes` to a new file (`wx`) with `mode` where the platform has modes.
fn write_new(path: &str, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.flush()
}

/// `copyFile(from, to, COPYFILE_EXCL)` then `chmod 0644`.
fn copy_new_readable(from: &str, to: &str) -> std::io::Result<()> {
    let mut source = File::open(from)?;
    let mut dest = OpenOptions::new().write(true).create_new(true).open(to)?;
    std::io::copy(&mut source, &mut dest)?;
    dest.flush()?;
    drop(dest);
    set_mode(to, 0o644)
}

fn read_bounded(path: &str) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn mtime_secs(path: &str) -> Option<u64> {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}

/// Gives the clone's `wine.inf` the installed copy's times when `cp` did not keep them: a changed mtime makes CrossOver
/// update every prefix (56-01 contract).
fn pin_mtime(src: &str, clone: &str, rel: &str) -> Result<(), Fail> {
    if mtime_secs(clone).is_some() && mtime_secs(clone) == mtime_secs(src) {
        return Ok(());
    }
    let restored = (|| -> std::io::Result<()> {
        let meta = fs::metadata(src)?;
        let times = fs::FileTimes::new()
            .set_accessed(meta.accessed()?)
            .set_modified(meta.modified()?);
        File::open(clone)?.set_times(times)
    })();
    if restored.is_err() || mtime_secs(clone).is_none() || mtime_secs(clone) != mtime_secs(src) {
        return clone_fail(format!("mtime of {rel} not preserved"));
    }
    Ok(())
}

async fn build_runner(
    ctx: &CloneCtx<'_>,
    tools: &dyn RunToolPort,
    policy: Policy,
    input: &RunnerInput,
    root: &str,
    runner_dir: &str,
) -> Result<Built, Fail> {
    let build = input.crossover.crossover_build.as_str();
    if ctx.token.is_cancelled() {
        // A quit that has begun starts no clone: nothing is made on disk for it.
        return Err(Fail::Cancelled);
    }
    if make_private_dir(root).is_err() {
        return clone_fail("cannot make the runners root");
    }
    match fs::symlink_metadata(root) {
        Ok(meta) if !meta.file_type().is_symlink() && meta.is_dir() => {}
        _ => return clone_fail("runners root is not a real directory"),
    }
    let Ok(partial) = make_partial(
        &join(root, &format!(".crossover-{build}.partial-")),
        ctx.partial_suffix,
    ) else {
        return clone_fail("cannot make the partial directory");
    };
    let result = build_in(ctx, tools, policy, input, runner_dir, &partial).await;
    // The partial is the clone's workspace: a failure removes it. A quit leaves it (a 1 GB removal does not fit the exit
    // budget) and the next build prunes it; after a rename there is nothing left to remove. A quit during this removal is
    // turned into `Cancelled` by `front`.
    if result.is_err() && !ctx.token.is_cancelled() {
        let _ = remove_runner(ctx, root, &partial).await;
    }
    result
}

async fn build_in(
    ctx: &CloneCtx<'_>,
    tools: &dyn RunToolPort,
    policy: Policy,
    input: &RunnerInput,
    runner_dir: &str,
    partial: &str,
) -> Result<Built, Fail> {
    let crossover = &input.crossover;
    let build = crossover.crossover_build.as_str();
    let dest = join(partial, "CrossOver");
    let signer = ctx.flights.signer();

    // --- clone ---
    if let Some(started) = ctx.on_clone_start {
        started();
    }
    let t0 = Instant::now();
    let method = match clone_crossover_tree(
        ctx.tools,
        ctx.token,
        ctx.flights.removals(),
        &crossover.cx_root,
        &dest,
        partial,
        &cancel_id_of(policy, build),
    )
    .await
    {
        Ok(method) => method,
        Err(TreeFailure::Cancelled) => return Err(Fail::Cancelled),
        Err(TreeFailure::Failed(cause)) => return clone_fail(cause),
    };
    log::info!(
        "clone core: crossover-{build} cloned with {} in {} ms",
        method.as_str(),
        t0.elapsed().as_millis()
    );

    // --- clone checks ---
    check_tree(&dest)?;

    let row = if policy.patches_ntdll() {
        let Some(facts) = crossover.ntdll.as_ref() else {
            return clone_fail("CrossOver was not read for the DRM policy");
        };
        let ntdll = join(&dest, NTDLL_REL);
        if let Err(e) = stat_regular(Path::new(&ntdll), MAX_NTDLL_BYTES) {
            return clone_fail(e.message());
        }
        match sha256_file(Path::new(&ntdll)) {
            Ok(hash) if hash == facts.clean_sha256 => {}
            Ok(_) => return clone_fail("cloned ntdll differs from the installed one"),
            Err(_) => return clone_fail("cannot read ntdll.dll"),
        }
        for rel in MTIME_PINNED_PATHS {
            pin_mtime(&join(&crossover.cx_root, rel), &join(&dest, rel), rel)?;
        }
        Some(facts.row)
    } else {
        None
    };

    // The installed loaders' hashes, taken after the copy and before any re-sign (the overlay marker's `source*` members).
    let sources = if policy.patches_ntdll() {
        None
    } else {
        let hash = |rel: &str| {
            sha256_file(Path::new(&join(&crossover.cx_root, rel)))
                .map_err(|_| Fail::Step(Stage::Clone, format!("cannot read {rel}")))
        };
        Some((hash(LOADER_REL)?, hash(WINELOADER_REL)?))
    };

    // --- ntdll patch and builtins (runner-patch) ---
    if let Some(row) = row {
        patch_ntdll(ctx, input, &dest, row)?;
    }
    let builtins = if policy.installs_builtins() {
        Some(install_builtins(tools, input, &dest).await?)
    } else {
        None
    };

    // --- loader re-sign (runner-patch / resign) ---
    let loader = join(&dest, LOADER_REL);
    let wineloader = join(&dest, WINELOADER_REL);
    if let Err(cause) = signer
        .resign(
            tools,
            &loader,
            partial,
            RUNNER_TIMEOUTS.codesign,
            policy.loader_sign_mode(),
        )
        .await
    {
        return patch_fail(cause);
    }

    // `bin/wineloader`: `bin/wine` execs it first, and it strips DYLD_* unless re-signed. The DRM policy only loses the
    // overlay tokens when it cannot be (D-05 against D-08); the overlay cannot do without it.
    let mut wineloader_resigned = true;
    if let Err(cause) = signer
        .resign(
            tools,
            &wineloader,
            partial,
            RUNNER_TIMEOUTS.codesign,
            policy.loader_sign_mode(),
        )
        .await
    {
        if policy.wineloader_required() {
            return patch_fail(cause);
        }
        wineloader_resigned = false;
        log::warn!(
            "clone core: crossover-{build} wineloader re-sign skipped: {cause} (overlay tokens will be omitted)"
        );
        let orig = format!("{wineloader}.gamelib-orig");
        // A half-signed loader must not ship: the stock one goes back.
        if let Err(e) = fs::copy(&orig, &wineloader) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return patch_fail("wineloader restore failed after re-sign skip");
            }
        }
        remove_inside(partial, &orig);
    }

    // --- scrub (runner-clone) ---
    let provenance_remaining = match scrub_clone_xattrs(tools, &dest, RUNNER_TIMEOUTS.xattr).await {
        Ok(remaining) => remaining,
        Err(cause) => return clone_fail(cause),
    };
    if provenance_remaining {
        log::warn!("clone core: com.apple.provenance remains on crossover-{build} (tolerated)");
    }

    // --- marker and atomic rename ---
    let hash_of = |path: &str, what: &str| {
        sha256_file(Path::new(path))
            .map_err(|_| Fail::Step(Stage::Clone, format!("cannot read {what}")))
    };
    let created_at = iso8601_millis((ctx.clock)());
    let marker = match (policy, row, builtins) {
        (Policy::Drm, Some(row), Some((dll_hash, so_hash))) => CloneMarker::Drm(DrmMarker {
            schema: DRM_MARKER_SCHEMA,
            crossover_build: build.to_string(),
            clean_ntdll_sha256: crossover
                .ntdll
                .as_ref()
                .map(|f| f.clean_sha256.clone())
                .unwrap_or_default(),
            patched_ntdll_sha256: row.patched_sha256.to_string(),
            component_id: component_id_of(input),
            lsteamclient_dll_sha256: dll_hash,
            lsteamclient_so_sha256: so_hash,
            loader_sha256: hash_of(&loader, "the loader")?,
            wineloader_sha256: hash_of(&wineloader, "bin/wineloader")?,
            wineloader_resigned,
            clone_method: Some(method.as_str().to_string()),
            created_at: Some(created_at),
        }),
        (Policy::Overlay, _, _) => {
            let (source_loader, source_wineloader) = sources.unwrap_or_default();
            CloneMarker::Overlay(OverlayMarker {
                schema: OVERLAY_MARKER_SCHEMA.to_string(),
                crossover_build: build.to_string(),
                wine_loader_sha256: hash_of(&loader, "the loader")?,
                wineloader_sha256: hash_of(&wineloader, "bin/wineloader")?,
                source_wine_loader_sha256: source_loader,
                source_wineloader_sha256: source_wineloader,
                clone_method: method.as_str().to_string(),
                created_at,
            })
        }
        (Policy::Drm, _, _) => return patch_fail("component file hashes missing"),
    };
    if write_new(
        &join(partial, RUNNER_MARKER_FILE),
        marker.to_text().as_bytes(),
        0o600,
    )
    .is_err()
    {
        return clone_fail("cannot write the runner marker");
    }
    if ctx.token.is_cancelled() {
        // Nothing is renamed into place once the quit began.
        return Err(Fail::Cancelled);
    }
    if let Err(e) = fs::rename(partial, runner_dir) {
        return match e.kind() {
            std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::DirectoryNotEmpty => {
                clone_fail(concurrent_cause(policy))
            }
            _ => clone_fail("cannot move the runner into place"),
        };
    }
    Ok(Built {
        clone_method: method,
        provenance_remaining,
        wineloader_resigned,
    })
}

fn component_id_of(input: &RunnerInput) -> String {
    input
        .component_dir
        .as_deref()
        .map(|dir| basename(&dir.to_string_lossy()).to_string())
        .unwrap_or_default()
}

/// The checks every clone passes before anything is changed in it: a real root directory, the `bin` link and the four
/// programs.
fn check_tree(dest: &str) -> Result<(), Fail> {
    // `cp` copies a linked source as a link, and every change below would follow it into the installed tree (WR-05). A
    // missing `dest` falls through to the `bin` check.
    if fs::symlink_metadata(dest).is_ok_and(|meta| !meta.is_dir()) {
        return clone_fail("clone root is not a real directory");
    }
    let bin = join(dest, "bin");
    let points_right = fs::symlink_metadata(&bin)
        .ok()
        .is_some_and(|m| m.file_type().is_symlink())
        && fs::read_link(&bin)
            .ok()
            .is_some_and(|target| target.to_string_lossy() == BIN_LINK_TARGET);
    if !points_right {
        return clone_fail("clone bin symlink missing or changed");
    }
    for rel in ["bin/wine", "bin/wineloader", "bin/wineserver", LOADER_REL] {
        let ok = fs::metadata(join(dest, rel)).is_ok_and(|m| m.is_file() && is_executable(&m));
        if !ok {
            return clone_fail(format!("{rel} missing or not executable"));
        }
    }
    Ok(())
}

/// The DRM policy's ntdll patch: `apply_ntdll_patch` (97.1-01, through [`CloneCtx::apply_patch`]) is handed the clean image,
/// the detour payload and the detected row. The clean image is kept as `ntdll.dll.gamelib-orig`, the patched one is written
/// beside it and renamed over `ntdll.dll`, and the written file is hashed against the row.
fn patch_ntdll(
    ctx: &CloneCtx<'_>,
    input: &RunnerInput,
    dest: &str,
    row: &NtdllPatchRow<'_>,
) -> Result<(), Fail> {
    let ntdll = join(dest, NTDLL_REL);
    let Ok(clean) = read_bounded(&ntdll) else {
        return patch_fail("cannot read ntdll.dll");
    };
    let payload_path = payload_path_of(input);
    let payload = match stat_regular(Path::new(&payload_path), u64::from(row.section_raw_size)) {
        Ok(_) => match read_bounded(&payload_path) {
            Ok(bytes) => bytes,
            Err(_) => return patch_fail("detour payload: cannot read the detour payload"),
        },
        Err(e) => return patch_fail(format!("detour payload: {}", e.message())),
    };
    let patched = match (ctx.apply_patch)(&clean, &payload, row) {
        NtdllPatchResult::Patched { bytes, .. } => bytes,
        NtdllPatchResult::Refused(reason) => return patch_fail(reason),
    };
    if sha256_hex(&patched) != row.patched_sha256 {
        return patch_fail("patched ntdll does not match the pinned hash");
    }
    if write_new(&format!("{ntdll}.gamelib-orig"), &clean, 0o644).is_err() {
        return patch_fail("cannot keep the clean ntdll.dll");
    }
    let tmp = format!("{ntdll}.gamelib-tmp");
    if write_new(&tmp, &patched, 0o644).is_err() || fs::rename(&tmp, &ntdll).is_err() {
        return patch_fail("cannot write the patched ntdll.dll");
    }
    match sha256_file(Path::new(&ntdll)) {
        Ok(hash) if hash == row.patched_sha256 => Ok(()),
        _ => patch_fail("written ntdll does not match the pinned hash"),
    }
}

fn payload_path_of(input: &RunnerInput) -> String {
    let dir = input
        .component_dir
        .as_deref()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    join(
        &dir,
        &format!("detour-cx{}.bin", input.crossover.crossover_build),
    )
}

/// The DRM policy's builtins: `lsteamclient.dll` and `.so` copied in from the component (exclusive-create), then the `.so`
/// unsigned and checked "not signed at all". Answers the two hashes.
async fn install_builtins(
    tools: &dyn RunToolPort,
    input: &RunnerInput,
    dest: &str,
) -> Result<(String, String), Fail> {
    let component = input
        .component_dir
        .as_deref()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    let dll_target = join(dest, DLL_REL);
    let so_target = join(dest, SO_REL);
    let mut hashes = Vec::new();
    for (name, target, max) in [
        ("lsteamclient.dll", &dll_target, MAX_DLL_BYTES),
        ("lsteamclient.so", &so_target, MAX_SO_BYTES),
    ] {
        let source = join(&component, name);
        if let Err(e) = stat_regular(Path::new(&source), max) {
            return patch_fail(format!("component file: {}", e.message()));
        }
        if copy_new_readable(&source, target).is_err() {
            return patch_fail(format!("cannot copy {name} from the component"));
        }
        let (Ok(copied), Ok(original)) = (
            sha256_file(Path::new(target)),
            sha256_file(Path::new(&source)),
        ) else {
            return patch_fail(format!("cannot read {name}"));
        };
        if copied != original {
            return patch_fail(format!("{} copy differs from component", basename(target)));
        }
        hashes.push(copied);
    }
    let (Some(dll_hash), Some(so_hash)) = (hashes.first().cloned(), hashes.get(1).cloned()) else {
        return patch_fail("component file hashes missing");
    };
    let removed = tools
        .run(
            TOOL_CODESIGN,
            vec!["--remove-signature".to_string(), so_target.clone()],
            RUNNER_TIMEOUTS.codesign,
            None,
        )
        .await;
    if removed.code != Some(0) && !removed.stderr.to_lowercase().contains("not signed") {
        return patch_fail(format!(
            "codesign --remove-signature failed ({})",
            code_text(removed.code)
        ));
    }
    let described = tools
        .run(
            TOOL_CODESIGN,
            vec!["-dv".to_string(), so_target.clone()],
            RUNNER_TIMEOUTS.codesign,
            None,
        )
        .await;
    if described.code == Some(0)
        || !described
            .stderr
            .to_lowercase()
            .contains("not signed at all")
    {
        return patch_fail("lsteamclient.so is signed");
    }
    match sha256_file(Path::new(&so_target)) {
        Ok(hash) if hash == so_hash => {}
        _ => return patch_fail("lsteamclient.so changed after signature removal"),
    }
    Ok((dll_hash, so_hash))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clone::verify::ready_for;

    #[test]
    fn the_marker_clock_reads_as_javascripts_to_iso_string() {
        assert_eq!(iso8601_millis(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso8601_millis(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(
            iso8601_millis(1_700_000_000_123),
            "2023-11-14T22:13:20.123Z"
        );
        assert_eq!(
            iso8601_millis(1_795_953_600_000),
            "2026-11-29T12:00:00.000Z"
        );
    }

    #[test]
    fn a_partial_suffix_is_six_alphanumerics_and_differs_between_calls() {
        let a = random_partial_suffix();
        let b = random_partial_suffix();
        assert_eq!(a.len(), 6);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()), "{a}");
        assert_ne!(a, b);
    }

    #[test]
    fn the_default_patch_step_is_the_pure_applier() {
        use crate::clone::flights::RunnerFlights;
        use crate::clone::ntdll_patch::apply_ntdll_patch;
        use crate::clone::patch_table::NTDLL_PATCH_ROWS;

        struct NoTools;
        impl RunToolPort for NoTools {
            fn run(
                &self,
                _tool: &str,
                _args: Vec<String>,
                _timeout_ms: u64,
                _cancel_id: Option<String>,
            ) -> gamelib_core::process::BoxFuture<ToolRun> {
                Box::pin(async { ToolRun::default() })
            }
        }
        let flights = RunnerFlights::new();
        let token = CancellationToken::new();
        let clock = || 0;
        let ctx = CloneCtx::new(&NoTools, &flights, &token, &clock);
        let row = &NTDLL_PATCH_ROWS[0];
        // Not the pinned image, so the applier refuses; the context's step must answer exactly what the applier does.
        assert_eq!(
            (ctx.apply_patch)(b"not an ntdll", b"payload", row),
            apply_ntdll_patch(b"not an ntdll", b"payload", row)
        );
    }

    #[test]
    fn the_stale_patterns_name_only_runners_and_their_partials() {
        for yes in ["crossover-26.3.0.39832", "crossover-1.2.3"] {
            assert!(stale_clone_re().is_match(yes), "{yes}");
        }
        for no in [
            "crossover-26.3",
            "crossover-26.3.0.39832.x",
            "Crossover-26.3.0",
            "other",
        ] {
            assert!(!stale_clone_re().is_match(no), "{no}");
        }
        let caps = stale_partial_re()
            .captures(".crossover-26.3.0.39832.partial-AbC123")
            .expect("a partial name");
        assert_eq!(&caps[1], "26.3.0.39832");
        assert!(!stale_partial_re().is_match(".crossover-26.3.0.partial-"));
    }

    #[test]
    fn the_step_words_are_each_modes_own() {
        assert_eq!(step_word(Policy::Drm, Stage::Clone), "runner-clone");
        assert_eq!(step_word(Policy::Drm, Stage::Patch), "runner-patch");
        assert_eq!(step_word(Policy::Overlay, Stage::Clone), "clone");
        assert_eq!(step_word(Policy::Overlay, Stage::Patch), "resign");
    }

    #[test]
    fn the_cancel_ids_are_named_per_mode_and_build() {
        assert_eq!(
            cancel_id_of(Policy::Drm, "26.3.0.39832"),
            "drm-runner-clone:26.3.0.39832"
        );
        assert_eq!(
            cancel_id_of(Policy::Overlay, "26.3.0.39832"),
            "overlay-runner-clone:26.3.0.39832"
        );
    }

    /// WR-02: a removal left behind by a dropped caller is waited for before the runner directory is looked at.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_new_flight_waits_for_a_removal_still_running_before_it_looks_at_its_runner() {
        use std::pin::pin;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::mpsc;

        use crate::clone::flights::RunnerFlights;

        /// Counts the runs; only `ps` succeeds, with an empty listing.
        #[derive(Default)]
        struct Counted(AtomicUsize);
        impl RunToolPort for Counted {
            fn run(
                &self,
                tool: &str,
                _args: Vec<String>,
                _timeout_ms: u64,
                _cancel_id: Option<String>,
            ) -> gamelib_core::process::BoxFuture<ToolRun> {
                self.0.fetch_add(1, Ordering::SeqCst);
                let run = if tool == "/bin/ps" {
                    ToolRun::done("")
                } else {
                    ToolRun::default()
                };
                Box::pin(async move { run })
            }
        }

        let scratch = tempfile::tempdir().expect("a scratch folder");
        let base = fs::canonicalize(scratch.path())
            .expect("a real path")
            .to_string_lossy()
            .into_owned();
        let root = join(&base, "runners");
        let runner_dir = join(&root, "crossover-26.3.0.39832");
        fs::create_dir_all(&runner_dir).expect("seed a bad runner");
        let input = RunnerInput {
            crossover: CrossoverAllowed {
                app_path: join(&base, "CrossOver.app"),
                cx_root: join(&base, "CrossOver"),
                bin_dir: join(&base, "CrossOver/bin"),
                crossover_build: "26.3.0.39832".to_string(),
                ntdll: None,
                supported_builds: Vec::new(),
            },
            component_dir: None,
            runners_root: root.into(),
        };
        let tools = Counted::default();
        let flights = RunnerFlights::new();
        let token = CancellationToken::new();
        let clock = || 0;
        let ctx = CloneCtx::new(&tools, &flights, &token, &clock);

        // A caller that was dropped while its removal ran.
        let (began, on_began) = tokio::sync::oneshot::channel();
        let (release, released) = mpsc::channel::<()>();
        let held = move || {
            let _ = began.send(());
            released.recv_timeout(Duration::from_secs(5)).is_ok()
        };
        tokio::select! {
            answer = flights.removals().run(&token, held) => panic!("the removal answered {answer:?}"),
            began = on_began => began.expect("the removal began"),
        }

        let mut call = pin!(ensure_runner(&ctx, Policy::Overlay, &input));
        tokio::select! {
            biased;
            outcome = &mut call => panic!("answered while a removal runs: {outcome:?}"),
            () = std::future::ready(()) => {}
        }
        assert_eq!(tools.0.load(Ordering::SeqCst), 0, "no tool ran");

        release.send(()).expect("the removal is still running");
        let outcome = call.await;
        assert!(
            matches!(outcome, CloneOutcome::Failed { .. }),
            "{outcome:?}"
        );
        assert!(tools.0.load(Ordering::SeqCst) > 0, "the call went on");
        assert!(fs::symlink_metadata(&runner_dir).is_err());
    }

    #[test]
    fn a_ready_shape_comes_from_the_runner_dir_alone() {
        let ready = ready_for("/r/crossover-1.2.3", "1.2.3", RunnerSource::Clone);
        assert_eq!(ready.cx_root, "/r/crossover-1.2.3/CrossOver");
    }
}
