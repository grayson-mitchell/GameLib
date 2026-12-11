//! The two wipe steps of the sign-out (`user.ts` 263-646): the storage step and the cookie step, ported statement for
//! statement. Both drive the shell's login window through [`gamelib_core::login_window::LoginWindow`].
//!
//! ORDER IS LOAD-BEARING (`epic-cookie-clear-read-divergence`): the storage step runs first and the cookie step last. Web
//! storage is origin-scoped, so the storage step has to load a real document from Epic's own origin, and Epic answers that
//! load by setting cookies; the cookie sweep, and its closing verification, are what clean up after it.
//!
//! A cookie value is never logged or formatted: the core cookie types have no `Debug`, and the lines below carry counts,
//! verdict words and host names only (T-91.1-15).
//!
//! Where the TS logged or threw a JavaScript `Error` raised by the seam, Rust names the seam's fixed word instead
//! (`golden/logout/deltas.json`, `legendary-window-error-fixed-word`).

use std::time::Duration;

use gamelib_core::login_window::LoginWindowError;
use gamelib_log::Level;
use tokio_util::sync::CancellationToken;

use super::{
    standard_browser_user_agent, COOKIE_HANDLE_ORIGIN, EPIC_COOKIE_CLEAR_NO_WINDOW_LABEL,
    EPIC_COOKIE_HOSTS, EPIC_LOGIN_ORIGIN,
};
use crate::ctx::{LegendaryCtx, Platform};

/// How long a close may take once the app is shutting down: inside the exit budget's drain share.
const CLOSE_BOUND: Duration = Duration::from_millis(2_000);

/// Why a wipe step did not complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepError {
    /// The login window failed; the text is the seam's fixed word.
    Window(&'static str),
    /// The step's own verdict (a clear that removed nothing, a residual cookie): the TS message.
    Failed(String),
    /// The app began shutting down.
    Cancelled,
}

impl StepError {
    /// The text a log line or the op's answer carries.
    pub fn text(&self) -> String {
        match self {
            StepError::Window(word) => (*word).to_string(),
            StepError::Failed(text) => text.clone(),
            StepError::Cancelled => "cancelled".to_string(),
        }
    }
}

impl From<LoginWindowError> for StepError {
    fn from(error: LoginWindowError) -> StepError {
        StepError::Window(error.0)
    }
}

/// Races one window call against the shutdown token. The call was made when its future was created; a cancelled token
/// drops the pending future.
async fn race<T>(
    token: &CancellationToken,
    call: gamelib_core::login_window::LoginFuture<T>,
) -> Result<T, StepError> {
    tokio::select! {
        biased;
        _ = token.cancelled() => Err(StepError::Cancelled),
        done = call => done.map_err(StepError::from),
    }
}

/// `CookieReadVerdict`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    SupportedNonEmpty,
    SupportedButEmpty,
    UnsupportedOrError,
    Undecidable,
}

impl Verdict {
    pub fn text(self) -> &'static str {
        match self {
            Verdict::SupportedNonEmpty => "SUPPORTED_NONEMPTY",
            Verdict::SupportedButEmpty => "SUPPORTED_BUT_EMPTY",
            Verdict::UnsupportedOrError => "UNSUPPORTED_OR_ERROR",
            Verdict::Undecidable => "UNDECIDABLE",
        }
    }
}

/// `classifyCookieRead`: a read that threw is unsupported; a non-empty jar proves the channel; an empty one is only a real
/// "empty" when the channel proved itself earlier.
pub fn classify_cookie_read(total: Option<u64>, ever_proved_live: bool) -> Verdict {
    match total {
        None => Verdict::UnsupportedOrError,
        Some(total) if total > 0 => Verdict::SupportedNonEmpty,
        Some(_) if ever_proved_live => Verdict::SupportedButEmpty,
        Some(_) => Verdict::Undecidable,
    }
}

