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
//! **The overlay arms (97.2-02, then 97.2-03 and 97.2-05, `overlay_real_*`).** They are part of this same declared, read-only
//! real-profile arm: they read Mac Steam's install (its `Contents/MacOS` dylibs, its `console_log.txt`), the shim
//! `pnpm build-steam-bridge` built under `public/bin/<arch>/darwin`, and GameLib's own overlay clone, and write nothing.
//! The real `HOME` is read inside the named `overlay_real_*` tests only, and no test of theirs opens a path for writing
//! (the plan's acceptance grep for a file-create or write call over this file is how that is kept honest). A
//! missing input skips with one path-free line, and fails under `GAMELIB_REQUIRE_REAL_CROSSOVER=1`.
//!
//! The detour payload is `build/steamclient-layer/steamclient-layer-cx<build>/detour-cx<build>.bin` under the repo root.
//! `/build` is gitignored, so a fresh worktree links `build/steamclient-layer` to the main checkout's copy.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::global;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_proc::spec::SpecProcRunner;
use gamelib_steambridge::bottled::waiting::{parse_stamped, read_tail, LocalZone};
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
use gamelib_steambridge::drm::launch::mac_steam_client_dir;
use gamelib_steambridge::drm::paths::{build_drm_paths, steamclient_layer_component_id};
use gamelib_steambridge::overlay::attach_watch::{
    find_overlay_attach, mac_steam_console_log_path, TAIL_BYTES,
};
use gamelib_steambridge::overlay::inputs::check_overlay_inputs;
use gamelib_steambridge::overlay::prepare::{
    prepare_overlay_launch, OverlayContext, OverlayEnv, OverlayPrepareCtx,
};
use gamelib_steambridge::overlay::seam::OverlayDylibs;
use gamelib_steambridge::overlay::steps::{OverlayStepsParts, ProdOverlaySteps};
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
// The overlay arm (97.2-02): the input checks over Mac Steam's real dylibs and the built shim
// ---------------------------------------------------------------------------------------------

/// The directory `public/bin/<arch>/darwin` names for this build's CPU (`aarch64` is `arm64`, `x86_64` is `x64`, as the shim
/// build script lays them out), under the repo root.
fn built_shim_dir() -> PathBuf {
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    };
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("public/bin")
        .join(arch)
        .join("darwin")
}

/// `checkOverlayInputs` over what is really there: Mac Steam's `Contents/MacOS` (its two injected dylibs, reached the way the
/// real install is, through links or not) and the shim `pnpm build-steam-bridge` built. Read-only: only `metadata` calls.
/// A missing input is a skip with one path-free line, or a failure under `GAMELIB_REQUIRE_REAL_CROSSOVER=1`.
#[test]
fn overlay_real_inputs_pass_on_the_real_steam_install() {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        clone_input_missing("HOME");
        return;
    };
    let steam_dir = mac_steam_client_dir(&home);
    let shim = built_shim_dir().join("overlay_shim.dylib");
    for (word, path) in [
        (
            "steam-dylibs: steamloader.dylib",
            steam_dir.join("steamloader.dylib"),
        ),
        (
            "steam-dylibs: gameoverlayrenderer.dylib",
            steam_dir.join("gameoverlayrenderer.dylib"),
        ),
        ("built overlay shim", shim.clone()),
    ] {
        if fs::metadata(&path).is_err() {
            clone_input_missing(word);
            return;
        }
    }
    check_overlay_inputs(&shim, &steam_dir).unwrap_or_else(|e| {
        panic!(
            "the overlay input check refused the real inputs at step `{}`: {}",
            e.step.as_str(),
            e.cause
        )
    });
}

// ---------------------------------------------------------------------------------------------
// The overlay preparation arm (97.2-05): the production steps over the operator's own overlay clone
// ---------------------------------------------------------------------------------------------

