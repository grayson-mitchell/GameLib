//! The real-CrossOver arm of the bridge's clone core (97.1-01): the Rust ntdll patch over this Mac's installed CrossOver.
//!
//! **The named, read-only real-profile arm of the two-profile rule** (`Skill("gamelib-conventions")`, "Fake-HOME
//! isolation"). Every other test of the clone core runs over a recording or a synthetic image; this file is the one place
//! that reads the operator's installed `CrossOver.app`, because the defect it guards (a pinned row that no longer matches
//! the vendor's real file, or a patch that does not reproduce the pinned hash over it) can only show against the real
//! file. From later 97.1 plans it also reads the operator's app data for the same reason. It is declared here so nobody
//! tidies it into an isolated profile: an isolated run would be permanently green against a changed CrossOver.
//!
//! **Read-only (D-07, T-97.1-02).** Every input is opened for reading only (`fs::metadata`, `fs::read`). Nothing is
//! written, re-signed or patched inside `CrossOver.app`, and nothing is written at all today; a later test that needs a
//! scratch file puts it inside a `tempfile` directory and never beside an input. The skip line below names an input by
//! word, never a path (T-28-04).
//!
//! **`GAMELIB_REQUIRE_REAL_CROSSOVER=1`** turns a missing input (the installed CrossOver's ntdll, or the shipped detour
//! payload) into a failing test instead of a skip. Without it a missing input skips with one `eprintln!` line, so CI and
//! a machine without CrossOver stay green and a developer's Mac can demand the proof. Only the exact value `1` requires:
//! `0`, an empty value and `true` do not, so a stray export cannot turn a skip into a failure by accident.
//!
//! **The clone arm (97.1-04, `clone_real_*`).** These tests read the operator's own runner clones under
//! `<real HOME>/Library/Application Support/gamelib/steam-bridge/{drm,overlay}/runners/crossover-<build>` and verify them
//! through the production ports (`ProdRunTool` over gamelib-engine's `run_tool`, so `plutil` and `codesign -d` run for real
//! with the isolated profile), expecting `source: cache` for both. The app folder is resolved from the real `HOME` only
//! inside these named tests, and the only thing they create is the scratch directory the tool runner keeps its isolated
//! profile in (a `tempfile` directory). The clones and the markers are never opened for writing: if verify refuses a real
//! marker the Rust verifier is wrong (the TypeScript accepted it), and the verifier is what gets fixed, never the marker.
//!
//! **The build arm (97.1-05, `clone_real_build_*`).** Also a named, real-profile, opt-in arm: under
//! `GAMELIB_REQUIRE_REAL_CROSSOVER=1` a fresh DRM runner and a fresh overlay runner are built from this Mac's installed
//! CrossOver into a temporary app folder (a `tempfile` directory: the operator's own app folder is never written), each is
//! then verified ready by a second `ensure_runner` that answers `source: cache`, and the installed CrossOver's ntdll and
//! loaders are hashed before and after to prove they were only read (T-97.1-14). Each build is an APFS clone of about 1 GB
//! plus a real `codesign` of two loaders; the temporary app folder is removed when the test ends. A machine that merely has
//! CrossOver does not pay for that clone: without the variable these two tests skip with one line.
//!
//! The detour payload is `build/steamclient-layer/steamclient-layer-cx<build>/detour-cx<build>.bin` under the repo root.
//! `/build` is gitignored, so a fresh worktree links `build/steamclient-layer` to the main checkout's copy.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::global;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_proc::spec::SpecProcRunner;
use gamelib_steambridge::clone::build::{
    ensure_runner, runner_input, system_clock_ms, CloneOutcome,
};
use gamelib_steambridge::clone::detect::{
    detect_crossover, resolve_crossover_root, CrossoverAllowed, DetectInput,
};
use gamelib_steambridge::clone::flights::RunnerFlights;
use gamelib_steambridge::clone::fs::sha256_file;
use gamelib_steambridge::clone::ntdll_patch::{apply_ntdll_patch, sha256_hex, NtdllPatchResult};
use gamelib_steambridge::clone::patch_table::{find_ntdll_patch_row, NtdllPatchRow};
use gamelib_steambridge::clone::ports::ProdRunTool;
use gamelib_steambridge::clone::verify::{
    verify_runner, DrmExpect, OverlayExpect, RunnerReady, RunnerSource, VerifyExpect,
};
use gamelib_steambridge::clone::{CloneCtx, Policy, LOADER_REL, RUNNER_TIMEOUTS, WINELOADER_REL};
use gamelib_steambridge::drm::paths::{build_drm_paths, steamclient_layer_component_id};
use gamelib_store::host::StoreHost;
use tokio_util::sync::CancellationToken;