/// `clearEpicStorage`: the origin-scoped web-storage clear. The shell opens and closes its own hidden window for it.
/// Only counts are logged.
pub async fn clear_storage_step(
    ctx: &LegendaryCtx,
    token: &CancellationToken,
) -> Result<(), StepError> {
    if !ctx.has_login_window() {
        return Err(StepError::Window("no-window"));
    }
    let user_agent = standard_browser_user_agent(ctx.user_agent_fallback());
    let report = race(
        token,
        ctx.login_window()
            .clear_storage(EPIC_LOGIN_ORIGIN.to_string(), user_agent),
    )
    .await?;
    ctx.log(
        Level::Info,
        &format!(
            "Legendary logout: cleared storage \u{2014} localStorage={}, sessionStorage={}, indexedDB={}, caches={}, serviceWorkers={}",
            report.local_storage.text(),
            report.session_storage.text(),
            report.indexed_db.text(),
            report.caches.text(),
            report.service_workers.text()
        ),
    );
    Ok(())
}

/// `HostCookieCensus`.
struct Census {
    /// The unfiltered jar size at this read, `None` when the read itself failed.
    jar_total: Option<u64>,
    /// The cookies whose own domain is the host or a subdomain of it.
    matched: u64,
    /// `classifyCookieRead` over the jar-wide total (the log-facing verdict).
    verdict: Verdict,
}

impl Census {
    fn side(&self) -> String {
        match self.jar_total {
            None => format!(
                "total=unavailable, matched=unavailable, verdict={}",
                self.verdict.text()
            ),
            Some(total) => format!(
                "total={total}, matched={}, verdict={}",
                self.matched,
                self.verdict.text()
            ),
        }
    }
}

/// `readHostCensus`: a failing read never blocks the clear (the census is evidence about it), so it is a warning and an
/// unavailable census. A cancellation is not a failed read.
async fn read_census(
    ctx: &LegendaryCtx,
    token: &CancellationToken,
    label: &str,
    host: &str,
    ever_proved_live: &mut bool,
) -> Result<Census, StepError> {
    let call =
        ctx.login_window()
            .cookies_for_domain(label.to_string(), host.to_string(), Vec::new());
    match race(token, call).await {
        Ok(read) => {
            if read.total > 0 {
                *ever_proved_live = true;
            }
            Ok(Census {
                jar_total: Some(read.total),
                matched: read.matched.len() as u64,
                verdict: classify_cookie_read(Some(read.total), *ever_proved_live),
            })
        }
        Err(StepError::Cancelled) => Err(StepError::Cancelled),
        Err(error) => {
            ctx.log(
                Level::Warning,
                &format!(
                    "Legendary logout: {host} cookie census read failed (non-fatal, evidence unavailable for this side): {}",
                    error.text()
                ),
            );
            Ok(Census {
                jar_total: None,
                matched: 0,
                verdict: classify_cookie_read(None, *ever_proved_live),
            })
        }
    }
}

struct HostRecord {
    host: &'static str,
    before: Census,
    deleted: u64,
}

/// `clearEpicCookies`: the per-host census before, the clear, the census after, the fatality verdicts and the closing
/// verification sweep. On macOS no window is opened (the no-window label makes the shell use the default data store);
/// elsewhere one hidden window carries the cookie store and is closed whatever the sweep did.
pub async fn clear_cookies_step(
    ctx: &LegendaryCtx,
    token: &CancellationToken,
) -> Result<(), StepError> {
    // `loginWindowSeam.getOrThrow()` is the first thing the step does: with no window it fails before any window call.
    if !ctx.has_login_window() {
        return Err(StepError::Window("no-window"));
    }
    let mac = ctx.platform == Platform::Mac;
    let label = if mac {
        EPIC_COOKIE_CLEAR_NO_WINDOW_LABEL.to_string()
    } else {
        race(
            token,
            ctx.login_window().open(
                COOKIE_HANDLE_ORIGIN.to_string(),
                false,
                standard_browser_user_agent(ctx.user_agent_fallback()),
            ),
        )
        .await?
    };
    let swept = sweep(ctx, token, &label).await;
    // Closed unconditionally, even when the sweep failed or the app is shutting down, so no hidden window leaks. Not
    // raced against the token (a cancelled token would skip it), but bounded. Skipped on macOS, where none was opened.
    if !mac {
        let closed =
            tokio::time::timeout(CLOSE_BOUND, ctx.login_window().close(label.clone())).await;
        let failure = match closed {
            Ok(Ok(_)) => None,
            Ok(Err(error)) => Some(error.0),
            Err(_) => Some("timeout"),
        };
        if let Some(word) = failure {
            ctx.log(
                Level::Warning,
                &format!("Legendary logout: cookie-clear window close failed (non-fatal): {word}"),
            );
        }
    }
    swept
}