/// `prepare_overlay_launch` over what is really on this Mac, through the production steps: the real CrossOver locator, the
/// real overlay clone (verified, not built), Mac Steam's two real dylibs and the shim `pnpm build-steam-bridge` built. The
/// answer is the clone as a cache hit and the `CX_ENV` tokens built from real paths.
///
/// **Read-only (T-97.2-21).** The tool port is [`ReadOnlyTools`]: only `plutil -extract`, `codesign -d` and `ps` reach the
/// real runner, every other tool is refused and counted, and the test fails if one was asked for. No path is opened for writing
/// here, the clone's marker keeps its modification time, the wineserver end goes to a bottle engine that refuses every op (the
/// preparation makes none), and the probe and the input experiment are never armed (the three process variables are not read).
/// A missing input is a skip with one path-free line, or a failure under `GAMELIB_REQUIRE_REAL_CROSSOVER=1`.
#[test]
fn overlay_real_prepare_reuses_the_real_clone() {
    let Some(real) = RealPorts::open() else {
        return;
    };
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        clone_input_missing("HOME");
        return;
    };
    let dylibs = OverlayDylibs::under(&built_shim_dir());
    let steam_dir = mac_steam_client_dir(&home);
    for (word, path) in [
        (
            "steam-dylibs: steamloader.dylib",
            steam_dir.join("steamloader.dylib"),
        ),
        (
            "steam-dylibs: gameoverlayrenderer.dylib",
            steam_dir.join("gameoverlayrenderer.dylib"),
        ),
        ("built overlay shim", dylibs.shim.clone()),
        ("built overlay input", dylibs.input.clone()),
    ] {
        if fs::metadata(&path).is_err() {
            clone_input_missing(word);
            return;
        }
    }
    let Some(crossover) = real.detect(Policy::Overlay) else {
        return;
    };
    let runners_root = Policy::Overlay
        .runners_root(&real.app_folder)
        .expect("the overlay runners root");
    let runner_dir = format!("{runners_root}/crossover-{}", crossover.crossover_build);
    let marker = Path::new(&runner_dir).join("gamelib-runner.json");
    let Ok(marker_before) = fs::metadata(&marker).and_then(|m| m.modified()) else {
        clone_input_missing("overlay runner clone");
        return;
    };

    let tools = Arc::new(ReadOnlyTools {
        inner: ProdRunTool::new(Arc::clone(&real.ctx)),
        refused: std::sync::Mutex::new(Vec::new()),
        allowed: std::sync::atomic::AtomicUsize::new(0),
    });
    let recorder = common::overlay_steps::Recorder::new();
    let catalog = gamelib_i18n::Catalog::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales"),
        "en",
    );
    let settings: Arc<dyn gamelib_steambridge::head::ports::SettingsSource> =
        Arc::new(common::overlay_steps::FixedSource {
            global: serde_json::json!({}),
            crossover: None,
        });
    let runners = Arc::new(gamelib_steambridge::head::settings::RunnerRegistry::new());
    let steps = ProdOverlaySteps::new(OverlayStepsParts {
        engine: Arc::clone(&real.ctx),
        known_fix: Arc::new(gamelib_knownfix::ctx::KnownFixCtx::new(
            Arc::clone(&real.ctx),
            None,
            "https://relay.test",
            "0.0.0",
        )),
        settings: settings.clone(),
        runners: runners.clone(),
        bottle: gamelib_steambridge::bottle::BottleCtx::new(
            Arc::new(NoEngineOps),
            home.clone(),
            global().clone(),
        ),
    });
    let ctx = OverlayPrepareCtx {
        context: OverlayContext {
            platform: "darwin".to_string(),
            app_folder: real.app_folder.clone(),
            user_home: home.clone(),
            shim: dylibs.shim.clone(),
            input_dylib: dylibs.input.clone(),
            probe_dylib: dylibs.input_probe.clone(),
            env: OverlayEnv::default(),
        },
        steps: Arc::new(steps),
        notices: common::overlay_steps::RecordingNotices::new(recorder.clone(), catalog),
        state: common::overlay_steps::RecordingOverlayState::new(recorder, &[]),
        runners,
        settings,
        tools: tools.clone(),
        flights: Arc::new(RunnerFlights::new()),
        shutdown: global().clone(),
        clock: Arc::new(system_clock_ms),
        partial_suffix: None,
    };

    let (ready, tokens) = real
        .rt
        .block_on(prepare_overlay_launch(&ctx, "206060", None, None))
        .unwrap_or_else(|failure| {
            panic!(
                "the production preparation did not reuse the real clone: {}",
                match failure {
                    gamelib_steambridge::overlay::prepare::PrepareFailure::Step(error) =>
                        format!("step `{}`: {}", error.step.as_str(), error.cause),
                    gamelib_steambridge::overlay::prepare::PrepareFailure::Cancelled =>
                        "cancelled".to_string(),
                }
            )
        });
    assert_eq!(ready.source, RunnerSource::Cache, "reused, not built");
    assert_eq!(ready.runner_dir, runner_dir);
    assert_eq!(ready.crossover_build, crossover.crossover_build);

    let carried = tokens.join(" ");
    let dyld = tokens
        .iter()
        .find(|t| t.starts_with("DYLD_INSERT_LIBRARIES='"))
        .expect("the tokens carry DYLD_INSERT_LIBRARIES");
    for part in [
        dylibs.shim.to_string_lossy().into_owned(),
        steam_dir
            .join("steamloader.dylib")
            .to_string_lossy()
            .into_owned(),
        steam_dir
            .join("gameoverlayrenderer.dylib")
            .to_string_lossy()
            .into_owned(),
    ] {
        assert!(
            dyld.contains(&part),
            "DYLD_INSERT_LIBRARIES names a real dylib: {part}"
        );
    }
    assert!(
        dyld.find(&*dylibs.shim.to_string_lossy()) < dyld.find("steamloader.dylib"),
        "the shim is first"
    );
    assert!(carried.contains("SteamAppId=206060"));

    // Nothing but read-only tools was asked for, and the clone was not touched.
    assert!(
        tools
            .refused
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty(),
        "a tool other than a read-only one was asked for: {:?}",
        tools.refused.lock().unwrap_or_else(|e| e.into_inner())
    );
    assert!(
        tools.allowed.load(std::sync::atomic::Ordering::SeqCst) > 0,
        "the verify ran its read-only tools"
    );
    let marker_after = fs::metadata(&marker)
        .and_then(|m| m.modified())
        .expect("the marker's modification time");
    assert_eq!(marker_before, marker_after, "the marker was not touched");
}

