//! CrossOver detection for the clone core (`runnerCrossover.ts` `detectAllowedCrossover` and `overlayRunnerClone.ts`
//! `detectCrossoverForOverlay`, Phase 97.1-04).
//!
//! The installed `CrossOver.app` is only ever read (D-07). [`detect_crossover`] takes the bin directory the engine's
//! locator found, derives the app and the inner CrossOver root from it, reads the bundle's `CFBundleVersion` through
//! `plutil` and answers what the [`Policy`] allows:
//! - [`Policy::Drm`] allows only a build in [`NTDLL_PATCH_ROWS`](super::patch_table::NTDLL_PATCH_ROWS) whose installed
//!   `ntdll.dll` hashes to that row's clean sha256; anything else is `unsupported-crossover` (D-08, fail closed), and the
//!   cause lists the supported builds;
//! - [`Policy::Overlay`] allows any build shaped like a CrossOver version (`crossover-detect`, no allowlist: D-06 attempts
//!   any CrossOver) and reads no file's content.
//!
//! Both policies refuse a `CrossOver` root that is itself a symlink, before any tool runs (WR-05): `cp` copies a linked
//! source as a link, and every later write into the clone would follow it into the installed tree. A linked parent folder
//! is fine, because `cp` resolves it.
//!
//! Every tool run goes through the [`RunToolPort`]; nothing here spawns a process. A refusal is a [`DetectRefusal`]
//! with a fixed-shape cause (the build and the supported list are the only values in it, never a path, T-28-04).

use std::fs;
use std::path::Path;

use super::fs::{dirname, is_contained, join, sha256_file, stat_regular};
use super::patch_table::{find_ntdll_patch_row, supported_crossover_builds, NtdllPatchRow};
use super::ports::RunToolPort;
use super::{
    is_crossover_build, Policy, CX_ROOT_SUFFIX, MAX_NTDLL_BYTES, NTDLL_REL, RUNNER_TIMEOUTS,
    TOOL_PLUTIL,
};
use crate::head::notices::normalise_cause;
use gamelib_engine::ctx::EngineCtx;

/// What `readCrossoverBundleVersion` read from the app's `Info.plist`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BundleVersion {
    /// A `CFBundleVersion` shaped like a CrossOver build.
    Ok(String),
    /// A value that is not (the raw, trimmed text).
    Invalid(String),
    /// `plutil` failed, timed out or was cancelled.
    Unreadable,
}

/// What the DRM policy found out about the installed `ntdll.dll`: its clean hash and the pinned row that hash earned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NtdllFacts {
    pub clean_sha256: String,
    pub row: &'static NtdllPatchRow<'static>,
}

/// The installed CrossOver, as a policy allows it (`CrossoverAllowed`, and the overlay's `OverlayCrossover`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossoverAllowed {
    /// `<...>/CrossOver.app`.
    pub app_path: String,
    /// `<app>/Contents/SharedSupport/CrossOver`.
    pub cx_root: String,
    /// `<cx_root>/bin`.
    pub bin_dir: String,
    pub crossover_build: String,
    /// The DRM policy's ntdll facts; `None` for the overlay policy, which reads no ntdll.
    pub ntdll: Option<NtdllFacts>,
    /// The builds the allowlist names (the DRM policy; empty for the overlay).
    pub supported_builds: Vec<&'static str>,
}

/// A detection that refused: the step word (`unsupported-crossover` for DRM, `crossover-detect` for the overlay) and the
/// cause, normalised as the TypeScript's step errors are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectRefusal {
    pub step: &'static str,
    pub cause: String,
}

/// What a detection starts from.
#[derive(Debug, Clone, Copy)]
pub struct DetectInput<'a> {
    /// The CrossOver bin directory the engine's locator found, `None` when it found none.
    pub bin_dir: Option<&'a str>,
    /// The app folder, to refuse a CrossOver that sits inside this policy's runners root.
    pub app_folder: Option<&'a Path>,
    /// Whether the host is macOS (`process.platform === 'darwin'`).
    pub is_mac: bool,
}

/// The pinned-table lookup of the DRM policy: the row for a build and the clean sha256 of its `ntdll.dll`. A seam only so a
/// replay can stand a synthetic file in for the vendor's.
pub type FindRow<'a> = &'a (dyn Fn(&str, &str) -> Option<&'static NtdllPatchRow<'static>> + Sync);

/// `readCrossoverBundleVersion`: `CFBundleVersion` of the app at `app_path`.
pub async fn read_crossover_bundle_version(
    tools: &dyn RunToolPort,
    app_path: &str,
    timeout_ms: u64,
) -> BundleVersion {
    let plist = join(&join(app_path, "Contents"), "Info.plist");
    let run = tools
        .run(
            TOOL_PLUTIL,
            vec![
                "-extract".to_string(),
                "CFBundleVersion".to_string(),
                "raw".to_string(),
                "-o".to_string(),
                "-".to_string(),
                plist,
            ],
            timeout_ms,
            None,
        )
        .await;
    if !run.succeeded() {
        return BundleVersion::Unreadable;
    }
    let value = trim_js(&run.stdout);
    if is_crossover_build(value) {
        BundleVersion::Ok(value.to_string())
    } else {
        BundleVersion::Invalid(value.to_string())
    }
}