async fn sweep(
    ctx: &LegendaryCtx,
    token: &CancellationToken,
    label: &str,
) -> Result<(), StepError> {
    // Shared by the whole sweep, as one flag: it proves the read channel itself works, which is a property of the
    // channel and not of one host's content.
    let mut ever_proved_live = false;
    let host_count = EPIC_COOKIE_HOSTS.len();
    let mut total: u64 = 0;
    let mut per_domain: Vec<String> = Vec::new();
    let mut records: Vec<HostRecord> = Vec::new();

    for host in EPIC_COOKIE_HOSTS {
        let before = read_census(ctx, token, label, host, &mut ever_proved_live).await?;
        let deleted = race(
            token,
            ctx.login_window()
                .clear_cookies(label.to_string(), host.to_string()),
        )
        .await?;
        let after = read_census(ctx, token, label, host, &mut ever_proved_live).await?;
        total += deleted;
        per_domain.push(format!("{host}={deleted}"));
        ctx.log(
            Level::Info,
            &format!(
                "Legendary logout: cleared {deleted} {host} cookie(s) (measured post-removal delta) \u{2014} cookie census before({}) after({})",
                before.side(),
                after.side()
            ),
        );
        records.push(HostRecord {
            host,
            before,
            deleted,
        });
    }
    ctx.log(
        Level::Info,
        &format!(
            "Legendary logout: Epic cookie clear removed {total} cookie(s) across {host_count} Epic-owned domain(s) \u{2014} {}",
            per_domain.join(", ")
        ),
    );

    // Fatality comes from the per-host BEFORE census, not from the summed total alone: a host that provably held cookies
    // and lost none is broken even when a healthy host's removals make the sum non-zero.
    let domain_verdict = |c: &Census, live: bool| classify_cookie_read(Some(c.matched), live);
    let broken: Vec<&str> = records
        .iter()
        .filter(|r| {
            domain_verdict(&r.before, ever_proved_live) == Verdict::SupportedNonEmpty
                && r.deleted == 0
        })
        .map(|r| r.host)
        .collect();
    if !broken.is_empty() {
        return Err(StepError::Failed(format!(
            "Legendary logout: domain-scoped cookie clear removed nothing for {} despite the jar proving cookies were present beforehand ({})",
            broken.join(", "),
            per_domain.join(", ")
        )));
    } else if total == 0 {
        let all_proven_empty = records
            .iter()
            .all(|r| domain_verdict(&r.before, ever_proved_live) == Verdict::SupportedButEmpty);
        if all_proven_empty {
            ctx.log(
                Level::Info,
                &format!(
                    "Legendary logout: Epic cookie jar was already empty across all {host_count} Epic-owned domains \u{2014} nothing to clear"
                ),
            );
        } else {
            // An unreadable jar is never treated as an empty one: fail closed.
            return Err(StepError::Failed(format!(
                "Legendary logout: domain-scoped cookie clear removed nothing across all {host_count} Epic-owned domains ({})",
                per_domain.join(", ")
            )));
        }
    }

    // The closing verification sweep: the only read whose zero means "the jar is clean" rather than "the jar was clean at
    // one moment of a sequence that was still running". A zero counts only when a read happened and can be trusted.
    let mut residual_per_host: Vec<String> = Vec::new();
    let mut unconfirmed: Vec<&str> = Vec::new();
    let mut residual_total: u64 = 0;
    for host in EPIC_COOKIE_HOSTS {
        let verify = read_census(ctx, token, label, host, &mut ever_proved_live).await?;
        let trustworthy = matches!(
            verify.verdict,
            Verdict::SupportedNonEmpty | Verdict::SupportedButEmpty
        );
        if !trustworthy {
            unconfirmed.push(host);
            residual_per_host.push(format!("{host}=unconfirmed({})", verify.verdict.text()));
            continue;
        }
        residual_total += verify.matched;
        residual_per_host.push(format!("{host}={}", verify.matched));
    }
    if !unconfirmed.is_empty() {
        ctx.log(
            Level::Warning,
            &format!(
                "Legendary logout: post-clear verification COULD NOT CONFIRM the jar for {} of {host_count} domain(s) \u{2014} {}",
                unconfirmed.len(),
                residual_per_host.join(", ")
            ),
        );
        return Err(StepError::Failed(format!(
            "Legendary logout: post-clear verification could not read the cookie jar for {} \u{2014} the clear cannot be confirmed and must not be reported as successful ({})",
            unconfirmed.join(", "),
            residual_per_host.join(", ")
        )));
    }
    ctx.log(
        Level::Info,
        &format!(
            "Legendary logout: post-clear verification \u{2014} {residual_total} Epic-owned cookie(s) remain across {host_count} domain(s) \u{2014} {}",
            residual_per_host.join(", ")
        ),
    );
    if residual_total > 0 {
        return Err(StepError::Failed(format!(
            "Legendary logout: post-clear verification found {residual_total} Epic-owned cookie(s) still present after the clear reported success ({}) \u{2014} the clear did not hold",
            residual_per_host.join(", ")
        )));
    }
    Ok(())
}