// ---------------------------------------------------------------------------------------------
// The overlay attach arm (97.2-03): the attach pattern over the operator's own Mac Steam console log
// ---------------------------------------------------------------------------------------------

/// UTC: the arm reads the stamps with cutoff `0`, so no stamp is excluded and the zone cannot matter.
struct Utc;

impl LocalZone for Utc {
    fn offset_secs(&self, _unix_secs: i64) -> i64 {
        0
    }
}

/// The window the Open Question 3 count looks back over: a launch's attach is watched for 10 s (30 s on a DRM clone), so
/// another game's attach this close before it is one the first-line-wins rule could credit to the wrong launch.
const OVERLAP_WINDOW_MS: i64 = 60_000;

/// Every `GameOverlay: started` line of Mac Steam's own `console_log.txt` parses with both pids, and the watch's bounded
/// tail answers the first of them. Read-only: the log is read with `fs::read` and never opened for writing, and only counts
/// are printed (never a line or a path, T-28-04). A missing log is a skip with one path-free line, or a failure under
/// `GAMELIB_REQUIRE_REAL_CROSSOVER=1`.
///
/// The same pass answers part of RESEARCH Open Question 3 (does the first-line-wins rule credit another game's attach to
/// a launch?): it counts the attach lines that have an attach line of a different `game process` pid stamped at most 60 s
/// before them. The count is the cases where the preference by `game_pid` would change the answer; whether the session
/// monitor's matched pid equals Steam's `game process` pid is not in any GameLib log, so that half is the 97.3 live gate's.
#[test]
fn overlay_real_attach_pattern_matches_the_operators_console_log() {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        clone_input_missing("HOME");
        return;
    };
    let log_path = mac_steam_console_log_path(&home);
    let Ok(bytes) = fs::read(&log_path) else {
        clone_input_missing("Mac Steam console log");
        return;
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = 0usize;
    let mut matched = 0usize;
    let mut unmatched = 0usize;
    // `(stamp ms read as UTC, game pid)` of each attach line, in file order.
    let mut attaches: Vec<(i64, u64)> = Vec::new();
    for line in text.lines().filter(|l| l.contains("GameOverlay: started")) {
        lines += 1;
        match find_overlay_attach(line, 0, None, &Utc) {
            Some(found) if found.overlay_pid != 0 && found.game_pid != 0 => {
                matched += 1;
                if let Some((ms, _)) = parse_stamped(line, 0) {
                    attaches.push((ms, found.game_pid));
                }
            }
            _ => unmatched += 1,
        }
    }
    let mut overlapping = 0usize;
    for (i, (ms, pid)) in attaches.iter().enumerate() {
        if attaches[..i]
            .iter()
            .any(|(earlier, other)| ms - earlier <= OVERLAP_WINDOW_MS && other != pid)
        {
            overlapping += 1;
        }
    }
    common::print_line(&format!(
        "overlay attach real arm: {lines} GameOverlay-started lines, {matched} matched with both pids, {unmatched} not; \
         {overlapping} of {matched} have an attach of a different game process at most 60 s before"
    ));
    assert_eq!(
        unmatched, 0,
        "{unmatched} of {lines} real GameOverlay-started lines did not parse with both pids"
    );

    // The bounded tail the watch reads answers the first attach line it holds (the tail's first line may be cut).
    let tail = read_tail(&log_path, TAIL_BYTES);
    let first_in_tail = tail
        .split('\n')
        .find_map(|line| find_overlay_attach(line, 0, None, &Utc));
    assert_eq!(
        find_overlay_attach(&tail, 0, None, &Utc),
        first_in_tail,
        "the tail's answer is its first attach line"
    );
    common::print_line(&format!(
        "overlay attach real arm: the {TAIL_BYTES}-byte tail holds an attach line: {}",
        first_in_tail.is_some()
    ));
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

// ---------------------------------------------------------------------------------------------
// The prefetch arm (97.1-11): the Rust verifiers over a copy of this Mac's warm DRM caches
// ---------------------------------------------------------------------------------------------

#[cfg(unix)]
/// Grim Dawn: a SteamStub title, the one the research measured the warm caches with.
const GRIM_DAWN: &str = "219990";

#[cfg(unix)]
/// Every log line the test binary's tests produce, so the prefetch's `ready` line can be read back.
static LOG_LINES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

#[cfg(unix)]
struct LineCapture;

#[cfg(unix)]
impl log::Log for LineCapture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        LOG_LINES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(record.args().to_string());
    }
    fn flush(&self) {}
}