/// `String.prototype.trim`: JavaScript's whitespace, not Rust's.
fn trim_js(text: &str) -> &str {
    text.trim_matches(crate::head::notices::is_js_space)
}

/// The first `max` UTF-16 units of `text` (`text.slice(0, max)`).
fn slice_units(text: &str, max: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().take(max).collect();
    String::from_utf16_lossy(&units)
}

/// `detectAllowedCrossover` / `detectCrossoverForOverlay` over the pinned table.
pub async fn detect_crossover(
    tools: &dyn RunToolPort,
    policy: Policy,
    input: DetectInput<'_>,
) -> Result<CrossoverAllowed, DetectRefusal> {
    detect_crossover_with(tools, policy, input, &find_ntdll_patch_row).await
}

/// [`detect_crossover`] with the table lookup handed in.
pub async fn detect_crossover_with(
    tools: &dyn RunToolPort,
    policy: Policy,
    input: DetectInput<'_>,
    find_row: FindRow<'_>,
) -> Result<CrossoverAllowed, DetectRefusal> {
    // A refusal is the policy's own step with a cause normalised as the TypeScript's step errors are (the DRM step
    // error and the overlay one cut the cause alike).
    let fail = |cause: String| DetectRefusal {
        step: policy.detect_step(),
        cause: normalise_cause(&cause),
    };
    // The policy that patches the ntdll is the one the allowlist guards, and the one whose refusals name its builds.
    let supported = if policy.patches_ntdll() {
        supported_crossover_builds()
    } else {
        Vec::new()
    };
    let list = supported.join(",");
    let with_list = |what: &str| {
        if policy.patches_ntdll() {
            format!("{what}; supported {list}")
        } else {
            what.to_string()
        }
    };

    if !input.is_mac {
        return Err(fail(
            match policy {
                Policy::Drm => "DRM mode is macOS only",
                Policy::Overlay => "overlay is macOS only",
            }
            .to_string(),
        ));
    }
    let Some(bin_dir) = input.bin_dir.filter(|dir| !dir.is_empty()) else {
        return Err(fail(with_list("CrossOver not found")));
    };
    let Some(root_end) = bin_dir.strip_suffix("/bin") else {
        return Err(fail(with_list("unexpected CrossOver location")));
    };
    if !root_end.ends_with(CX_ROOT_SUFFIX) {
        return Err(fail(with_list("unexpected CrossOver location")));
    }
    let cx_root = dirname(bin_dir);
    let app_path = cx_root[..cx_root.len() - CX_ROOT_SUFFIX.len()].to_string();
    if !app_path.ends_with(".app") {
        return Err(fail(with_list("unexpected CrossOver location")));
    }
    if let Some(runners_root) = input
        .app_folder
        .and_then(|folder| policy.runners_root(folder))
    {
        if cx_root == runners_root || is_contained(&runners_root, &cx_root) {
            return Err(fail(
                match policy {
                    Policy::Drm => "CrossOver path is inside the runners directory",
                    Policy::Overlay => "CrossOver path is inside the overlay runners directory",
                }
                .to_string(),
            ));
        }
    }
    // An `lstat` that fails decides nothing: the version read and the ntdll checks below answer for a missing root.
    if fs::symlink_metadata(&cx_root).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(fail(with_list("CrossOver folder is a symlink")));
    }

    let build = match read_crossover_bundle_version(tools, &app_path, RUNNER_TIMEOUTS.plutil).await
    {
        BundleVersion::Unreadable => return Err(fail("cannot read CrossOver version".to_string())),
        BundleVersion::Invalid(value) => {
            return Err(fail(match policy {
                Policy::Drm => format!("installed {} supported {list}", slice_units(&value, 40)),
                Policy::Overlay => {
                    format!("unrecognised CrossOver version {}", slice_units(&value, 40))
                }
            }))
        }
        BundleVersion::Ok(build) => build,
    };

    if !policy.patches_ntdll() {
        // No allowlist and no patch: any build shaped like a CrossOver's is attempted (D-06), and no file is read.
        debug_assert!(policy.allowed_build(&build, None));
        return Ok(CrossoverAllowed {
            app_path,
            cx_root,
            bin_dir: bin_dir.to_string(),
            crossover_build: build,
            ntdll: None,
            supported_builds: Vec::new(),
        });
    }

    let ntdll = join(&cx_root, NTDLL_REL);
    let sha = stat_regular(Path::new(&ntdll), MAX_NTDLL_BYTES)
        .ok()
        .and_then(|_| sha256_file(Path::new(&ntdll)).ok());
    let Some(sha) = sha else {
        return Err(fail(format!(
            "cannot read CrossOver ntdll for {build}; supported {list}"
        )));
    };
    let Some(row) = find_row(&build, &sha) else {
        return Err(fail(if supported.contains(&build.as_str()) {
            format!(
                "installed {build} has an unrecognised ntdll ({}); supported {list}",
                &sha[..12]
            )
        } else {
            format!("installed {build} supported {list}")
        }));
    };
    Ok(CrossoverAllowed {
        app_path,
        cx_root,
        bin_dir: bin_dir.to_string(),
        crossover_build: build,
        ntdll: Some(NtdllFacts {
            clean_sha256: sha,
            row,
        }),
        supported_builds: supported,
    })
}