/// The environment variable that turns a missing real-CrossOver input into a failure.
const REQUIRE_VAR: &str = "GAMELIB_REQUIRE_REAL_CROSSOVER";

/// The pinned build this arm proves (`NTDLL_PATCH_ROWS`' one row).
const BUILD: &str = "26.3.0.39832";

/// The installed CrossOver's root (`runnerCrossover.ts`: `/Applications/CrossOver.app` + `SharedSupport/CrossOver`).
const CROSSOVER_ROOT: &str = "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver";

/// `NTDLL_REL` of `runnerCrossover.ts`, inside [`CROSSOVER_ROOT`].
const NTDLL_REL: &str = "lib/wine/x86_64-windows/ntdll.dll";

/// `MAX_NTDLL_BYTES` of `runnerCrossover.ts`: a file past it is not the ntdll this patch was measured against.
const MAX_NTDLL_BYTES: u64 = 16 * 1024 * 1024;

/// A detour payload is a few kilobytes; one past this is not the shipped payload.
const MAX_PAYLOAD_BYTES: u64 = 1024 * 1024;

/// Whether a missing real-CrossOver input is a failure: only `GAMELIB_REQUIRE_REAL_CROSSOVER=1` makes it one.
fn required_by(value: Option<&str>) -> bool {
    value == Some("1")
}

/// Whether this run requires the real inputs (`GAMELIB_REQUIRE_REAL_CROSSOVER=1`).
fn require_real_crossover() -> bool {
    required_by(std::env::var(REQUIRE_VAR).ok().as_deref())
}

/// What a missing input comes to: a failure message when required, otherwise the one skip line (never a path).
fn missing_outcome(required: bool, input: &str) -> Result<String, String> {
    if required {
        Err(format!(
            "{REQUIRE_VAR}=1 but the real-CrossOver input `{input}` is missing"
        ))
    } else {
        Ok(format!(
            "skipped: the real-CrossOver input `{input}` is missing (set {REQUIRE_VAR}=1 to fail instead)"
        ))
    }
}

/// The installed CrossOver's ntdll.
fn installed_ntdll_path() -> PathBuf {
    Path::new(CROSSOVER_ROOT).join(NTDLL_REL)
}

/// The shipped detour payload, under the repo root (this crate is `src-tauri/crates/gamelib-steambridge`).
fn detour_payload_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("build/steamclient-layer")
        .join(format!("steamclient-layer-cx{BUILD}"))
        .join(format!("detour-cx{BUILD}.bin"))
}

/// Reads `path` (read-only) when it is a regular file within `max` bytes. A missing input is a skip, or a failure when
/// [`require_real_crossover`]; a file that exists but is not the expected kind is always a failure.
fn read_input(input: &str, path: &Path, max: u64) -> Option<Vec<u8>> {
    let Ok(meta) = fs::metadata(path) else {
        match missing_outcome(require_real_crossover(), input) {
            Ok(line) => eprintln!("{line}"),
            Err(failure) => panic!("{failure}"),
        }
        return None;
    };
    assert!(
        meta.is_file(),
        "the real-CrossOver input `{input}` is not a file"
    );
    assert!(
        meta.len() <= max,
        "the real-CrossOver input `{input}` is larger than {max} bytes"
    );
    Some(
        fs::read(path)
            .unwrap_or_else(|e| panic!("cannot read the real-CrossOver input `{input}`: {e}")),
    )
}