#[cfg(unix)]
fn capture_logs() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        static CAPTURE: LineCapture = LineCapture;
        let _ = log::set_logger(&CAPTURE);
        log::set_max_level(log::LevelFilter::Info);
    });
}

/// The tool port of the prefetch's real arm: only the read-only argv the verifiers need reach the real `run_tool`
/// (`plutil -extract`, `codesign -d` and `-dv`, `ps`); everything else (`cp`, `xattr -d`, `codesign --force`,
/// `--remove-signature`, any other argv) is counted as refused and spawns nothing.
struct ReadOnlyTools {
    inner: ProdRunTool,
    refused: std::sync::Mutex<Vec<String>>,
    allowed: std::sync::atomic::AtomicUsize,
}

impl ReadOnlyTools {
    fn allows(tool: &str, args: &[String]) -> bool {
        let name = Path::new(tool)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let has = |flag: &str| args.iter().any(|a| a == flag);
        match name {
            "plutil" => has("-extract"),
            "ps" => true,
            "codesign" => {
                (has("-d") || has("-dv") || has("-dvv") || has("-dvvv"))
                    && !has("--force")
                    && !has("-f")
                    && !has("--remove-signature")
                    && !has("-s")
            }
            _ => false,
        }
    }
}

impl gamelib_steambridge::clone::ports::RunToolPort for ReadOnlyTools {
    fn run(
        &self,
        tool: &str,
        args: Vec<String>,
        timeout_ms: u64,
        cancel_id: Option<String>,
    ) -> gamelib_core::process::BoxFuture<gamelib_steambridge::clone::ports::ToolRun> {
        if !ReadOnlyTools::allows(tool, &args) {
            // Only the program's name is kept: no argument, no path.
            let name = Path::new(tool)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("?")
                .to_string();
            self.refused
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(name);
            return Box::pin(async {
                gamelib_steambridge::clone::ports::ToolRun {
                    refused: true,
                    ..Default::default()
                }
            });
        }
        self.allowed
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        gamelib_steambridge::clone::ports::RunToolPort::run(
            &self.inner,
            tool,
            args,
            timeout_ms,
            cancel_id,
        )
    }
}