/// The Rust twins of `epicCookieCensus.test.ts` and `epicLogoutDomains.test.ts`: their assertions, not their mocks. The
/// goldens (`tests/golden_logout.rs`) pin each branch against what the TS recorded; these pin the properties by name.
#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    use gamelib_core::clock::SystemClock;
    use gamelib_core::login_window::LoginWindow;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
    use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
    use gamelib_info::http::ReqwestHttp;
    use gamelib_knownfix::ctx::KnownFixCtx;
    use gamelib_launch::ctx::LaunchCtx;
    use gamelib_launch::runner::stream::LaunchLogSink;
    use gamelib_log::{Prefix, TargetBatch};
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use gamelib_wine::ctx::WineCtx;
    use serde_json::{json, Value};

    use super::*;
    use crate::ctx::LegendaryPaths;
    use crate::testing::RecordingLoginWindow;

    #[derive(Default)]
    struct Lines(Mutex<Vec<(Level, String)>>);

    impl LaunchLogSink for Lines {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }
        fn submit(&self, _batches: Vec<TargetBatch>) {}
        fn general(&self, _prefix: Prefix, level: Level, msg: &str) {
            self.0.lock().unwrap().push((level, msg.to_string()));
        }
    }

    struct Rig {
        _home: FakeHome,
        ctx: LegendaryCtx,
        window: Arc<RecordingLoginWindow>,
        lines: Arc<Lines>,
    }

    fn launch_ctx(root: &Path, platform: Platform, lines: Arc<Lines>) -> Arc<LaunchCtx> {
        let (engine_platform, info_platform) = match platform {
            Platform::Mac => (EnginePlatform::Mac, InfoPlatform::Mac),
            Platform::Windows => (EnginePlatform::Windows, InfoPlatform::Windows),
            Platform::Linux => (EnginePlatform::Linux, InfoPlatform::Linux),
        };
        let shutdown = Shutdown::new();
        let engine = Arc::new(EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            engine_platform,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.join("userData"),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            shutdown.clone(),
        ));
        let knownfix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            None,
            "https://relay.test",
            "1.2.3",
        ));
        let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            info_platform,
            InfoPaths {
                app_folder: root.to_path_buf(),
                user_data: root.join("userData"),
                temp: root.join("temp"),
                public_dir: None,
            },
            "0.0.0".to_string(),
            shutdown,
            Arc::new(ReqwestHttp::new()),
        ));
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(lines))
    }

    fn rig(platform: Platform, seam: Value) -> Rig {
        let home = FakeHome::new("legendary-wipe-");
        let root = home.root().to_path_buf();
        let lines = Arc::new(Lines::default());
        let window = Arc::new(RecordingLoginWindow::from_script(&seam));
        let seam_window: Arc<dyn LoginWindow> = window.clone();
        let ctx = LegendaryCtx::new(
            launch_ctx(&root, platform, lines.clone()),
            LegendaryPaths::derive(&root, &root.join("tools"), None),
            platform,
            false,
        )
        .with_login_window(seam_window);
        Rig {
            _home: home,
            ctx,
            window,
            lines,
        }
    }

    /// A healthy jar: every host holds `matched` cookies before, none after and at the verification, in a jar of 31 more.
    fn healthy(matched: u64) -> Value {
        let mut reads = serde_json::Map::new();
        let mut clears = serde_json::Map::new();
        for host in EPIC_COOKIE_HOSTS {
            reads.insert(
                host.to_string(),
                json!([
                    { "total": 31 + matched, "matched": matched },
                    { "total": 31, "matched": 0 },
                    { "total": 31, "matched": 0 }
                ]),
            );
            clears.insert(host.to_string(), json!(matched));
        }
        json!({ "open": "w1", "close": true, "reads": reads, "clears": clears })
    }

    fn ops(rig: &Rig) -> Vec<(String, Option<String>)> {
        rig.window
            .calls()
            .iter()
            .map(|c| {
                (
                    c["op"].as_str().unwrap().to_string(),
                    c["domain"].as_str().map(str::to_string),
                )
            })
            .collect()
    }

    async fn run(rig: &Rig) -> Result<(), StepError> {
        clear_cookies_step(&rig.ctx, &rig.ctx.launch.engine.shutdown.token()).await
    }

    #[test]
    fn the_host_list_is_exactly_the_five_epic_apexes() {
        assert_eq!(
            EPIC_COOKIE_HOSTS,
            [
                "epicgames.com",
                "fortnite.com",
                "unrealengine.com",
                "twinmotion.com",
                "metahuman.com"
            ]
        );
    }

    #[test]
    fn the_classifier_follows_the_truth_table() {
        assert_eq!(
            classify_cookie_read(None, true),
            Verdict::UnsupportedOrError
        );
        assert_eq!(
            classify_cookie_read(Some(3), false),
            Verdict::SupportedNonEmpty
        );
        assert_eq!(
            classify_cookie_read(Some(0), true),
            Verdict::SupportedButEmpty
        );
        assert_eq!(classify_cookie_read(Some(0), false), Verdict::Undecidable);
    }

    #[tokio::test]
    async fn every_epic_host_is_visited_once_in_one_window_with_an_empty_name_filter() {
        let rig = rig(Platform::Linux, healthy(2));
        run(&rig).await.unwrap();
        let calls = rig.window.calls();
        // Three reads (before, after, verification) per host, one clear per host.
        let reads: Vec<&Value> = calls
            .iter()
            .filter(|c| c["op"] == "cookiesForDomain")
            .collect();
        assert_eq!(reads.len(), 3 * EPIC_COOKIE_HOSTS.len());
        assert!(reads.iter().all(|c| c["names"] == json!([])));
        let cleared: Vec<&str> = calls
            .iter()
            .filter(|c| c["op"] == "clearCookies")
            .map(|c| c["domain"].as_str().unwrap())
            .collect();
        assert_eq!(cleared, EPIC_COOKIE_HOSTS);
        // One window for the whole sweep, closed once, and every call names it.
        let kinds: Vec<String> = ops(&rig).into_iter().map(|(op, _)| op).collect();
        assert_eq!(kinds.iter().filter(|op| *op == "open").count(), 1);
        assert_eq!(kinds.iter().filter(|op| *op == "close").count(), 1);
        assert!(calls
            .iter()
            .filter(|c| c["op"] != "open")
            .all(|c| c["label"] == "w1"));
        let open = calls.iter().find(|c| c["op"] == "open").unwrap();
        assert_eq!(open["url"], COOKIE_HANDLE_ORIGIN);
        assert_eq!(open["visible"], false);
    }

    #[tokio::test]
    async fn a_host_outside_the_epic_list_is_never_cleared() {
        let rig = rig(Platform::Linux, healthy(1));
        run(&rig).await.unwrap();
        for (op, domain) in ops(&rig) {
            if let Some(domain) = domain {
                assert!(
                    EPIC_COOKIE_HOSTS.contains(&domain.as_str()),
                    "{op} reached {domain}"
                );
            }
        }
    }

    #[tokio::test]
    async fn on_macos_no_window_is_opened_or_closed_and_the_label_cannot_resolve() {
        let rig = rig(Platform::Mac, healthy(1));
        run(&rig).await.unwrap();
        let calls = rig.window.calls();
        assert!(calls
            .iter()
            .all(|c| c["op"] != "open" && c["op"] != "close"));
        assert!(calls
            .iter()
            .all(|c| c["label"] == EPIC_COOKIE_CLEAR_NO_WINDOW_LABEL));
    }

    #[tokio::test]
    async fn a_failing_census_read_is_logged_and_neither_blocks_the_clear_nor_fails_the_step() {
        let mut seam = healthy(1);
        seam["reads"]["fortnite.com"][0] = json!({ "rejects": "oracle: the read failed" });
        let rig = rig(Platform::Linux, seam);
        run(&rig).await.unwrap();
        let cleared: Vec<(String, Option<String>)> = ops(&rig)
            .into_iter()
            .filter(|(op, _)| op == "clearCookies")
            .collect();
        assert_eq!(
            cleared.len(),
            EPIC_COOKIE_HOSTS.len(),
            "every host was still cleared"
        );
        let lines = rig.lines.0.lock().unwrap();
        assert!(lines.iter().any(|(level, text)| *level == Level::Warning
            && text.starts_with(
                "Legendary logout: fortnite.com cookie census read failed (non-fatal"
            )));
    }

    #[tokio::test]
    async fn a_domain_that_rejects_midway_fails_the_step_and_the_window_is_still_closed_once() {
        let mut seam = healthy(1);
        seam["clears"]["unrealengine.com"] = json!({ "rejects": "oracle: the clear failed" });
        let rig = rig(Platform::Linux, seam);
        assert_eq!(run(&rig).await, Err(StepError::Window("failed")));
        let kinds: Vec<String> = ops(&rig).into_iter().map(|(op, _)| op).collect();
        assert_eq!(kinds.iter().filter(|op| *op == "close").count(), 1);
        assert!(
            !ops(&rig).contains(&(
                "clearCookies".to_string(),
                Some("twinmotion.com".to_string())
            )),
            "the sweep went on past the failing host"
        );
    }

    #[tokio::test]
    async fn a_close_failure_is_a_warning_and_never_fails_the_step() {
        let mut seam = healthy(1);
        seam["close"] = json!({ "rejects": "oracle: the window could not be closed" });
        let rig = rig(Platform::Windows, seam);
        run(&rig).await.unwrap();
        assert!(rig.lines.0.lock().unwrap().iter().any(|(level, text)| {
            *level == Level::Warning
                && text.contains("cookie-clear window close failed (non-fatal)")
        }));
    }

    #[tokio::test]
    async fn a_host_proven_populated_whose_clear_removed_nothing_is_fatal_whatever_the_sum() {
        let mut seam = healthy(1);
        seam["clears"]["epicgames.com"] = json!(0);
        let rig = rig(Platform::Linux, seam);
        let Err(StepError::Failed(text)) = run(&rig).await else {
            panic!("the step passed")
        };
        assert!(text.contains("removed nothing for epicgames.com"), "{text}");
    }

    #[tokio::test]
    async fn a_residual_cookie_after_the_clears_is_fatal() {
        let mut seam = healthy(1);
        seam["reads"]["fortnite.com"][2] = json!({ "total": 33, "matched": 2 });
        let rig = rig(Platform::Linux, seam);
        let Err(StepError::Failed(text)) = run(&rig).await else {
            panic!("the step passed")
        };
        assert!(
            text.contains("found 2 Epic-owned cookie(s) still present"),
            "{text}"
        );
    }

    #[tokio::test]
    async fn an_unreadable_verification_is_fatal_and_never_certifies_a_clean_jar() {
        let mut seam = healthy(1);
        seam["reads"]["metahuman.com"][2] = json!({ "rejects": "oracle: unreadable" });
        let rig = rig(Platform::Linux, seam);
        let Err(StepError::Failed(text)) = run(&rig).await else {
            panic!("the step passed")
        };
        assert!(
            text.contains("could not read the cookie jar for metahuman.com"),
            "{text}"
        );
        assert!(rig
            .lines
            .0
            .lock()
            .unwrap()
            .iter()
            .all(|(_, line)| !line.contains("Epic-owned cookie(s) remain")));
    }

    #[tokio::test]
    async fn no_cookie_name_or_value_reaches_a_log_line() {
        let rig = rig(Platform::Linux, healthy(3));
        run(&rig).await.unwrap();
        for (_, line) in rig.lines.0.lock().unwrap().iter() {
            assert!(!line.contains("oracle-cookie") && !line.contains("fake-cookie-value"));
        }
    }

    #[tokio::test]
    async fn a_genuinely_empty_jar_is_not_fatal() {
        let rig = rig(Platform::Mac, healthy(0));
        run(&rig).await.unwrap();
        assert!(rig
            .lines
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|(_, line)| line.contains("already empty across all 5 Epic-owned domains")));
    }
}