fn installed_ntdll() -> Option<Vec<u8>> {
    read_input("installed ntdll", &installed_ntdll_path(), MAX_NTDLL_BYTES)
}

fn detour_payload() -> Option<Vec<u8>> {
    read_input("detour payload", &detour_payload_path(), MAX_PAYLOAD_BYTES)
}

/// The pinned row for [`BUILD`], found by its own clean hash (so the lookup is held to the table, not to a copy of it).
fn pinned_row(clean_sha256: &str) -> Option<&'static NtdllPatchRow<'static>> {
    find_ntdll_patch_row(BUILD, clean_sha256)
}

#[test]
fn ntdll_real_installed_file_is_the_pinned_clean_ntdll() {
    let Some(ntdll) = installed_ntdll() else {
        return;
    };
    let sha = sha256_hex(&ntdll);
    let row = pinned_row(&sha).unwrap_or_else(|| {
        panic!("the installed ntdll hashes to {sha}, which is no pinned row for {BUILD}")
    });
    assert_eq!(ntdll.len(), row.clean_size, "the installed ntdll's size");
    assert_eq!(sha, row.clean_sha256, "the installed ntdll's clean sha256");
}

#[test]
fn ntdll_real_allowlist_accepts_only_the_installed_hash() {
    let Some(ntdll) = installed_ntdll() else {
        return;
    };
    let sha = sha256_hex(&ntdll);
    assert!(
        find_ntdll_patch_row(BUILD, &sha).is_some(),
        "the allowlist must accept the installed ntdll"
    );
    // D-08: the same hash under any other build, and this build under any other hash, patches nothing.
    assert!(find_ntdll_patch_row("26.3.0.1", &sha).is_none());
    assert!(find_ntdll_patch_row(BUILD, &"0".repeat(64)).is_none());
}

#[test]
fn ntdll_real_patch_reproduces_the_pinned_patched_hash() {
    let (Some(ntdll), Some(payload)) = (installed_ntdll(), detour_payload()) else {
        return;
    };
    let row = pinned_row(&sha256_hex(&ntdll)).expect("the installed ntdll is the pinned clean one");
    match apply_ntdll_patch(&ntdll, &payload, row) {
        NtdllPatchResult::Patched { bytes, sha256 } => {
            assert_eq!(sha256, row.patched_sha256, "the patched ntdll's sha256");
            assert_eq!(sha256_hex(&bytes), row.patched_sha256);
            assert_ne!(bytes.len(), ntdll.len(), "the patch adds a section");
        }
        NtdllPatchResult::Refused(reason) => panic!("the real ntdll was refused: {reason}"),
    }
}

#[test]
fn ntdll_real_a_changed_installed_file_would_be_refused_not_patched() {
    let (Some(ntdll), Some(payload)) = (installed_ntdll(), detour_payload()) else {
        return;
    };
    let row = pinned_row(&sha256_hex(&ntdll)).expect("the installed ntdll is the pinned clean one");
    // An in-memory copy with one byte changed: the clean hash no longer matches, so nothing is patched.
    let mut changed = ntdll.clone();
    let last = changed.len() - 1;
    changed[last] ^= 0xff;
    assert_eq!(
        apply_ntdll_patch(&changed, &payload, row),
        NtdllPatchResult::Refused("clean sha256 differs from pinned value")
    );
}

// The guard on the guard: the variable parses as documented, and a missing input is a failure only when required.

#[test]
fn only_the_exact_value_one_requires_the_real_inputs() {
    assert!(required_by(Some("1")));
    for not in [
        None,
        Some("0"),
        Some(""),
        Some("true"),
        Some("yes"),
        Some(" 1"),
    ] {
        assert!(!required_by(not), "{not:?} must not require");
    }
}

#[test]
fn a_missing_input_fails_when_required_and_skips_otherwise() {
    let skip = missing_outcome(false, "installed ntdll").expect("a skip, not a failure");
    assert!(skip.contains("installed ntdll") && skip.contains(REQUIRE_VAR));
    assert!(!skip.contains('/'), "the skip line names no path: {skip}");
    let failure = missing_outcome(true, "detour payload").expect_err("required means a failure");
    assert!(failure.contains("detour payload") && !failure.contains('/'));
}