#[cfg(unix)]
/// The network ports of the prefetch's real arm: every call is refused and counted.
#[derive(Default)]
struct NoNetwork {
    calls: std::sync::atomic::AtomicUsize,
}

#[cfg(unix)]
impl gamelib_steambridge::drm::valve_client::ValveNet for NoNetwork {
    fn get(
        &self,
        _url: &str,
        _max_bytes: u64,
    ) -> gamelib_core::process::BoxFuture<
        Result<Vec<u8>, gamelib_steambridge::drm::valve_client::NetCode>,
    > {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async { Err(gamelib_steambridge::drm::valve_client::NetCode::Connect) })
    }

    fn download(
        &self,
        _url: &str,
        _dest: &Path,
        _max_bytes: u64,
    ) -> gamelib_core::process::BoxFuture<
        Result<
            gamelib_steambridge::drm::valve_client::Downloaded,
            gamelib_steambridge::drm::valve_client::NetCode,
        >,
    > {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async { Err(gamelib_steambridge::drm::valve_client::NetCode::Connect) })
    }
}

#[cfg(unix)]
impl gamelib_steambridge::drm::component::ComponentFetch for NoNetwork {
    fn get(
        &self,
        _url: &str,
        _max_bytes: u64,
    ) -> gamelib_core::process::BoxFuture<Result<Vec<u8>, &'static str>> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async { Err("network") })
    }
}

/// The bridge engine of the bottle context: a prefetch runs no engine op, so every one is refused.
struct NoEngineOps;

impl gamelib_steambridge::ports::BridgeEngine for NoEngineOps {
    fn op(&self, _op: &str, _args: serde_json::Value) -> Result<serde_json::Value, String> {
        Err("steambridge:prefetch-no-engine-ops".to_string())
    }
}

/// Copies `from` to `to`: a file by `std::fs::copy` (an APFS clone on macOS), a link by `symlink` to the same target, a
/// directory by recursion. `from` is only read.
#[cfg(unix)]
fn copy_tree(from: &Path, to: &Path) {
    let meta = fs::symlink_metadata(from).expect("stat a cache entry");
    if meta.file_type().is_symlink() {
        let target = fs::read_link(from).expect("read a link");
        std::os::unix::fs::symlink(target, to).expect("create the link in the copy");
    } else if meta.is_dir() {
        fs::create_dir_all(to).expect("create a directory in the copy");
        for entry in fs::read_dir(from).expect("list a cache directory") {
            let entry = entry.expect("a cache entry");
            copy_tree(&entry.path(), &to.join(entry.file_name()));
        }
    } else {
        fs::copy(from, to).expect("copy a cache file");
    }
}

#[cfg(unix)]
/// The ready line of the newest prefetch of `app_id` the log holds.
fn ready_line_of(app_id: &str) -> Option<String> {
    let prefix = format!("drm prefetch: appId {app_id} ready ");
    LOG_LINES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .rev()
        .find(|line| line.starts_with(&prefix))
        .cloned()
}