/// The bin directory of the installed CrossOver, as the engine's locator finds it (`defaultResolveBinDir`: the TypeScript
/// asked Rust for this very answer). `None` when no CrossOver is installed.
pub async fn resolve_crossover_root(ctx: &EngineCtx) -> Option<String> {
    ctx.crossover_locator.resolve_bin_dir(ctx, &[]).await
}

#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gamelib_core::process::BoxFuture;

    use super::super::ports::ToolRun;
    use super::*;

    const BUILD: &str = "26.3.0.39832";
    const ROOT: &str = "Applications/CrossOver.app/Contents/SharedSupport/CrossOver";

    /// A `plutil` that answers a build, and counts the tools run.
    #[derive(Default)]
    struct Plutil {
        runs: AtomicUsize,
    }

    impl RunToolPort for Plutil {
        fn run(
            &self,
            _tool: &str,
            _args: Vec<String>,
            _timeout_ms: u64,
            _cancel_id: Option<String>,
        ) -> BoxFuture<ToolRun> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { ToolRun::done(BUILD) })
        }

        fn cancel(&self, _cancel_id: &str) {}
    }

    /// A scratch directory with an installed CrossOver's `bin` under [`ROOT`].
    fn installed() -> (tempfile::TempDir, PathBuf) {
        let scratch = tempfile::tempdir().expect("a scratch folder");
        let root = fs::canonicalize(scratch.path()).expect("a real path");
        fs::create_dir_all(root.join(ROOT).join("bin")).expect("make the tree");
        (scratch, root)
    }

    /// Moves `from` out of the way and links it back.
    fn link_in_place(root: &Path, from: &str) {
        let at = root.join(from);
        let moved = root.join("Elsewhere").join(at.file_name().expect("a name"));
        fs::create_dir_all(moved.parent().expect("a parent")).expect("make a directory");
        fs::rename(&at, &moved).expect("move it");
        symlink(&moved, &at).expect("link it back");
    }

    async fn detect(
        tools: &Plutil,
        policy: Policy,
        root: &Path,
    ) -> Result<CrossoverAllowed, DetectRefusal> {
        let bin = root.join(ROOT).join("bin").to_string_lossy().into_owned();
        let input = DetectInput {
            bin_dir: Some(&bin),
            app_folder: None,
            is_mac: true,
        };
        detect_crossover(tools, policy, input).await
    }

    #[tokio::test]
    async fn a_linked_crossover_root_is_refused_before_any_tool_runs() {
        let (_scratch, root) = installed();
        link_in_place(&root, ROOT);
        for (policy, step) in [
            (Policy::Drm, "unsupported-crossover"),
            (Policy::Overlay, "crossover-detect"),
        ] {
            let tools = Plutil::default();
            let refusal = detect(&tools, policy, &root)
                .await
                .expect_err("a linked root is refused");
            assert_eq!(refusal.step, step);
            assert!(
                refusal.cause.starts_with("CrossOver folder is a symlink"),
                "{}",
                refusal.cause
            );
            assert!(!refusal.cause.contains('/'), "{}", refusal.cause);
            if policy == Policy::Drm {
                for build in supported_crossover_builds() {
                    assert!(refusal.cause.contains(build), "{}", refusal.cause);
                }
            }
            assert_eq!(tools.runs.load(Ordering::SeqCst), 0, "no tool ran");
        }
    }

    #[tokio::test]
    async fn a_linked_parent_folder_is_still_allowed() {
        let (_scratch, root) = installed();
        link_in_place(&root, "Applications/CrossOver.app");
        let found = detect(&Plutil::default(), Policy::Overlay, &root)
            .await
            .expect("a real root behind a linked app is allowed");
        assert_eq!(found.crossover_build, BUILD);
    }

    #[tokio::test]
    async fn a_missing_root_is_still_allowed_for_the_overlay() {
        let scratch = tempfile::tempdir().expect("a scratch folder");
        detect(&Plutil::default(), Policy::Overlay, scratch.path())
            .await
            .expect("the overlay policy reads no file");
    }
}