// ---------------------------------------------------------------------------------------------
// The clone arm (97.1-04): the operator's own DRM and overlay clones verify as cache
// ---------------------------------------------------------------------------------------------

/// The app folder the TypeScript built the operator's clones under: `<real HOME>/Library/Application Support/gamelib`.
/// The real `HOME` is read here, in the named `clone_real_*` tests only.
fn real_app_folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("gamelib"),
    )
}

/// What a missing clone-arm input comes to: a skip line (word only), or a failure when [`REQUIRE_VAR`] is `1`.
fn clone_input_missing(input: &str) {
    match missing_outcome(require_real_crossover(), input) {
        Ok(line) => eprintln!("{line}"),
        Err(failure) => panic!("{failure}"),
    }
}

/// The production ports over a real engine context: the tool runner of the clone core, as the app builds it.
struct RealPorts {
    ctx: Arc<EngineCtx>,
    tools: ProdRunTool,
    rt: tokio::runtime::Runtime,
    app_folder: PathBuf,
    /// The scratch directory the tool runner keeps its isolated profile in; removed on drop.
    _scratch: tempfile::TempDir,
}

impl RealPorts {
    /// `None` (after a skip line, or a failure when required) when this machine has no operator app folder.
    fn open() -> Option<RealPorts> {
        let Some(app_folder) = real_app_folder().filter(|dir| dir.is_dir()) else {
            clone_input_missing("app folder");
            return None;
        };
        Some(RealPorts::over(app_folder, None))
    }

    /// The ports over a temporary app folder: where a build writes. The operator's own app folder is never written.
    fn open_temp_app() -> RealPorts {
        let scratch = tempfile::tempdir().expect("a scratch folder for the build");
        let app_folder = scratch.path().join("app");
        fs::create_dir_all(&app_folder).expect("the temporary app folder");
        RealPorts::over(app_folder, Some(scratch))
    }

    /// The ports over `app_folder`, with the scratch directory the tool runner keeps its isolated profile in (the one given,
    /// or a new one).
    fn over(app_folder: PathBuf, scratch: Option<tempfile::TempDir>) -> RealPorts {
        let scratch = scratch
            .unwrap_or_else(|| tempfile::tempdir().expect("a scratch folder for the tool runner"));
        let ctx = Arc::new(
            EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(SystemClock),
                Platform::Mac,
                EnginePaths {
                    app_folder: app_folder.clone(),
                    user_data: app_folder.clone(),
                    tools_path: scratch.path().join("tools"),
                    user_home: std::env::var_os("HOME")
                        .map(PathBuf::from)
                        .unwrap_or_default(),
                    temp: scratch.path().join("temp"),
                },
                global().clone(),
            )
            // The production spawn seam: gamelib-proc, helper class.
            .with_proc(Arc::new(SpecProcRunner)),
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        RealPorts {
            tools: ProdRunTool::new(Arc::clone(&ctx)),
            ctx,
            rt,
            app_folder,
            _scratch: scratch,
        }
    }

    /// The installed CrossOver as `policy` allows it, or `None` after a skip when none is installed.
    fn detect(&self, policy: Policy) -> Option<CrossoverAllowed> {
        let Some(bin_dir) = self.rt.block_on(resolve_crossover_root(&self.ctx)) else {
            clone_input_missing("installed CrossOver");
            return None;
        };
        let found = self.rt.block_on(detect_crossover(
            &self.tools,
            policy,
            DetectInput {
                bin_dir: Some(&bin_dir),
                app_folder: Some(&self.app_folder),
                is_mac: cfg!(target_os = "macos"),
            },
        ));
        match found {
            Ok(found) => Some(found),
            Err(refusal) => panic!(
                "the installed CrossOver was refused as {}: {}",
                refusal.step, refusal.cause
            ),
        }
    }