/// 97.1-11 (T-97.1-43, D-15): the Rust prefetch over a copy of this Mac's warm DRM caches answers `ok` with the source `cache`
/// for the component, the runner and the Valve client. It makes no network call and runs no write tool, which proves the Rust
/// verifiers read the TypeScript-written markers and caches, so the switch costs no re-download. The operator's own tree is
/// only read: the three cache directories are copied into a temporary app folder (an APFS clone) and the original is never
/// opened for writing. Only runs under `GAMELIB_REQUIRE_REAL_CROSSOVER=1`.
#[cfg(unix)]
#[test]
fn prefetch_real_warm_cache() {
    use gamelib_steambridge::drm::prefetch::{
        run_prefetch, PrefetchArgs, PrefetchCtx, PrefetchStatus,
    };
    use gamelib_steambridge::drm::steps::{ProdDrmParts, ProdDrmSteps};

    if !require_real_crossover() {
        eprintln!(
            "skipped: the prefetch warm-cache arm runs only under {REQUIRE_VAR}=1 (it copies this Mac's DRM caches)"
        );
        return;
    }
    capture_logs();
    let Some(real_folder) = real_app_folder().filter(|dir| dir.is_dir()) else {
        clone_input_missing("app folder");
        return;
    };
    let source_drm = real_folder.join("steam-bridge").join("drm");
    for cache in ["component", "runners", "valve-client"] {
        if !source_drm.join(cache).is_dir() {
            clone_input_missing("warm DRM cache");
            return;
        }
    }

    // The copy: the three caches into a temporary app folder.
    let real = RealPorts::open_temp_app();
    let copy_drm = real.app_folder.join("steam-bridge").join("drm");
    fs::create_dir_all(&copy_drm).expect("the copy's drm root");
    for cache in ["component", "runners", "valve-client"] {
        copy_tree(&source_drm.join(cache), &copy_drm.join(cache));
    }

    // The production steps over the real engine, with read-only tools and no network.
    let shutdown = gamelib_core::shutdown::Shutdown::new();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let tools = Arc::new(ReadOnlyTools {
        inner: ProdRunTool::new(Arc::clone(&real.ctx)),
        refused: std::sync::Mutex::new(Vec::new()),
        allowed: std::sync::atomic::AtomicUsize::new(0),
    });
    let net = Arc::new(NoNetwork::default());
    let bottle = gamelib_steambridge::bottle::BottleCtx::new(
        Arc::new(NoEngineOps),
        home.clone(),
        shutdown.clone(),
    );
    let mut parts = ProdDrmParts::over_engine(
        Arc::clone(&real.ctx),
        Arc::new(gamelib_steambridge::drm::ports::ProdWineReg::new(
            || None,
            gamelib_wine::wine_cmd::WineHost::default,
            shutdown.clone(),
        )),
        Arc::new(gamelib_steambridge::drm::ports::ProdBottleProc::new(
            tools.clone(),
            bottle.clone(),
            gamelib_steambridge::bottle::BottleFacts::default,
        )),
        Arc::new(gamelib_steambridge::drm::ports::ProdDepotSelect::new(
            || None,
            shutdown.clone(),
        )),
        bottle,
        gamelib_steambridge::bottle::BottleFacts::default,
        Arc::new(gamelib_steambridge::head::prod::ProdSettingsSource::new(
            {
                let engine = Arc::clone(&real.ctx);
                move || Some(Arc::clone(&engine))
            },
            gamelib_engine::config::SettingsFacts::default,
        )),
        home,
        shutdown.clone(),
    );
    parts.tools = tools.clone();
    parts.component_fetch = net.clone();
    parts.valve_net = net.clone();
    let steps = ProdDrmSteps::new(parts);

    let notices = common::drm_setup::RecordingNotices::default();
    let ctx = PrefetchCtx {
        steps: &steps,
        notices: &notices,
        shutdown: &shutdown,
        app_folder: &real.app_folder,
    };
    let began = std::time::Instant::now();
    let reply = real.rt.block_on(run_prefetch(
        &ctx,
        PrefetchArgs {
            app_id: GRIM_DAWN.to_string(),
            drm_wrapper: Some("steamstub".to_string()),
            ceg_markers: Vec::new(),
        },
    ));
    let took = began.elapsed();

    assert_eq!(
        reply.status,
        PrefetchStatus::Ok,
        "the warm caches were refused: {reply:?}"
    );
    let line = ready_line_of(GRIM_DAWN).expect("the prefetch logged its ready line");
    for source in ["component=cache", "runner=cache", "valve=cache"] {
        assert!(line.contains(source), "{source} expected: {line}");
    }
    assert_eq!(
        net.calls.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "a warm cache makes no network call"
    );
    assert!(
        tools.refused.lock().unwrap().is_empty(),
        "a warm cache runs no write tool: {:?}",
        tools.refused.lock().unwrap()
    );
    // A cache hit still reads: the tools that ran were the read-only ones.
    assert!(
        tools.allowed.load(std::sync::atomic::Ordering::SeqCst) > 0,
        "the verifiers read through the tool port"
    );
    // No progress frame: nothing was fetched or cloned.
    assert!(notices.statuses.lock().unwrap().is_empty());
    assert!(shutdown.drain(std::time::Duration::ZERO).is_empty());
    eprintln!("prefetch_real_warm_cache: ok from cache in {took:?}");
}