    /// Verifies `runner_dir` and checks the answer is a cache hit that touched nothing: the marker's modification time is
    /// the same before and after.
    fn verify_as_cache(&self, runner_dir: &str, expect: &VerifyExpect) -> RunnerReady {
        let marker = Path::new(runner_dir).join("gamelib-runner.json");
        let before = fs::metadata(&marker)
            .and_then(|m| m.modified())
            .expect("the marker's modification time");
        let ready = self
            .rt
            .block_on(verify_runner(&self.tools, runner_dir, expect))
            .unwrap_or_else(|refusal| panic!("the real clone was refused: {}", refusal.0));
        assert_eq!(ready.source, RunnerSource::Cache);
        assert_eq!(ready.runner_dir, runner_dir);
        let after = fs::metadata(&marker)
            .and_then(|m| m.modified())
            .expect("the marker's modification time");
        assert_eq!(before, after, "verify must not touch the marker");
        ready
    }
}

#[test]
fn clone_real_drm_runner_verifies_as_cache() {
    let Some(real) = RealPorts::open() else {
        return;
    };
    let Some(crossover) = real.detect(Policy::Drm) else {
        return;
    };
    let build = crossover.crossover_build.clone();
    let paths = build_drm_paths(&real.app_folder).expect("the DRM layout");
    let runner_dir = paths.runner_dir(&build).expect("a runner directory");
    if !runner_dir.is_dir() {
        clone_input_missing("DRM runner clone");
        return;
    }
    let component_id = steamclient_layer_component_id(&build).expect("a component id");
    let component = paths.component_dir(&component_id).expect("a component dir");
    let dll = component.join("lsteamclient.dll");
    let so = component.join("lsteamclient.so");
    if !dll.is_file() || !so.is_file() {
        clone_input_missing("lsteamclient component");
        return;
    }
    let expect = DrmExpect::from_detected(
        &crossover,
        &component_id,
        &dll.to_string_lossy(),
        &so.to_string_lossy(),
    )
    .expect("the DRM policy reads the ntdll");
    let ready = real.verify_as_cache(&runner_dir.to_string_lossy(), &VerifyExpect::Drm(expect));
    assert_eq!(ready.crossover_build, build);
    assert!(
        ready.wineloader_resigned.is_some(),
        "a DRM verify says whether bin/wineloader was re-signed"
    );
    assert!(ready.wrapper_bin.ends_with("/CrossOver/bin/wine"));
}

#[test]
fn clone_real_overlay_runner_verifies_as_cache() {
    let Some(real) = RealPorts::open() else {
        return;
    };
    let Some(crossover) = real.detect(Policy::Overlay) else {
        return;
    };
    let build = crossover.crossover_build.clone();
    let runners_root = Policy::Overlay
        .runners_root(&real.app_folder)
        .expect("the overlay runners root");
    let runner_dir = format!("{runners_root}/crossover-{build}");
    if !Path::new(&runner_dir).is_dir() {
        clone_input_missing("overlay runner clone");
        return;
    }
    let ready = real.verify_as_cache(
        &runner_dir,
        &VerifyExpect::Overlay(OverlayExpect {
            crossover_build: build.clone(),
            cx_root: crossover.cx_root.clone(),
        }),
    );
    assert_eq!(ready.crossover_build, build);
    assert_eq!(ready.wineloader_resigned, None);
}

/// The tool runner's timeouts are the TypeScript's: the clone arm runs `codesign -d` under the 60 s one.
#[test]
fn clone_real_tool_timeouts_are_the_typescripts() {
    assert_eq!(RUNNER_TIMEOUTS.codesign, 60_000);
    assert_eq!(RUNNER_TIMEOUTS.plutil, 15_000);
}

// ---------------------------------------------------------------------------------------------
// The build arm (97.1-05): a fresh runner from this Mac's CrossOver, into a temporary app folder
// ---------------------------------------------------------------------------------------------

/// The directory of the shipped DRM component under the repo root (`lsteamclient.dll`, `.so` and the detour payload).
fn component_dir() -> PathBuf {
    detour_payload_path()
        .parent()
        .expect("the component directory")
        .to_path_buf()
}

/// The `sha256` of each file of the installed CrossOver a build must leave alone.
fn installed_hashes(crossover: &CrossoverAllowed, policy: Policy) -> Vec<(String, String)> {
    let mut rels = vec![LOADER_REL, WINELOADER_REL];
    if policy == Policy::Drm {
        rels.push(NTDLL_REL);
    }
    rels.into_iter()
        .map(|rel| {
            let path = Path::new(&crossover.cx_root).join(rel);
            (
                rel.to_string(),
                sha256_file(&path).expect("hash an installed file"),
            )
        })
        .collect()
}

/// Builds a runner for `policy` into a temporary app folder, verifies it ready, and checks the installed CrossOver is as it
/// was. Only runs under `GAMELIB_REQUIRE_REAL_CROSSOVER=1`.
fn real_build(policy: Policy) {
    if !require_real_crossover() {
        eprintln!(
            "skipped: the real build arm runs only under {REQUIRE_VAR}=1 (a 1 GB clone and a real codesign)"
        );
        return;
    }
    let real = RealPorts::open_temp_app();
    let Some(crossover) = real.detect(policy) else {
        return;
    };
    let component = (policy == Policy::Drm).then(component_dir);
    if let Some(dir) = &component {
        for name in [
            "lsteamclient.dll".to_string(),
            "lsteamclient.so".to_string(),
            format!("detour-cx{BUILD}.bin"),
        ] {
            if !dir.join(&name).is_file() {
                clone_input_missing("shipped DRM component");
                return;
            }
        }
    }
    let before = installed_hashes(&crossover, policy);
    let runner = runner_input(policy, &real.app_folder, crossover.clone(), component)
        .unwrap_or_else(|refused| panic!("no runners root: {refused:?}"));
    let runners_root = runner.runners_root.clone();

    let flights = RunnerFlights::new();
    let token = CancellationToken::new();
    let ctx = CloneCtx::new(&real.tools, &flights, &token, &system_clock_ms);

    let began = std::time::Instant::now();
    let built = real.rt.block_on(ensure_runner(&ctx, policy, &runner));
    let build_time = began.elapsed();
    let CloneOutcome::Ready(ready) = built else {
        panic!("the real {policy:?} build did not finish: {built:?}");
    };
    assert_eq!(ready.source, RunnerSource::Clone, "a fresh runner is built");
    assert!(
        Path::new(&ready.runner_dir).starts_with(&runners_root),
        "the clone is under the runners root"
    );
    assert!(
        !Path::new(&ready.runner_dir).starts_with(&crossover.app_path),
        "nothing is written inside the .app"
    );

    // The runner verifies ready: the second call finds it and verifies it, with no clone.
    let began = std::time::Instant::now();
    let again = real.rt.block_on(ensure_runner(&ctx, policy, &runner));
    let verify_time = began.elapsed();
    let CloneOutcome::Ready(cached) = again else {
        panic!("the built {policy:?} runner did not verify: {again:?}");
    };
    assert_eq!(cached.source, RunnerSource::Cache);
    assert_eq!(cached.runner_dir, ready.runner_dir);

    if policy == Policy::Drm {
        let row = crossover
            .ntdll
            .as_ref()
            .expect("the DRM policy read the ntdll")
            .row;
        let patched = Path::new(&ready.cx_root).join(NTDLL_REL);
        assert_eq!(
            sha256_file(&patched).expect("hash the patched ntdll"),
            row.patched_sha256,
            "the clone's ntdll is the pinned patched one"
        );
        assert!(
            Path::new(&format!("{}.gamelib-orig", patched.to_string_lossy())).is_file(),
            "the clean ntdll is kept beside it"
        );
    }

    // The installed CrossOver was only read.
    assert_eq!(
        installed_hashes(&crossover, policy),
        before,
        "the installed CrossOver changed"
    );
    eprintln!(
        "clone_real_build_{}: built in {build_time:?} ({}), verified ready in {verify_time:?}",
        match policy {
            Policy::Drm => "drm",
            Policy::Overlay => "overlay",
        },
        ready.clone_method.as_deref().unwrap_or("?")
    );
}

#[test]
fn clone_real_build_drm() {
    real_build(Policy::Drm);
}

#[test]
fn clone_real_build_overlay() {
    real_build(Policy::Overlay);
}
