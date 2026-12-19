//! The Steam services in the shell (Phase 90, plan 14, SC2, D-10, D-19): the production ports under
//! `gamelib-steamsvc`, the `steamsvc_*` rustInvoke channels, the boot jobs and the exit hooks.
//!
//! There is NO sidecar fallback for these channels: a call before [`install_steamsvc`] ran answers
//! `steamsvc:not-ready`, never a TS path. Handlers run on the rustInvoke worker thread (never a tokio thread) and
//! drive the crate's futures with `gamelib_steamcm::asyncapi::block_on`, which refuses from inside a runtime
//! instead of blocking a worker (P-06).
//!
//! T-28-04: nothing here formats a token, password, guard code, key or argument into a log line. A handler logs
//! its channel and its outcome word only, and no channel takes or returns a refresh token (T-90-42): the token
//! stays in the crate's `CachedToken` and the CM port, which read the Keychain slot through
//! [`crate::steam_secrets`].

use super::*;
use crate::in_app_dialog::{self, DialogFrame, RaisePolicy};
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::global;
use gamelib_i18n::Catalog;
use gamelib_steamcm::asyncapi;
use gamelib_steamlib::dispatch::facade;
use gamelib_steamlib::groups::AcfSource;
use gamelib_steamlib::mac_arch::MacArch;
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::reconcile::{ReconcileInput, ReconcileReply};
use gamelib_steamlib::refresh::{RefreshInput, RefreshReply};
use gamelib_steamsvc::client_setup::{ClientPlatform, SteamPathSetting};
use gamelib_steamsvc::cm::SteamCmPort;
use gamelib_steamsvc::ports::{
    BridgeBackfill, ConfigPort, HelperExit, OwnerPort, PortFuture, SignInChange, SignInSink,
    SpawnPort, TokenNotice,
};
use gamelib_steamsvc::redeem::{redeem, RedeemPayload};
use gamelib_steamsvc::refresh::{RefreshCall, RefreshHost};
use gamelib_steamsvc::services::{self, ClientConfig, Services, ServicesConfig};
use gamelib_steamsvc::signin::CredentialArgs;
use gamelib_steamsvc::trigger::SteamAuthTrigger;
use gamelib_store::host::{Store, StoreHost};
use gamelib_store::json::Json;
use gamelib_store::table::row_for_key;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The row of the Steam account document (`steam_store/config.json`).
const CONFIG_ROW: &str = "steam_store/config";
/// The row of the Steam metadata cache (`store_cache/steam_metadata.json`).
const METADATA_ROW: &str = "store_cache/steam_metadata";

/// The `steam_store/config.json` document over the shell's store host. A change applies with origin Rust, so the
/// sidecar's mirror and the renderer hear it (`Store::set` and `Store::remove` apply as `Origin::Rust`). Setting
/// the value a key already holds writes nothing.
pub(crate) struct ShellConfigPort {
    store: Arc<Store>,
}

impl ConfigPort for ShellConfigPort {
    fn get(&self, key: &str) -> Option<Json> {
        self.store.get(key)
    }

    fn set(&self, key: &str, value: Json) -> Result<(), String> {
        self.store
            .set(key, value)
            .map_err(|e| format!("steamsvc:config-set:{}", e.kind()))
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        self.store
            .remove(key)
            .map(|_| ())
            .map_err(|e| format!("steamsvc:config-delete:{}", e.kind()))
    }
}

/// The channel the sign-in changes reach the sidecar on (`sidecarInternal.ts`, `steamSignInChanged`): ack-less, labels only.
const SIGN_IN_FRAME: &str = "steamSignInChanged";

/// The frame payload of one change: `{kind: "signedIn" | "signedOut" | "verdict", outcome?}`. A label and, for a
/// verdict, one of the three outcome words: nothing in it is a token, an account name or a SteamID (P-10, T-90-42).
fn sign_in_payload(change: SignInChange) -> Value {
    match change {
        SignInChange::SignedIn => serde_json::json!({ "kind": "signedIn" }),
        SignInChange::SignedOut => serde_json::json!({ "kind": "signedOut" }),
        SignInChange::Verdict(outcome) => {
            serde_json::json!({ "kind": "verdict", "outcome": outcome.as_str() })
        }
    }
}

/// What the services tell the sign-in probe owner. The owner is still TS until Phase 94, so the change goes to the
/// sidecar as one ack-less frame (the 89 `oneWayFrames` shape: ordered, no retry); the sidecar's listener applies
/// it. A frame sent while no sidecar exists is dropped, which costs a status push and never a state: the verdict is
/// re-derived by the next probe. The Rust sign-in epoch has already fenced a stale verdict (P-10).
///
/// It also tells the user about the token store (quick 261203-a4l): a [`TokenNotice`] becomes one `showDialog` push in
/// the user's language, through the same frame the Login tile's own "Sign-out incomplete" dialog uses.
pub(crate) struct ShellSignInSink {
    emitter: Arc<dyn gamelib_core::emitter::FrontendEmitter>,
    catalog: CatalogLoader,
}

/// How a notice's text is found: the catalogue is loaded when a notice is shown, not at boot, so boot reads nothing
/// more than before and a language changed while GameLib runs applies to the next notice.
pub(crate) type CatalogLoader = Box<dyn Fn() -> Arc<Catalog> + Send + Sync>;

impl ShellSignInSink {
    pub(crate) fn new(
        emitter: Arc<dyn gamelib_core::emitter::FrontendEmitter>,
        catalog: CatalogLoader,
    ) -> ShellSignInSink {
        ShellSignInSink { emitter, catalog }
    }
}

impl SignInSink for ShellSignInSink {
    fn changed(&self, change: SignInChange) {
        shell_eprintln!("[shell] steamsvc sign-in change: {}", sign_in_label(change));
        engine_dispatch::send_frame_to_sidecar(SIGN_IN_FRAME, vec![sign_in_payload(change)]);
    }

    /// One `showDialog` push in the user's language. No acknowledgement id and no window raise: the user just
    /// clicked in this window. The log line holds the fixed word of the notice and nothing else.
    fn token_notice(&self, notice: TokenNotice) {
        shell_eprintln!("[shell] steamsvc token notice: {}", notice.as_str());
        let catalog = (self.catalog)();
        in_app_dialog::show(
            self.emitter.as_ref(),
            &notice_frame(&catalog, notice),
            RaisePolicy::Never,
            &|| {},
        );
    }
}

/// The label of one change, for the log line.
fn sign_in_label(change: SignInChange) -> &'static str {
    match change {
        SignInChange::SignedIn => "signedIn",
        SignInChange::SignedOut => "signedOut",
        SignInChange::Verdict(_) => "verdict",
    }
}

/// The loader of the production sink: the bundled locales folder (the one the steampoll host and the Humble and
/// shortcut notices read) in the user's language, read when a notice is shown. It never fails: a missing or
/// malformed file leaves the catalogue empty and the notice renders its English default.
fn production_catalog_loader(app: AppHandle) -> CatalogLoader {
    Box::new(move || {
        let (app_root, asset_dir) = steampoll_dispatch::app_root_and_asset_dir(&app);
        let language = gamelib_steampoll::profile::SidecarProfile::current()
            .and_then(|profile| profile.language());
        humble_dispatch::load_catalog(
            &app_root.join(asset_dir).join("locales"),
            language.as_deref(),
        )
    })
}

/// One token notice as a dialog: the catalogue keys of its title and body, and the English text each falls back to
/// (and that the `public/locales/en` entry holds, which a test pins). Constants only, no parameter: nothing a token
/// store could answer is formatted into a dialog.
struct NoticeText {
    title_key: &'static str,
    title: &'static str,
    body_key: &'static str,
    body: &'static str,
}

/// The dialog of a [`TokenNotice`]. The titles are the two that already exist and are translated in every locale
/// (`login.logoutFailedTitle`, `webview.login.oauth.error.headingGeneric`); only the two bodies are new.
fn notice_text(notice: TokenNotice) -> NoticeText {
    match notice {
        TokenNotice::NotRemoved => NoticeText {
            title_key: "gamelib:login.logoutFailedTitle",
            title: "Sign-out incomplete",
            body_key: "gamelib:login.steam_token_not_removed",
            body: "You're signed out of Steam in GameLib, but the saved sign-in couldn't be removed from this computer's password store (Keychain, Credential Manager or keyring). To remove it, sign in to Steam again, then sign out.",
        },
        TokenNotice::NotSaved => NoticeText {
            title_key: "gamelib:webview.login.oauth.error.headingGeneric",
            title: "Sign-in failed",
            body_key: "gamelib:login.steam_token_not_saved",
            body: "Steam accepted the sign-in, but GameLib couldn't save it in this computer's password store (Keychain, Credential Manager or keyring), so the sign-in wasn't completed. Check that the password store is unlocked, then sign in again.",
        },
    }
}

/// The dialog of a notice in `catalog`'s language: title, body, `ERROR`, no buttons and no ack id, as the Login tile's own
/// "Sign-out incomplete" dialog has it. The shared in-app dialog service turns it into the `showDialog` frame.
fn notice_frame(catalog: &Catalog, notice: TokenNotice) -> DialogFrame {
    let text = notice_text(notice);
    let none = serde_json::Map::new();
    let title = catalog.t_unescaped(text.title_key, text.title, &none);
    let body = catalog.t_unescaped(text.body_key, text.body, &none);
    DialogFrame::new(&title, &body, "ERROR")
}

/// The 89 owner behind the services' [`OwnerPort`]. It looks the owner up on every call, so a service built
/// before the owner existed still reaches it, and answers a refusal (apply) or nothing (reads) when there is none.
pub(crate) struct ShellOwnerPort;

/// The `(appId, installPath)` pairs the arch check runs for: an app with an active install poll is skipped (the
/// poll runs the same check on its own `installed` tick, so one prompt, never two), and so is one with no install
/// path. Order follows `app_ids`.
fn arch_targets(
    app_ids: &[String],
    active_polls: &HashSet<String>,
    games: &[Json],
) -> Vec<(String, String)> {
    let mut targets = Vec::new();
    for app_id in app_ids {
        if active_polls.contains(app_id) {
            continue;
        }
        let path = games
            .iter()
            .find(|g| gamelib_steamlib::entry::app_id_of(g) == Some(app_id.as_str()))
            .and_then(|g| g.get("install"))
            .and_then(|install| install.get("install_path"))
            .and_then(Json::as_str)
            .filter(|p| !p.is_empty());
        if let Some(path) = path {
            targets.push((app_id.clone(), path.to_string()));
        }
    }
    targets
}

/// The appIds with an install poll running, out of a `steampoll_status` answer.
fn active_install_ids(status: &Value) -> HashSet<String> {
    status["installs"]
        .as_array()
        .map(|installs| {
            installs
                .iter()
                .filter_map(|i| i["appId"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

impl OwnerPort for ShellOwnerPort {
    fn apply_refresh(&self, input: RefreshInput) -> Result<RefreshReply, String> {
        match facade::current() {
            Some(owner) => OwnerPort::apply_refresh(&owner, input),
            None => Err("steamsvc:no-owner".to_string()),
        }
    }

    fn reconcile(&self, input: ReconcileInput) -> PortFuture<'_, ReconcileReply> {
        Box::pin(async move {
            match facade::current() {
                Some(owner) => OwnerPort::reconcile(&owner, input).await,
                // No owner: nothing was diffed, so nothing was touched.
                None => ReconcileReply {
                    rev: 0,
                    upserts: Vec::new(),
                    surfaced: Vec::new(),
                    flipped_native: Vec::new(),
                    complete: false,
                    skipped: true,
                },
            }
        })
    }

    fn synced_at(&self) -> Option<u64> {
        facade::current().and_then(|owner| OwnerPort::synced_at(&owner))
    }

    fn game_ids(&self) -> Vec<String> {
        facade::current().map_or_else(Vec::new, |owner| OwnerPort::game_ids(&owner))
    }

    fn games(&self) -> Vec<Json> {
        facade::current().map_or_else(Vec::new, |owner| OwnerPort::games(&owner))
    }

    fn metadata_store(&self, app_id: &str) -> Option<Json> {
        facade::current().and_then(|owner| OwnerPort::metadata_store(&owner, app_id))
    }

    /// `verifyFlippedNative`: on a Mac, for each native install a reconcile just found, skip the apps with an
    /// active install poll, then ask the owner whether a Mach-O check is worth running, run steampoll's probe and
    /// hand the verdict to the owner. The bare [`Owner`] cannot read the poll status, so this wraps it (90-13).
    /// Never fails: a read that cannot be made says nothing about the install, and the next focus reconcile retries.
    fn verify_flipped_native(&self, app_ids: Vec<String>) -> PortFuture<'_, ()> {
        Box::pin(async move {
            let Some(owner) = facade::current() else {
                return;
            };
            if owner.host_platform() != HostPlatform::Mac || app_ids.is_empty() {
                return;
            }
            let active = match gamelib_steampoll::dispatch("steampoll_status", &[]) {
                Ok(status) => active_install_ids(&status),
                Err(_) => {
                    shell_eprintln!(
                        "[shell] steamsvc: the install poll status read failed; skipping the arch check"
                    );
                    return;
                }
            };
            let runner = gamelib_proc::runner::ProcRunner::helper("steam-mac-arch");
            for (app_id, install_path) in arch_targets(&app_ids, &active, &owner.snapshot().games) {
                if !owner.mac_arch_check_needed(&app_id, AcfSource::Native, HostPlatform::Mac) {
                    continue;
                }
                let verdict = gamelib_steampoll::mac_arch::mac_arch_verdict(
                    &runner,
                    gamelib_steampoll::profile::Platform::current(),
                    gamelib_steampoll::acf_state::AcfSource::Native,
                    Path::new(&install_path),
                )
                .await
                .and_then(|v| MacArch::parse(v.as_str()));
                match verdict {
                    Some(verdict) => {
                        owner.apply_mac_arch_verdict(&app_id, verdict);
                    }
                    None => shell_eprintln!(
                        "[shell] steamsvc: arch check inconclusive for appId {app_id}; mac_arch left unchanged"
                    ),
                }
            }
        })
    }
}

/// The label the guided install's helper children are registered under.
const HELPER_LABEL: &str = "steam-client-setup";
/// The launch returns when the user answers the UAC prompt (`Start-Process -Verb RunAs` without `-Wait`), so the
/// bound is a person's: ten minutes, then the helper is killed and the install reports its failure.
const HELPER_TIMEOUT: Duration = Duration::from_secs(600);
/// How often a download reports its bytes.
const PROGRESS_INTERVAL: Duration = Duration::from_secs(1);
/// A connect or a stalled read waits at most this long.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
/// A redirect chain longer than this is refused.
const MAX_REDIRECTS: usize = 5;

/// What a finished helper run is as the crate sees it: its exit code, or a fixed category when it never ran to an
/// end (the output text is never carried, it can name a path).
fn helper_result(out: &gamelib_core::process::SpecOutput) -> Result<HelperExit, String> {
    if out.timed_out {
        Err("steamsvc:helper-timeout".to_string())
    } else if out.cancelled {
        Err("steamsvc:helper-cancelled".to_string())
    } else if out.code.is_none() && out.signal.is_none() {
        Err("steamsvc:helper-spawn-failed".to_string())
    } else {
        Ok(HelperExit { code: out.code })
    }
}

/// The name a download writes under until it is complete; the final name only ever holds a whole file.
fn part_path(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    dest.with_file_name(name)
}

/// Lets a progress report through at most once per interval (the first one always).
struct Throttle {
    interval: Duration,
    last: Option<std::time::Instant>,
}

impl Throttle {
    fn new(interval: Duration) -> Throttle {
        Throttle {
            interval,
            last: None,
        }
    }

    fn admit(&mut self, now: std::time::Instant) -> bool {
        match self.last {
            Some(last) if now.duration_since(last) < self.interval => false,
            _ => {
                self.last = Some(now);
                true
            }
        }
    }
}

/// Moves a finished `.part` file onto its final name, or removes it. A second check behind hyper's own, which
/// already answers an error for a body shorter than its `Content-Length` and for a chunked body with no end
/// chunk: a length that was announced and not met is refused here too, so a truncated installer is never
/// launched. An unannounced length is accepted because a body cut short by the connection is already an error in
/// [`fetch_into`] (rustls answers `UnexpectedEof` for a TLS stream closed without `close_notify`).
fn finish_download(
    part: &Path,
    dest: &Path,
    received: u64,
    total: Option<u64>,
) -> Result<(), String> {
    if total.is_some_and(|t| t != received) {
        let _ = std::fs::remove_file(part);
        return Err("download incomplete".to_string());
    }
    std::fs::rename(part, dest).map_err(|_| {
        let _ = std::fs::remove_file(part);
        "download could not be saved".to_string()
    })
}

/// Streams `url` into `part`, reporting through `progress`. `Err` is a fixed category.
async fn fetch_into(
    url: &str,
    part: &Path,
    progress: &(dyn Fn(u64, Option<u64>) + Send + Sync),
    shutdown: &gamelib_core::shutdown::Shutdown,
) -> Result<(u64, Option<u64>), String> {
    use std::io::Write;
    // https only, at every hop: a redirect to another scheme is stopped and answers a non-success status (T-90-44).
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.url().scheme() == "https" && attempt.previous().len() < MAX_REDIRECTS {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .build()
        .map_err(|_| "download could not start".to_string())?;
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|_| "download failed (network)".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "download failed (status {})",
            response.status().as_u16()
        ));
    }
    let total = response.content_length();
    let mut file =
        std::fs::File::create(part).map_err(|_| "download could not be saved".to_string())?;
    let mut received: u64 = 0;
    let mut throttle = Throttle::new(PROGRESS_INTERVAL);
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "download failed (network)".to_string())?
    {
        if shutdown.token().is_cancelled() {
            return Err("download cancelled".to_string());
        }
        file.write_all(&chunk)
            .map_err(|_| "download could not be saved".to_string())?;
        received += chunk.len() as u64;
        if throttle.admit(std::time::Instant::now()) {
            progress(received, total);
        }
    }
    file.flush()
        .map_err(|_| "download could not be saved".to_string())?;
    Ok((received, total))
}

/// Downloads `url` to `dest` through a temporary name and one rename (D-19, T-90-44). Holds a
/// `steam-client-download` registrant for as long as it really runs.
pub(crate) async fn download_to(
    url: &str,
    dest: &Path,
    progress: &(dyn Fn(u64, Option<u64>) + Send + Sync),
) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("refused: the installer URL is not https".to_string());
    }
    download_whole(url, dest, progress, global()).await
}

/// The part of [`download_to`] behind its https check, with the shutdown handed in so a test can reach it over
/// a plain loopback connection and never touches the process-wide one.
async fn download_whole(
    url: &str,
    dest: &Path,
    progress: &(dyn Fn(u64, Option<u64>) + Send + Sync),
    shutdown: &gamelib_core::shutdown::Shutdown,
) -> Result<(), String> {
    if shutdown.token().is_cancelled() {
        return Err("download cancelled".to_string());
    }
    let _registrant = shutdown.register("steam-client-download");
    let part = part_path(dest);
    let _ = std::fs::remove_file(&part);
    match fetch_into(url, &part, progress, shutdown).await {
        Ok((received, total)) => finish_download(&part, dest, received, total),
        Err(error) => {
            let _ = std::fs::remove_file(&part);
            Err(error)
        }
    }
}

/// The bridge launch-target backfill the Refresh runs on the CM path (95-11, P-03): `backfill_launch_targets` over
/// the installed bridge context. Zero when the bridge context is not installed.
///
/// `backfill_launch_targets` is synchronous and reads PICS through the install crate's CM port, which blocks on the
/// steamcm runtime (`call_blocking`), and that is never legal from an async task. The Refresh future is one, so the
/// work runs on a `spawn_blocking` worker, which is. The Refresh stops waiting at the shutdown token; the read
/// itself is bounded by the PICS bulk timeout, so a worker cannot outlive the exit by more than that.
pub(crate) struct ShellBridgeBackfill;

/// The backfill over `ctx`, `0` when there is none. A plain function so a test drives it without the process-wide
/// bridge slot.
fn run_bridge_backfill(
    ctx: Option<&gamelib_steambridge::ports::BridgeCtx>,
    lease_id: u32,
    app_ids: &[String],
) -> usize {
    ctx.map_or(0, |ctx| {
        gamelib_steambridge::launch_exe::backfill_launch_targets(ctx, lease_id, app_ids)
    })
}

/// The registrant a backfill worker holds for exactly as long as it runs (WR-02, the Rust shutdown contract).
const BACKFILL_REGISTRANT: &str = "steam-bridge-backfill";

/// Starts the backfill on a blocking worker that holds a `shutdown` registrant until it ends, a panic included. The
/// registrant is taken HERE, before the worker is queued, and moved into it: a Refresh the shutdown cut short stops
/// awaiting the handle, and the registrant is what makes the exit wait for this worker (or name it at the deadline)
/// instead of leaving it as unaccounted work using a released lease.
fn spawn_registered_backfill(
    shutdown: &gamelib_core::shutdown::Shutdown,
    ctx: Option<Arc<gamelib_steambridge::ports::BridgeCtx>>,
    lease_id: u32,
    app_ids: Vec<String>,
) -> tauri::async_runtime::JoinHandle<usize> {
    let registrant = shutdown.register(BACKFILL_REGISTRANT);
    tauri::async_runtime::spawn_blocking(move || {
        let _registrant = registrant;
        run_bridge_backfill(ctx.as_deref(), lease_id, &app_ids)
    })
}

impl BridgeBackfill for ShellBridgeBackfill {
    fn backfill(&self, lease_id: u32, app_ids: Vec<String>) -> PortFuture<'_, usize> {
        let worker = spawn_registered_backfill(
            gamelib_core::shutdown::global(),
            gamelib_steambridge::current(),
            lease_id,
            app_ids,
        );
        // A panicked worker is a failed backfill, and a backfill never fails the Refresh.
        Box::pin(async move { worker.await.unwrap_or(0) })
    }
}

/// The spawner and downloader the client setup uses: helpers start through `gamelib-proc` (`SpawnClass::Helper`,
/// reaped with GameLib, console hidden on Windows), downloads are https only, and the browser opens through the
/// native opener.
pub(crate) struct ShellSpawnPort {
    host: Arc<dyn native_router::NativeHost>,
}

impl SpawnPort for ShellSpawnPort {
    fn open_url(&self, url: &str) -> Result<(), String> {
        native_handlers::open_external_url(&self.host, url.to_string())
    }

    fn spawn_helper<'a>(
        &'a self,
        program: &'a str,
        argv: &'a [String],
    ) -> PortFuture<'a, Result<HelperExit, String>> {
        use gamelib_core::process::{ProcSpec, SpecRunner};
        let mut spec = ProcSpec::new(HELPER_LABEL, program);
        spec.argv = argv.to_vec();
        spec.timeout = Some(HELPER_TIMEOUT);
        // The TS passed `{windowsHide: true}`: a GUI process that runs PowerShell would flash a console.
        spec.hide_window = true;
        Box::pin(async move {
            let out = gamelib_proc::spec::SpecProcRunner.run(spec, None).await;
            helper_result(&out)
        })
    }

    fn download<'a>(
        &'a self,
        url: &'a str,
        dest: &'a Path,
        progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
    ) -> PortFuture<'a, Result<(), String>> {
        Box::pin(download_to(url, dest, progress))
    }
}

/// Confirmed Apple silicon. An aarch64 build is one; an x86_64 build on a Mac is one only when it runs under
/// Rosetta (`hw.optional.arm64` is 1). An Intel Mac, and any ambiguous host, is not: the known-fix Mac32 list is a
/// destructive-action gate, so it fails closed.
fn is_apple_silicon() -> bool {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        true
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        let mut value: i32 = 0;
        let mut len = std::mem::size_of::<i32>();
        // SAFETY: `value`/`len` describe a valid i32 buffer for the hw.optional.arm64 flag.
        let rc = unsafe {
            libc::sysctlbyname(
                c"hw.optional.arm64".as_ptr(),
                (&raw mut value).cast(),
                &raw mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        rc == 0 && value == 1
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// `defaultSteamPath` as `<userData>/config.json` holds it now (read on each question, so a setting changed a
/// moment ago is the one used); the discovered Steam root stands in when none is stored, as the TS config's
/// default did.
fn default_steam_path_setting(user_data: PathBuf) -> SteamPathSetting {
    Arc::new(move || {
        let stored = std::fs::read(user_data.join("config.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|config| {
                config["defaultSettings"]["defaultSteamPath"]
                    .as_str()
                    .filter(|path| !path.is_empty())
                    .map(str::to_string)
            });
        Some(stored.unwrap_or_else(|| gamelib_steamfiles::discover::discover_default().path))
    })
}

/// One of the two stores the services read and write, opened non-strictly: a file that cannot be read opens
/// read-only or empty instead of failing, so a damaged cache never keeps sign-in from starting.
fn open_store(host: &StoreHost, user_data: &Path, key: &str) -> Option<Arc<Store>> {
    let row = row_for_key(key)?;
    let name = row.name.as_deref()?;
    let path = user_data.join(&row.dir).join(format!("{name}.json"));
    host.open_row(row, path).ok()
}

/// T-79-104, T-90-59: the Mac Steam source of the in-process Refresh spawns this helper, so only the shell's own
/// bundled `steam-bridge-helper` may reach it. The path must be absolute, must not climb, must be named
/// `steam-bridge-helper`, and must resolve to the same file as `bundled`. With no bundled helper known, nothing
/// passes. No `steamsvc_*` channel carries a helper path (TypeScript cannot name one): the shell builds the Refresh
/// host's path itself, from the bundle, and this is the check that path passes.
fn helper_path_ok(helper_path: &str, bundled: Option<&Path>) -> bool {
    let p = Path::new(helper_path);
    let climbs = p
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir));
    if !p.is_absolute()
        || climbs
        || p.file_name().and_then(|n| n.to_str()) != Some("steam-bridge-helper")
    {
        return false;
    }
    let Some(bundled) = bundled else {
        return false;
    };
    match (std::fs::canonicalize(p), std::fs::canonicalize(bundled)) {
        (Ok(got), Ok(want)) => got == want,
        _ => false,
    }
}

/// The helper path the Refresh host holds: the bundled helper when it passes [`helper_path_ok`], else `None`, which
/// the Refresh reads as "no Mac Steam source" and answers from the CM path.
fn guarded_helper_path(bundled: Option<PathBuf>) -> Option<String> {
    let bundled = bundled?;
    let path = bundled.to_str()?;
    helper_path_ok(path, Some(&bundled)).then(|| path.to_string())
}

/// The configure folder, the stores and the facts [`install_steamsvc`] builds the services from.
fn build_services(
    app: &AppHandle,
    store_host: &StoreHost,
    user_data: &Path,
    home: PathBuf,
) -> Option<Services> {
    let config = open_store(store_host, user_data, CONFIG_ROW)?;
    let metadata = open_store(store_host, user_data, METADATA_ROW)?;
    let known_fix = Arc::clone(knownfix_dispatch::knownfix_ctx()?);
    let emitter = Arc::new(TauriFrontendEmitter(app.clone()));
    Some(Services::new(ServicesConfig {
        cm: Arc::new(SteamCmPort),
        config: Arc::new(ShellConfigPort { store: config }),
        token_source: steam_secrets::steam_token_source(),
        clock: Arc::new(SystemClock),
        sink: Arc::new(ShellSignInSink::new(
            emitter.clone(),
            production_catalog_loader(app.clone()),
        )),
        emitter,
        owner: Arc::new(ShellOwnerPort),
        backfill: Arc::new(ShellBridgeBackfill),
        spawn: Arc::new(ShellSpawnPort {
            host: Arc::new(AppNativeHost(app.clone())),
        }),
        app_folder: user_data.to_string_lossy().into_owned(),
        metadata,
        shutdown: global().clone(),
        host: RefreshHost {
            is_mac: cfg!(target_os = "macos"),
            apple_silicon: is_apple_silicon(),
            mac_path_enabled: std::env::var("GAMELIB_STEAM_MAC_PATH").as_deref() != Ok("off"),
            helper_path: guarded_helper_path(bundled_bridge_helper_path(app)),
            known_fix,
        },
        client: ClientConfig {
            platform: ClientPlatform::host(),
            home,
            support_dir: user_data.join("steam_store"),
            default_steam_path: default_steam_path_setting(user_data.to_path_buf()),
        },
    }))
}

/// Boot: builds the Steam services over the production ports and installs them as the process's one set
/// (SC2, D-10). Needs the known-fix context, so it runs after `knownfix_dispatch::install`. Bounded: two store
/// opens and no waiting, no process and no network. `false` when the services could not be built (the channels
/// then answer `steamsvc:not-ready`) or are already installed.
pub(crate) fn install_steamsvc(app: &AppHandle, store_host: &StoreHost, user_data: &Path) -> bool {
    let Some(home) = std::env::var("HOME")
        .ok()
        .or_else(|| std::env::var("USERPROFILE").ok())
        .filter(|h| !h.is_empty())
    else {
        shell_eprintln!("[shell] steamsvc not installed: no home directory");
        return false;
    };
    let Some(built) = build_services(app, store_host, user_data, PathBuf::from(&home)) else {
        shell_eprintln!(
            "[shell] steamsvc not installed: a store or the known-fix context is missing"
        );
        return false;
    };
    steam_refresh_facts::install_profile(steam_refresh_facts::ProfileFacts {
        user_data: user_data.to_path_buf(),
        home: PathBuf::from(&home),
        is_mac: cfg!(target_os = "macos"),
    });
    let installed = services::install(Arc::new(built));
    shell_eprintln!(
        "[shell] steamsvc: {}",
        if installed {
            "services installed"
        } else {
            "services were already installed"
        }
    );
    installed
}

/// How long each boot job may take before the boot thread moves on (D-19): the configure is the gate's own
/// bound, the owed go-online restore is the exit path's bound.
#[derive(Clone, Copy)]
struct BootBounds {
    configure: Duration,
    restore: Duration,
}

const BOOT_BOUNDS: BootBounds = BootBounds {
    configure: gamelib_steamsvc::configure::CONFIGURE_BOUND,
    restore: Duration::from_secs(5),
};

/// Runs `job` on a thread of its own and waits at most `bound` for its answer: `None` at the bound. The abandoned
/// thread finishes alone, holding its own `steamsvc-boot` registrant for exactly as long as it really runs, so an
/// exit names it instead of waiting for it.
fn run_bounded<T: Send + 'static>(
    bound: Duration,
    job: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = mpsc_channel();
    let registrant = global().register("steamsvc-boot");
    let spawned = thread::Builder::new()
        .name("steamsvc-boot-job".to_string())
        .spawn(move || {
            let _registrant = registrant;
            let _ = tx.send(job());
        });
    spawned.ok()?;
    rx.recv_timeout(bound).ok()
}

/// What the three boot jobs did, by word, for the one log line and the tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BootOutcome {
    configure: &'static str,
    restore: &'static str,
    legacy_token: &'static str,
}

/// Removes the dead pre-Tauri `refreshToken` key from `steam_store/config.json`. Presence only: the value is
/// never read into a log or measured. `true` when the key was there and is gone, so the caller logs the one line
/// only then and an absent key stays silent on every later boot.
fn legacy_token_cleanup(config: &dyn ConfigPort) -> bool {
    if config.get("refreshToken").is_none() {
        return false;
    }
    config.delete("refreshToken").is_ok()
}

/// The line the TS boot step logged when it removed the legacy key.
const LEGACY_TOKEN_LINE: &str = "[bootstrap] removed a legacy pre-Tauri `refreshToken` key from `steam_store/config.json`; the Keychain (`steam-refresh-token` slot) is the authoritative store";

/// The three boot jobs, in the TS order (`steamcm-configure`, `mac-steam-online-restore`, `orphaned-token-cleanup`),
/// each bounded and none able to stop the next: the configure through the gate (a failure is retried by the next
/// session operation), then any owed Mac Steam go-online (skipped when the configure failed, as the restore needs the
/// folder it sets), then the legacy-key removal. Logs outcomes by word only.
fn run_boot_jobs(
    svc: &Arc<Services>,
    bounds: BootBounds,
    shutdown: &gamelib_core::shutdown::Shutdown,
) -> BootOutcome {
    let configure = {
        let svc = Arc::clone(svc);
        match run_bounded(bounds.configure, move || {
            asyncapi::block_on(async move { svc.gate.ensure().await }).unwrap_or(false)
        }) {
            Some(true) => "configured",
            Some(false) => "failed",
            None => "timed-out",
        }
    };
    let restore = if shutdown.token().is_cancelled() {
        "skipped-shutting-down"
    } else if configure != "configured" {
        "skipped-not-configured"
    } else {
        let svc = Arc::clone(svc);
        match run_bounded(bounds.restore, move || {
            asyncapi::block_on(async move {
                svc.cm
                    .wrap_restore_if_owed(gamelib_steamcm::session::RestoreTrigger::Boot)
                    .await
                    .is_ok()
            })
            .unwrap_or(false)
        }) {
            Some(true) => "done",
            Some(false) => "failed",
            None => "timed-out",
        }
    };
    let legacy_token = if legacy_token_cleanup(&*svc.config) {
        shell_log(LEGACY_TOKEN_LINE);
        "removed"
    } else {
        "absent"
    };
    let outcome = BootOutcome {
        configure,
        restore,
        legacy_token,
    };
    shell_eprintln!(
        "[shell] steamsvc boot: configure={} restore={} legacy-token={}",
        outcome.configure,
        outcome.restore,
        outcome.legacy_token
    );
    outcome
}

/// Starts the boot jobs on a thread of its own and returns at once (D-19, Pitfall 6): the whole of them is bounded
/// at the sum of their bounds and none waits on the main thread. Does nothing before the services are installed.
pub(crate) fn start_steamsvc_boot_jobs() {
    let Some(svc) = services::current() else {
        return;
    };
    let spawned = thread::Builder::new()
        .name("steamsvc-boot".to_string())
        .spawn(move || {
            run_boot_jobs(&svc, BOOT_BOUNDS, global());
        });
    if spawned.is_err() {
        shell_eprintln!("[shell] steamsvc boot jobs not started: no thread");
    }
}

/// Exit and sidecar EOF (`SteamUser.releaseForShutdown`'s parity): a late acquire opens no new session. A flag and
/// no wait, so it adds nothing to the exit budget; the steamcm drain that follows closes the session itself.
pub(crate) fn steamsvc_mark_shutting_down() {
    if let Some(svc) = services::current() {
        svc.mark_shutting_down();
    }
}

/// The installed services, or the not-ready refusal.
fn installed() -> Result<Arc<Services>, String> {
    services::current().ok_or_else(|| "steamsvc:not-ready".to_string())
}

/// The eight `AuthSessionReason` words (`userTypes.ts`).
const REASONS: [&str; 8] = [
    "user-refresh",
    "login",
    "user-install",
    "prescreen",
    "redeem",
    "shared-redist",
    "plan-retry",
    "original-restore",
];
/// The longest app name, runner, origin or appId text the wire accepts.
const APP_NAME_MAX: usize = 256;
const SHORT_TEXT_MAX: usize = 64;
/// The longest path, the most bottles and the most appIds one Refresh call carries.
const PATH_MAX: usize = 65_536;
const BOTTLES_MAX: usize = 256;
const IN_FLIGHT_MAX: usize = 20_000;

/// One acquire's arguments as the strict decode reads them. The generated Args check the shape; this is the
/// crate-side re-validation `steamlib_dispatch` relies on too (an unknown field is refused here, the generated
/// structs do not deny one).
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ReasonArgs {
    reason: String,
    #[serde(rename = "appName", default)]
    app_name: Option<String>,
}

fn decode_reason(channel: &str, args: &[Value], allow_app_name: bool) -> Result<String, String> {
    let bad = || format!("{channel}:bad-args");
    let first = args.first().ok_or_else(bad)?;
    let parsed: ReasonArgs = serde_json::from_value(first.clone()).map_err(|_| bad())?;
    let name_ok = match &parsed.app_name {
        None => true,
        Some(name) => allow_app_name && name.len() <= APP_NAME_MAX,
    };
    if !name_ok || !REASONS.contains(&parsed.reason.as_str()) {
        return Err(bad());
    }
    Ok(parsed.reason)
}

/// `steamsvc_session_acquire`: leases an authenticated CM session. The token never crosses (T-90-42).
pub(crate) fn rpc_steamsvc_session_acquire(args: &[Value]) -> Result<Value, String> {
    SteamsvcSessionAcquireArgs::from_args(args)?;
    let reason = decode_reason("steamsvc_session_acquire", args, true)?;
    let svc = installed()?;
    let reply = asyncapi::block_on(svc.session_acquire(&reason))?;
    shell_eprintln!(
        "[shell] steamsvc_session_acquire: {}",
        reply["refusal"].as_str().unwrap_or("granted")
    );
    Ok(reply)
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TriggerArgs {
    trigger: String,
}

/// The trigger a `steamsvc_note_auth_trigger` call names: one of the six deliberate or startup words, never
/// `boot-probe` (T-90-41, T-49-16: only the probe op notes it, so a sidecar caller cannot pass a keyring read
/// off as the boot probe's).
fn decode_trigger(args: &[Value]) -> Result<SteamAuthTrigger, String> {
    let bad = || "steamsvc_note_auth_trigger:bad-args".to_string();
    let first = args.first().ok_or_else(bad)?;
    let parsed: TriggerArgs = serde_json::from_value(first.clone()).map_err(|_| bad())?;
    match SteamAuthTrigger::from_label(&parsed.trigger) {
        Some(SteamAuthTrigger::BootProbe) | None => Err(bad()),
        Some(trigger) => Ok(trigger),
    }
}

/// `steamsvc_note_auth_trigger`: notes a deliberate Steam trigger.
pub(crate) fn rpc_steamsvc_note_auth_trigger(args: &[Value]) -> Result<Value, String> {
    SteamsvcNoteAuthTriggerArgs::from_args(args)?;
    let trigger = decode_trigger(args)?;
    installed()?.note_auth_trigger(trigger);
    shell_eprintln!("[shell] steamsvc_note_auth_trigger: noted");
    Ok(serde_json::json!({}))
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RefreshTriggerArgs {
    runner: Option<String>,
    origin: Option<String>,
}

fn decode_refresh_trigger(args: &[Value]) -> Result<RefreshTriggerArgs, String> {
    let bad = || "steamsvc_note_refresh_trigger:bad-args".to_string();
    let first = args.first().ok_or_else(bad)?;
    let parsed: RefreshTriggerArgs = serde_json::from_value(first.clone()).map_err(|_| bad())?;
    let fits = |text: &Option<String>| text.as_ref().map_or(true, |t| t.len() <= SHORT_TEXT_MAX);
    if fits(&parsed.runner) && fits(&parsed.origin) {
        Ok(parsed)
    } else {
        Err(bad())
    }
}

/// `steamsvc_note_refresh_trigger`: notes the trigger a `refreshLibrary` dispatch implies and arms its one-shot
/// grant, through the crate's origin allowlist (an origin outside it is `startup`, T-49-16, T-90-41).
pub(crate) fn rpc_steamsvc_note_refresh_trigger(args: &[Value]) -> Result<Value, String> {
    SteamsvcNoteRefreshTriggerArgs::from_args(args)?;
    let parsed = decode_refresh_trigger(args)?;
    installed()?.note_refresh_trigger(parsed.runner.as_deref(), parsed.origin.as_deref());
    shell_eprintln!("[shell] steamsvc_note_refresh_trigger: noted");
    Ok(serde_json::json!({}))
}

/// The Refresh call the sidecar sent, decoded strictly (`RefreshCall` denies unknown fields) and bounded: a path of
/// at most 64 KiB, at most 256 bottles and 20 000 numeric appIds of at most ten digits.
fn decode_refresh(args: &[Value]) -> Result<RefreshCall, String> {
    let bad = || "steamsvc_refresh:bad-args".to_string();
    let first = args.first().ok_or_else(bad)?;
    let call: RefreshCall = serde_json::from_value(first.clone()).map_err(|_| bad())?;
    let path_ok = |p: &str| p.len() <= PATH_MAX;
    let roots = &call.roots;
    let ok = path_ok(&roots.steam_root)
        && roots.bottle_steamapps_root.as_deref().map_or(true, path_ok)
        && roots.bridge_bottles.len() <= BOTTLES_MAX
        && roots
            .bridge_bottles
            .iter()
            .all(|b| b.name.len() <= APP_NAME_MAX && path_ok(&b.steamapps_dir))
        && call.in_flight.len() <= IN_FLIGHT_MAX
        && call
            .in_flight
            .iter()
            .all(|id| (1..=10).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()));
    if ok {
        Ok(call)
    } else {
        Err(bad())
    }
}

/// The call one Refresh runs: the roots are Rust's ([`steam_refresh_facts`], T-98.2-31), whatever the caller sent.
fn refresh_call(sent: RefreshCall) -> Result<RefreshCall, String> {
    Ok(RefreshCall {
        roots: steam_refresh_facts::refresh_roots_now()?,
        in_flight: sent.in_flight,
    })
}

/// `steamsvc_refresh`: one whole Steam Refresh in Rust. The answer is `{exec}`, with `exec` always an
/// object: a Refresh that did not sync names its reason word in `stderr` (quick 261205-402). An `Err` means the call
/// did not run (bad args, the services not installed, the runtime, an encode failure), never a Refresh that failed.
/// The log line names `done` or the reason word, a fixed vocabulary, never the detail.
pub(crate) fn rpc_steamsvc_refresh(args: &[Value]) -> Result<Value, String> {
    SteamsvcRefreshArgs::from_args(args)?;
    let sent = decode_refresh(args)?;
    let svc = installed()?;
    let call = refresh_call(sent)?;
    let outcome = asyncapi::block_on(svc.refresh(call))?;
    shell_eprintln!(
        "[shell] steamsvc_refresh: {}",
        outcome.exec.reason().unwrap_or("done")
    );
    serde_json::to_value(outcome).map_err(|_| "steamsvc_refresh:encode-failed".to_string())
}

/// The Steam boot sign-in probe, called in process by `signin_dispatch` (no `rustInvoke` channel since 92.3-20, when its one TS shim
/// went). Takes no arguments; answers `"unknown"`, `"healthy"` or `"expired"`.
pub(crate) fn rpc_steamsvc_probe_credential(args: &[Value]) -> Result<Value, String> {
    if !args.is_empty() {
        return Err("steamsvc_probe_credential:bad-args".to_string());
    }
    let svc = installed()?;
    let outcome = asyncapi::block_on(svc.probe_credential())?;
    shell_eprintln!("[shell] steamsvc_probe_credential: {}", outcome.as_str());
    Ok(Value::String(outcome.as_str().to_string()))
}

// ---------------------------------------------------------------------------------------------------------------
// The renderer's own channels (Phase 90, 90-15, SC1, D-06): native invokes of the `steamsvc` slice. The handlers are
// futures the shell awaits on the async runtime (never `block_on`, P-06); there is no sidecar fallback, so a call
// before [`install_steamsvc`] answers `steamsvc:not-ready`. Each answers the payload its golden recorded (D-15), and
// logs its channel and an outcome word only (T-28-04, T-90-46).
// ---------------------------------------------------------------------------------------------------------------

/// A channel that takes no argument: anything else is refused with the invalid-args marker, before the services
/// are read, so a bad call is rejected the same way whether or not they are installed.
fn no_args(channel: &str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(invalid_args(channel, &["(args)"], &["too_big"]))
    }
}

/// The native `steamStartQR` handler: starts a QR sign-in and answers `{status, challengeUrl?}`.
pub(crate) fn steam_start_qr(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        no_args("steamStartQR", &args)?;
        let svc = installed()?;
        let reply = svc.sign_in.start_qr().await;
        shell_eprintln!("[shell] steamStartQR: {}", reply.status.as_str());
        Ok(reply.to_wire())
    })
}

/// The native `steamPollQR` handler: the window's poll of the live QR flow, `{status, username?, challengeUrl?,
/// approved?}`. `done` comes once, with the username, when the sign-in is committed; while its finalise runs the
/// answer is `waiting` with `approved: true` (quick 261203-chx).
pub(crate) fn steam_poll_qr(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        no_args("steamPollQR", &args)?;
        let svc = installed()?;
        let reply = svc.sign_in.poll_qr().await;
        shell_eprintln!("[shell] steamPollQR: {}", reply.status.as_str());
        Ok(reply.to_wire())
    })
}

/// The one positional argument of a channel that takes exactly one, or the refusal zod's tuple gave: a missing one
/// is `invalid_type` at `0`, a second one `too_big` on the arguments.
fn one_arg<'a>(channel: &str, args: &'a [Value]) -> Result<&'a Value, String> {
    match args {
        [one] => Ok(one),
        [] => Err(invalid_args(channel, &["0"], &["invalid_type"])),
        _ => Err(invalid_args(channel, &["(args)"], &["too_big"])),
    }
}

/// zod's issue code for a non-empty string of at most `max` UTF-16 units, or `None` when it fits.
fn bound_code(text: &str, max: usize) -> Option<&'static str> {
    match text.encode_utf16().count() {
        0 => Some("too_small"),
        n if n > max => Some("too_big"),
        _ => None,
    }
}

/// A single non-empty text argument of at most `max` UTF-16 units. A refusal names the path and a zod code, never
/// the value (T-90-46).
fn text_arg(channel: &str, args: &[Value], max: usize) -> Result<String, String> {
    match one_arg(channel, args)? {
        Value::String(text) => match bound_code(text, max) {
            None => Ok(text.clone()),
            Some(code) => Err(invalid_args(channel, &["0"], &[code])),
        },
        _ => Err(invalid_args(channel, &["0"], &["invalid_type"])),
    }
}

/// `steamStartCredentials`'s argument: `{ username: 1..64, password: 1..1024 }`, strict. Both fields are secrets:
/// `Debug` prints neither (T-90-46).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CredentialsArgs {
    username: String,
    password: String,
}

impl std::fmt::Debug for CredentialsArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CredentialsArgs { username: .., password: .. }")
    }
}

const USERNAME_MAX: usize = 64;
const PASSWORD_MAX: usize = 1024;
/// The longest guard code, appId and product key the wire accepts.
const GUARD_CODE_MAX: usize = 16;
const APP_ID_MAX: usize = 64;

fn decode_credentials(args: &[Value]) -> Result<CredentialsArgs, String> {
    const CHANNEL: &str = "steamStartCredentials";
    let first = one_arg(CHANNEL, args)?;
    let Some(object) = first.as_object() else {
        return Err(invalid_args(CHANNEL, &["0"], &["invalid_type"]));
    };
    let mut paths: Vec<&str> = Vec::new();
    let mut codes: Vec<&str> = Vec::new();
    for (name, path, max) in [
        ("username", "0.username", USERNAME_MAX),
        ("password", "0.password", PASSWORD_MAX),
    ] {
        let code = match object.get(name) {
            Some(Value::String(text)) => bound_code(text, max),
            _ => Some("invalid_type"),
        };
        if let Some(code) = code {
            paths.push(path);
            codes.push(code);
        }
    }
    if object
        .keys()
        .any(|key| key != "username" && key != "password")
    {
        paths.push("0");
        codes.push("unrecognized_keys");
    }
    if !paths.is_empty() {
        return Err(invalid_args(CHANNEL, &paths, &codes));
    }
    serde_json::from_value(first.clone())
        .map_err(|_| invalid_args(CHANNEL, &["0"], &["invalid_type"]))
}

/// `steamSubmitGuard`'s argument: a SteamGuard code of 1..16 units. It is a secret: `Debug` prints nothing of it.
struct GuardCodeArg(String);

impl std::fmt::Debug for GuardCodeArg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GuardCodeArg(..)")
    }
}

fn decode_guard_code(args: &[Value]) -> Result<GuardCodeArg, String> {
    text_arg("steamSubmitGuard", args, GUARD_CODE_MAX).map(GuardCodeArg)
}

/// `redeemSteamKey`'s argument: the crate's inbound schema (`{ store: 'steam', key: 1..64 }`, strict), whose `Debug`
/// redacts the key. A refusal carries zod's paths and codes, never a value.
fn decode_redeem(args: &[Value]) -> Result<RedeemPayload, String> {
    const CHANNEL: &str = "redeemSteamKey";
    let first = one_arg(CHANNEL, args)?;
    RedeemPayload::validate(first)
        .map_err(|rejection| invalid_args(CHANNEL, rejection.paths(), rejection.codes()))
}

/// The native `steamPollCredential` handler: the window's poll of the credential flow, `{status, username?,
/// approved?}`. `done` comes once, with the username, when the sign-in is committed; while its finalise runs the
/// answer is `waiting` with `approved: true` (quick 261203-chx).
pub(crate) fn steam_poll_credential(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        no_args("steamPollCredential", &args)?;
        let svc = installed()?;
        let reply = svc.sign_in.poll_credentials().await;
        shell_eprintln!("[shell] steamPollCredential: {}", reply.status.as_str());
        Ok(reply.to_wire())
    })
}

/// The native `steamStartCredentials` handler. The account name and password reach the sign-in and nothing else:
/// no log line, no error text carries either (T-90-46).
pub(crate) fn steam_start_credentials(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let credentials = decode_credentials(&args)?;
        drop(args);
        let svc = installed()?;
        let reply = svc
            .sign_in
            .start_credentials(CredentialArgs {
                account_name: credentials.username,
                password: credentials.password,
            })
            .await;
        shell_eprintln!("[shell] steamStartCredentials: {}", reply.status.as_str());
        Ok(reply.to_wire())
    })
}

/// The native `steamSubmitGuard` handler.
pub(crate) fn steam_submit_guard(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let code = decode_guard_code(&args)?;
        drop(args);
        let svc = installed()?;
        let reply = svc
            .sign_in
            .submit_guard(gamelib_steamsvc::signin::GuardArgs { code: code.0 })
            .await;
        let outcome = match &reply {
            gamelib_steamsvc::signin::GuardReply::Done { .. } => "done",
            gamelib_steamsvc::signin::GuardReply::Error { reason } => reason.as_str(),
        };
        shell_eprintln!("[shell] steamSubmitGuard: {outcome}");
        Ok(reply.to_wire())
    })
}

/// The native `getSteamUserInfo` handler: the stored `userData`, or `null` for a signed-out profile (the TypeScript's
/// `undefined`, which the wire carried as no value).
pub(crate) fn get_steam_user_info(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        no_args("getSteamUserInfo", &args)?;
        let svc = installed()?;
        Ok(svc
            .config
            .get("userData")
            .map_or(Value::Null, |data| data.to_value()))
    })
}

/// The native `checkSteamInstalled` handler: whether a Steam client is installed.
pub(crate) fn check_steam_installed(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        no_args("checkSteamInstalled", &args)?;
        let svc = installed()?;
        Ok(Value::Bool(svc.client_setup.is_steam_client_installed()))
    })
}

/// The native `getSteamSyncedAt` handler: the library owner's last Refresh stamp, or `null` when there is none (or
/// no owner yet).
pub(crate) fn get_steam_synced_at(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        no_args("getSteamSyncedAt", &args)?;
        Ok(OwnerPort::synced_at(&ShellOwnerPort).map_or(Value::Null, Value::from))
    })
}

/// The native `redeemSteamKey` handler. The key goes to the redeem and nowhere else (T-90-46); the log line is the
/// outcome word.
pub(crate) fn redeem_steam_key(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let payload = decode_redeem(&args)?;
        drop(args);
        let svc = installed()?;
        let reply = redeem(&svc.policy, &*svc.cm, payload).await;
        shell_eprintln!("[shell] redeemSteamKey: {}", reply.outcome.as_str());
        Ok(reply.to_wire())
    })
}

/// The native `steamClientSetupStart` handler: the guided Steam-client install.
pub(crate) fn steam_client_setup_start(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        no_args("steamClientSetupStart", &args)?;
        let svc = installed()?;
        let reply = svc.client_setup.start_guided_client_install().await;
        shell_eprintln!("[shell] steamClientSetupStart: {}", reply.status);
        Ok(reply.to_wire())
    })
}

/// The native `steamClientSetupRecheck` handler: whether the native Steam client is ready for one app.
pub(crate) fn steam_client_setup_recheck(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let app_id = text_arg("steamClientSetupRecheck", &args, APP_ID_MAX)?;
        let svc = installed()?;
        let reply = svc.ensure_client_ready(&app_id);
        shell_eprintln!("[shell] steamClientSetupRecheck: {}", reply.status);
        Ok(reply.to_wire())
    })
}

/// The `logoutSteam` send's job, run on the `steamsvc` slice worker (G-30-01: a send, never an invoke). The sign-out
/// is spawned onto the async runtime and holds a shutdown registrant while it runs, so this returns at once. A
/// failure is logged by kind only: no services installed, or the spawned task ending abnormally.
pub(crate) fn steam_logout() -> Result<(), String> {
    let svc = installed()?;
    let task =
        tauri::async_runtime::spawn(async move { svc.sign_in.sign_out_until_shutdown().await });
    tauri::async_runtime::spawn(async move {
        match task.await {
            Ok(true) => shell_eprintln!("[shell] logoutSteam: done"),
            Ok(false) => shell_eprintln!("[shell] logoutSteam: cut short by shutdown"),
            Err(_) => shell_eprintln!("[shell] logoutSteam failed: task-ended"),
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_steamcm::session::RestoreTrigger;
    use gamelib_steamsvc::ports::{CmPort, UnavailableTokenSource};
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use std::sync::Mutex as StdMutex;

    /// The services slot is process-wide: tests that install take turns.
    static SLOT: StdMutex<()> = StdMutex::new(());

    pub(super) fn slot_turn() -> std::sync::MutexGuard<'static, ()> {
        let turn = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        services::reset_for_test();
        turn
    }

    /// A CM port that refuses everything but the configure: the tests that use it never reach the CM. Either call
    /// the boot jobs make can be made to hang, to prove the bounds.
    #[derive(Default, Clone, Copy)]
    pub(super) struct StubCm {
        pub(super) hang_configure: bool,
        pub(super) hang_restore: bool,
        /// A QR flow exists: the start answers a flow id and a challenge, and the status read answers waiting.
        pub(super) qr_flow: bool,
    }

    macro_rules! refuse {
        ($($name:ident($($arg:ident: $ty:ty),*)),* $(,)?) => {
            $(fn $name(&self, $($arg: $ty),*) -> PortFuture<'_, Result<Value, String>> {
                $(let _ = &$arg;)*
                Box::pin(async { Err("stub".to_string()) })
            })*
        };
    }

    impl CmPort for StubCm {
        refuse!(
            session_acquire(t: String, r: String, l: u32),
            session_acquire_open(r: String),
            session_release(l: u32),
            licenses(l: u32),
            personas(l: u32, ids: Vec<u64>),
            redeem_key(l: u32, k: String),
            anon_close(r: String),
            signin_credentials_start(a: String, p: String),
            signin_guard_submit(f: String, c: String),
            signin_cancel(f: String),
            refresh(a: Value),
            shutdown_all(b: std::time::Duration),
        );
        fn configure(&self, _app_folder: String) -> PortFuture<'_, Result<Value, String>> {
            let hang = self.hang_configure;
            Box::pin(async move {
                if hang {
                    std::future::pending::<()>().await;
                }
                Ok(json!({}))
            })
        }
        fn wrap_restore_if_owed(
            &self,
            _trigger: RestoreTrigger,
        ) -> PortFuture<'_, Result<Value, String>> {
            let hang = self.hang_restore;
            Box::pin(async move {
                if hang {
                    std::future::pending::<()>().await;
                }
                Err("stub".to_string())
            })
        }
        fn session_ensure_connected(&self) -> PortFuture<'_, Result<Value, String>> {
            Box::pin(async { Err("stub".to_string()) })
        }
        fn session_logout(&self) -> PortFuture<'_, Result<Value, String>> {
            Box::pin(async { Err("stub".to_string()) })
        }
        fn session_status(&self) -> PortFuture<'_, Result<Value, String>> {
            Box::pin(async { Err("stub".to_string()) })
        }
        fn signin_qr_start(&self) -> PortFuture<'_, Result<Value, String>> {
            let flow = self.qr_flow;
            Box::pin(async move {
                if flow {
                    Ok(json!({
                        "ok": true,
                        "flowId": "flow-qr-a",
                        "challengeUrl": "https://s.team/q/1/synthetic-a"
                    }))
                } else {
                    Err("stub".to_string())
                }
            })
        }
        fn signin_status(&self, _flow_id: String) -> PortFuture<'_, Result<Value, String>> {
            let flow = self.qr_flow;
            Box::pin(async move {
                if flow {
                    Ok(json!({
                        "status": "waiting",
                        "challengeUrl": "https://s.team/q/1/synthetic-a"
                    }))
                } else {
                    Err("stub".to_string())
                }
            })
        }
    }

    /// An owner that holds nothing and refuses every write, so a test never reaches the process-wide owner another
    /// test may have installed.
    pub(super) struct NoOwner;

    impl OwnerPort for NoOwner {
        fn apply_refresh(&self, _input: RefreshInput) -> Result<RefreshReply, String> {
            Err("no owner".to_string())
        }
        fn reconcile(&self, _input: ReconcileInput) -> PortFuture<'_, ReconcileReply> {
            Box::pin(async {
                ReconcileReply {
                    rev: 0,
                    upserts: Vec::new(),
                    surfaced: Vec::new(),
                    flipped_native: Vec::new(),
                    complete: false,
                    skipped: true,
                }
            })
        }
        fn synced_at(&self) -> Option<u64> {
            None
        }
        fn game_ids(&self) -> Vec<String> {
            Vec::new()
        }
        fn games(&self) -> Vec<Json> {
            Vec::new()
        }
        fn metadata_store(&self, _app_id: &str) -> Option<Json> {
            None
        }
        fn verify_flipped_native(&self, _app_ids: Vec<String>) -> PortFuture<'_, ()> {
            Box::pin(async {})
        }
    }

    /// A backfill that records nothing: a test of this file never reaches the bridge context.
    pub(super) struct NoBackfill;

    impl BridgeBackfill for NoBackfill {
        fn backfill(&self, _lease_id: u32, _app_ids: Vec<String>) -> PortFuture<'_, usize> {
            Box::pin(async { 0 })
        }
    }

    pub(super) struct NoEmit;

    impl gamelib_core::emitter::FrontendEmitter for NoEmit {
        fn emit(&self, _channel: &str, _args: Vec<Value>) {}
    }

    pub(super) struct NoSpawn;

    impl SpawnPort for NoSpawn {
        fn open_url(&self, _url: &str) -> Result<(), String> {
            Err("stub".to_string())
        }
        fn spawn_helper<'a>(
            &'a self,
            _program: &'a str,
            _argv: &'a [String],
        ) -> PortFuture<'a, Result<HelperExit, String>> {
            Box::pin(async { Err("stub".to_string()) })
        }
        fn download<'a>(
            &'a self,
            _url: &'a str,
            _dest: &'a Path,
            _progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
        ) -> PortFuture<'a, Result<(), String>> {
            Box::pin(async { Err("stub".to_string()) })
        }
    }

    /// Services over fake ports and a real store host under a temp profile, seeded with `seed`
    /// (the `steam_store/config.json` document, `None` for no file).
    pub(super) fn fake_services(home: &FakeHome, seed: Option<&Value>) -> Arc<Services> {
        fake_services_with(home, seed, StubCm::default())
    }

    /// A sink that tells nobody: the shell tests that are not about a notice.
    pub(super) fn silent_sink() -> Arc<ShellSignInSink> {
        Arc::new(ShellSignInSink::new(
            Arc::new(NoEmit),
            Box::new(|| Arc::new(Catalog::default())),
        ))
    }

    pub(super) fn fake_services_with(
        home: &FakeHome,
        seed: Option<&Value>,
        cm: StubCm,
    ) -> Arc<Services> {
        fake_services_with_sink(home, seed, cm, silent_sink())
    }

    /// [`fake_services_with`] over a sink of the test's own.
    pub(super) fn fake_services_with_sink(
        home: &FakeHome,
        seed: Option<&Value>,
        cm: StubCm,
        sink: Arc<ShellSignInSink>,
    ) -> Arc<Services> {
        use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
        use gamelib_knownfix::ctx::KnownFixCtx;
        let user_data = home.root().join("userData");
        let folder = user_data.join("steam_store");
        std::fs::create_dir_all(&folder).expect("create steam_store");
        if let Some(seed) = seed {
            std::fs::write(
                folder.join("config.json"),
                serde_json::to_string_pretty(seed).expect("seed"),
            )
            .expect("write the seed config");
        }
        let host = StoreHost::new();
        let config = open_store(&host, &user_data, CONFIG_ROW).expect("config store");
        let metadata = open_store(&host, &user_data, METADATA_ROW).expect("metadata store");
        let engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                app_folder: user_data.clone(),
                user_data: user_data.clone(),
                tools_path: user_data.join("tools"),
                user_home: home.root().to_path_buf(),
                temp: home.root().join("tmp"),
            },
            gamelib_core::shutdown::Shutdown::new(),
        );
        Arc::new(Services::new(ServicesConfig {
            cm: Arc::new(cm),
            config: Arc::new(ShellConfigPort { store: config }),
            token_source: Arc::new(UnavailableTokenSource),
            clock: Arc::new(SystemClock),
            sink,
            emitter: Arc::new(NoEmit),
            owner: Arc::new(NoOwner),
            backfill: Arc::new(NoBackfill),
            spawn: Arc::new(NoSpawn),
            app_folder: user_data.to_string_lossy().into_owned(),
            metadata,
            shutdown: gamelib_core::shutdown::Shutdown::new(),
            host: RefreshHost {
                is_mac: false,
                apple_silicon: false,
                mac_path_enabled: false,
                helper_path: None,
                known_fix: Arc::new(KnownFixCtx::new(
                    Arc::new(engine),
                    None,
                    "https://relay.test",
                    "0",
                )),
            },
            client: ClientConfig {
                platform: ClientPlatform::Linux,
                home: home.root().to_path_buf(),
                support_dir: folder,
                default_steam_path: Arc::new(|| None),
            },
        }))
    }

    #[test]
    fn a_call_before_install_is_not_ready_and_never_a_fallback() {
        let _turn = slot_turn();
        assert_eq!(
            rpc_steamsvc_probe_credential(&[]),
            Err("steamsvc:not-ready".to_string())
        );
    }

    #[test]
    fn a_signed_out_account_probes_unknown_on_a_plain_thread() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let svc = fake_services(&home, None);
        services::install_for_test(svc);
        let answer = std::thread::spawn(|| rpc_steamsvc_probe_credential(&[]))
            .join()
            .expect("the handler thread");
        assert_eq!(answer, Ok(json!("unknown")));
        services::reset_for_test();
    }

    #[test]
    fn a_signed_in_account_with_no_readable_store_probes_unknown_not_expired() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let seed =
            json!({ "isLoggedIn": true, "__internal__": { "gamelib": { "schemaVersion": 1 } } });
        let svc = fake_services(&home, Some(&seed));
        services::install_for_test(svc);
        // The unavailable source cannot read: an unreadable store is not a signed-out signal.
        let answer = std::thread::spawn(|| rpc_steamsvc_probe_credential(&[]))
            .join()
            .expect("the handler thread");
        assert_eq!(answer, Ok(json!("unknown")));
        services::reset_for_test();
    }

    #[test]
    fn the_config_port_writes_through_the_store_and_deletes_an_absent_key_quietly() {
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let user_data = home.root().join("userData");
        std::fs::create_dir_all(user_data.join("steam_store")).expect("dir");
        let host = StoreHost::new();
        let port = ShellConfigPort {
            store: open_store(&host, &user_data, CONFIG_ROW).expect("store"),
        };
        assert!(port.get("isLoggedIn").is_none());
        port.set("isLoggedIn", Json::Bool(true)).expect("set");
        assert_eq!(port.get("isLoggedIn"), Some(Json::Bool(true)));
        port.delete("never-there")
            .expect("deleting an absent key is success");
        port.delete("isLoggedIn").expect("delete");
        assert!(port.get("isLoggedIn").is_none());
    }

    #[test]
    fn the_arch_check_skips_active_polls_and_entries_with_no_install_path() {
        let game = |app: &str, path: Option<&str>| {
            let install = match path {
                Some(p) => format!(r#"{{"install_path":"{p}"}}"#),
                None => "{}".to_string(),
            };
            gamelib_store::json::parse(
                format!(r#"{{"runner":"steam","app_name":"{app}","install":{install}}}"#)
                    .as_bytes(),
            )
            .expect("an entry")
        };
        let games = vec![
            game("10", Some("/g/ten")),
            game("20", Some("/g/twenty")),
            game("30", None),
        ];
        let ids = ["10", "20", "30", "40"].map(str::to_string).to_vec();
        let active: HashSet<String> = ["20".to_string()].into();
        assert_eq!(
            arch_targets(&ids, &active, &games),
            vec![("10".to_string(), "/g/ten".to_string())]
        );
        let status = json!({ "installs": [{ "appId": "20" }, { "appId": "7" }], "uninstalls": [] });
        assert_eq!(
            active_install_ids(&status),
            ["20".to_string(), "7".to_string()].into()
        );
        assert!(active_install_ids(&json!({})).is_empty());
    }

    fn one(value: Value) -> Vec<Value> {
        vec![value]
    }

    #[test]
    fn an_acquire_takes_a_reason_and_an_optional_app_name_and_nothing_else() {
        let ok = one(json!({ "reason": "user-install" }));
        assert_eq!(
            decode_reason("steamsvc_session_acquire", &ok, true),
            Ok("user-install".to_string())
        );
        let named = one(json!({ "reason": "login", "appName": "Half-Life" }));
        assert!(decode_reason("steamsvc_session_acquire", &named, true).is_ok());
        for bad in [
            json!({}),
            json!({ "reason": "boot-probe" }),
            json!({ "reason": "login", "extra": 1 }),
            json!({ "reason": "login", "refreshToken": "x" }),
            json!({ "reason": "login", "appName": "a".repeat(257) }),
            json!({ "reason": 7 }),
        ] {
            assert_eq!(
                decode_reason("steamsvc_session_acquire", &one(bad.clone()), true),
                Err("steamsvc_session_acquire:bad-args".to_string()),
                "{bad}"
            );
        }
        // acquire_open takes no app name.
        assert!(decode_reason("steamsvc_session_acquire_open", &named, false).is_err());
        assert!(decode_reason("steamsvc_session_acquire_open", &ok, false).is_ok());
        assert!(decode_reason("steamsvc_session_acquire", &[], true).is_err());
    }

    #[test]
    fn noting_a_trigger_never_admits_boot_probe() {
        for word in [
            "startup",
            "user-refresh",
            "game-page",
            "user-install",
            "user-play",
            "login",
        ] {
            assert_eq!(
                decode_trigger(&one(json!({ "trigger": word }))).map(SteamAuthTrigger::as_str),
                Ok(word)
            );
        }
        for bad in [
            json!({ "trigger": "boot-probe" }),
            json!({ "trigger": "Login" }),
            json!({ "trigger": "login", "extra": true }),
            json!({}),
        ] {
            assert!(decode_trigger(&one(bad.clone())).is_err(), "{bad}");
        }
        // The generated Args alone already refuse `boot-probe`: it is not in the enum.
        assert!(
            SteamsvcNoteAuthTriggerArgs::from_args(&one(json!({ "trigger": "boot-probe" })))
                .is_err()
        );
        assert!(
            SteamsvcNoteAuthTriggerArgs::from_args(&one(json!({ "trigger": "login" }))).is_ok()
        );
    }

    #[test]
    fn a_refresh_trigger_note_takes_two_bounded_nullable_strings() {
        let ok = one(json!({ "runner": null, "origin": "steam-login" }));
        assert!(decode_refresh_trigger(&ok).is_ok());
        for bad in [
            json!({ "runner": "steam", "origin": "x".repeat(65) }),
            json!({ "runner": "steam", "origin": null, "extra": 1 }),
            json!({ "runner": 3, "origin": null }),
        ] {
            assert!(decode_refresh_trigger(&one(bad.clone())).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_refresh_call_is_strict_and_bounded() {
        let minimal = one(json!({ "roots": { "steamRoot": "/steam" } }));
        let call = decode_refresh(&minimal).expect("the minimal call");
        assert!(call.in_flight.is_empty());
        let full = one(json!({
            "roots": {
                "steamRoot": "/steam",
                "bottleSteamappsRoot": null,
                "bridgeBottles": [{ "name": "b", "steamappsDir": "/b/steamapps" }],
                "bridgeRootByApp": { "10": "/b/steamapps", "20": null }
            },
            "inFlight": ["10", "20"]
        }));
        assert!(decode_refresh(&full).is_ok());
        for bad in [
            json!({ "roots": { "steamRoot": "/steam", "extra": 1 } }),
            json!({ "roots": { "steamRoot": "/steam" }, "extra": 1 }),
            json!({ "roots": { "steamRoot": "x".repeat(65_537) } }),
            json!({ "roots": { "steamRoot": "/s" }, "inFlight": ["1a"] }),
            json!({ "roots": { "steamRoot": "/s" }, "inFlight": ["12345678901"] }),
            json!({ "roots": { "steamRoot": "/s" }, "inFlight": [""] }),
            json!({ "roots": {} }),
            json!({ "roots": { "steamRoot": "/s", "refreshToken": "t" } }),
        ] {
            assert_eq!(
                decode_refresh(&one(bad.clone())).map(|_| ()),
                Err("steamsvc_refresh:bad-args".to_string()),
                "{bad}"
            );
        }
        assert!(decode_refresh(&[]).is_err());
    }

    /// The refresh facts over `home`'s profile, as `install_steamsvc` installs them beside the services.
    fn install_facts(home: &FakeHome) {
        steam_refresh_facts::install_profile(steam_refresh_facts::ProfileFacts {
            user_data: home.root().join("userData"),
            home: home.root().to_path_buf(),
            is_mac: false,
        });
    }

    #[test]
    fn a_refresh_scans_the_roots_rust_reads_and_ignores_the_callers() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        install_facts(&home);
        std::fs::create_dir_all(home.root().join("userData")).expect("userData");
        std::fs::write(
            home.root().join("userData/config.json"),
            json!({ "defaultSettings": { "defaultSteamPath": "/rust/steam" } }).to_string(),
        )
        .expect("config.json");
        let sent = decode_refresh(&one(json!({
            "roots": {
                "steamRoot": "/caller/steam",
                "bottleSteamappsRoot": "/caller/bottle",
                "bridgeBottles": [{ "name": "b", "steamappsDir": "/caller/b" }],
                "bridgeRootByApp": { "10": "/caller/b" }
            },
            "inFlight": []
        })))
        .expect("the sent call");
        let call = refresh_call(sent).expect("the call");
        assert_eq!(call.roots.steam_root, "/rust/steam");
        assert_eq!(call.roots.bottle_steamapps_root, None);
        assert!(call.roots.bridge_bottles.is_empty());
        assert_eq!(call.roots.bridge_root_by_app, None);
    }

    #[test]
    fn the_session_handlers_answer_the_wire_shapes_over_a_signed_out_profile() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        services::install_for_test(fake_services(&home, None));
        let acquire = std::thread::spawn(|| {
            rpc_steamsvc_session_acquire(&one(json!({ "reason": "user-install" })))
        })
        .join()
        .expect("handler thread");
        assert_eq!(
            acquire,
            Ok(json!({ "ok": false, "refusal": "not-signed-in" }))
        );
        // No refresh token is in any answer.
        assert!(!acquire.unwrap().to_string().contains("oken"));
        services::reset_for_test();
    }

    #[test]
    fn the_client_ready_recheck_answers_needs_install_for_a_profile_with_no_steam() {
        // 90.2-26: the `steamsvc_ensure_client_ready` rustInvoke channel is retired (no caller); the renderer's
        // recheck is the one shell path left into the service's client-ready check.
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        services::install_for_test(fake_services(&home, None));
        let reply = call(steam_client_setup_recheck, vec![json!("730")]).expect("a reply");
        assert_eq!(reply["status"], json!("needs-install"));
        assert_eq!(reply["ready"], json!(false));
        services::reset_for_test();
    }

    #[test]
    fn the_note_handlers_reach_the_shared_trigger() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let svc = fake_services(&home, None);
        services::install_for_test(Arc::clone(&svc));
        assert_eq!(
            rpc_steamsvc_note_auth_trigger(&one(json!({ "trigger": "user-play" }))),
            Ok(json!({}))
        );
        assert_eq!(svc.trigger.current_label(), "user-play");
        svc.trigger.reset();
        assert_eq!(svc.trigger.current_label(), "startup");
        // A Steam-inclusive dispatch from a deliberate origin arms the one-shot grant; a named non-Steam runner does not.
        assert_eq!(
            rpc_steamsvc_note_refresh_trigger(&one(
                json!({ "runner": "gog", "origin": "action-icons-refresh-button" })
            )),
            Ok(json!({}))
        );
        assert!(svc.trigger.consume_grant().is_none());
        assert_eq!(
            rpc_steamsvc_note_refresh_trigger(&one(
                json!({ "runner": null, "origin": "action-icons-refresh-button" })
            )),
            Ok(json!({}))
        );
        assert!(svc.trigger.consume_grant().is_some());
        services::reset_for_test();
    }

    #[test]
    fn a_signed_out_refresh_answers_the_wire_shape_with_a_deferred_exec() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        services::install_for_test(fake_services(&home, None));
        install_facts(&home);
        let root = home.root().join("steam").to_string_lossy().into_owned();
        let args = one(json!({ "roots": { "steamRoot": root }, "inFlight": [] }));
        let answer = std::thread::spawn(move || rpc_steamsvc_refresh(&args))
            .join()
            .expect("handler thread");
        let reply = answer.expect("a deferral is an answer, not an error");
        assert_eq!(
            reply["exec"],
            json!({ "stdout": "", "stderr": "deferred" }),
            "{reply}"
        );
        assert_eq!(
            reply,
            json!({ "exec": { "stdout": "", "stderr": "deferred" } })
        );
        services::reset_for_test();
    }

    #[test]
    fn every_handler_is_not_ready_before_the_install() {
        let _turn = slot_turn();
        for answer in [
            rpc_steamsvc_session_acquire(&one(json!({ "reason": "login" }))),
            rpc_steamsvc_note_auth_trigger(&one(json!({ "trigger": "login" }))),
            rpc_steamsvc_note_refresh_trigger(&one(json!({ "runner": null, "origin": null }))),
            rpc_steamsvc_refresh(&one(json!({ "roots": { "steamRoot": "/s" } }))),
        ] {
            assert_eq!(answer, Err("steamsvc:not-ready".to_string()));
        }
    }

    #[test]
    fn each_sign_in_change_is_one_labels_only_frame_payload() {
        use gamelib_steamsvc::ports::Outcome;
        assert_eq!(
            sign_in_payload(SignInChange::SignedIn),
            json!({ "kind": "signedIn" })
        );
        assert_eq!(
            sign_in_payload(SignInChange::SignedOut),
            json!({ "kind": "signedOut" })
        );
        for (outcome, word) in [
            (Outcome::Healthy, "healthy"),
            (Outcome::Expired, "expired"),
            (Outcome::Unknown, "unknown"),
        ] {
            assert_eq!(
                sign_in_payload(SignInChange::Verdict(outcome)),
                json!({ "kind": "verdict", "outcome": word })
            );
        }
        assert_eq!(SIGN_IN_FRAME, "steamSignInChanged");
        // With no sidecar the frame is dropped and the sink returns: it never panics or waits.
        silent_sink().changed(SignInChange::SignedOut);
    }

    #[test]
    fn a_bounded_job_answers_in_time_and_is_abandoned_at_its_bound() {
        assert_eq!(run_bounded(Duration::from_secs(5), || 7), Some(7));
        let start = std::time::Instant::now();
        let hung = run_bounded(Duration::from_millis(80), || {
            thread::sleep(Duration::from_millis(600));
            1
        });
        assert_eq!(hung, None);
        assert!(start.elapsed() < Duration::from_millis(500));
    }

    fn quick_bounds() -> BootBounds {
        BootBounds {
            configure: Duration::from_millis(150),
            restore: Duration::from_millis(150),
        }
    }

    #[test]
    fn the_boot_jobs_configure_restore_and_clear_the_legacy_key_in_order() {
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let seed = json!({ "refreshToken": "legacy-value", "__internal__": { "gamelib": { "schemaVersion": 1 } } });
        let svc = fake_services(&home, Some(&seed));
        let first = run_boot_jobs(
            &svc,
            quick_bounds(),
            &gamelib_core::shutdown::Shutdown::new(),
        );
        assert_eq!(
            first,
            BootOutcome {
                configure: "configured",
                restore: "failed",
                legacy_token: "removed"
            }
        );
        assert!(svc.config.get("refreshToken").is_none());
        // The next boot finds no key and removes nothing (so the line is never logged twice).
        let second = run_boot_jobs(
            &svc,
            quick_bounds(),
            &gamelib_core::shutdown::Shutdown::new(),
        );
        assert_eq!(second.legacy_token, "absent");
        assert_eq!(second.configure, "configured");
    }

    #[test]
    fn a_hung_configure_ends_at_its_bound_and_the_restore_is_skipped() {
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let svc = fake_services_with(
            &home,
            None,
            StubCm {
                hang_configure: true,
                ..StubCm::default()
            },
        );
        let start = std::time::Instant::now();
        let outcome = run_boot_jobs(
            &svc,
            quick_bounds(),
            &gamelib_core::shutdown::Shutdown::new(),
        );
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "{:?}",
            start.elapsed()
        );
        assert_eq!(outcome.configure, "timed-out");
        assert_eq!(outcome.restore, "skipped-not-configured");
        assert_eq!(outcome.legacy_token, "absent");
    }

    #[test]
    fn a_hung_restore_ends_at_its_bound() {
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let svc = fake_services_with(
            &home,
            None,
            StubCm {
                hang_restore: true,
                ..StubCm::default()
            },
        );
        let start = std::time::Instant::now();
        let outcome = run_boot_jobs(
            &svc,
            quick_bounds(),
            &gamelib_core::shutdown::Shutdown::new(),
        );
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "{:?}",
            start.elapsed()
        );
        assert_eq!(outcome.configure, "configured");
        assert_eq!(outcome.restore, "timed-out");
    }

    #[test]
    fn no_restore_is_attempted_once_shutdown_has_begun() {
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let svc = fake_services(&home, None);
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        shutdown.token().cancel();
        let outcome = run_boot_jobs(&svc, quick_bounds(), &shutdown);
        assert_eq!(outcome.restore, "skipped-shutting-down");
    }

    #[test]
    fn the_legacy_key_is_removed_once_and_an_absent_one_is_silent() {
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let user_data = home.root().join("userData");
        std::fs::create_dir_all(user_data.join("steam_store")).expect("dir");
        let host = StoreHost::new();
        let port = ShellConfigPort {
            store: open_store(&host, &user_data, CONFIG_ROW).expect("store"),
        };
        assert!(
            !legacy_token_cleanup(&port),
            "an absent key is not a removal"
        );
        port.set("refreshToken", Json::Str("legacy-value".into()))
            .expect("set");
        assert!(legacy_token_cleanup(&port));
        assert!(port.get("refreshToken").is_none());
        assert!(
            !legacy_token_cleanup(&port),
            "the line is logged only when the key was there"
        );
        assert!(LEGACY_TOKEN_LINE.contains("refreshToken"));
        assert!(!LEGACY_TOKEN_LINE.contains("legacy-value"));
    }

    #[test]
    fn marking_shutting_down_fences_the_installed_services_and_is_inert_without_any() {
        let _turn = slot_turn();
        steamsvc_mark_shutting_down();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let svc = fake_services(&home, None);
        services::install_for_test(Arc::clone(&svc));
        assert!(!svc.policy.is_shutting_down());
        let start = std::time::Instant::now();
        steamsvc_mark_shutting_down();
        assert!(start.elapsed() < Duration::from_millis(500), "no wait");
        assert!(svc.policy.is_shutting_down());
        services::reset_for_test();
    }

    #[test]
    fn a_helper_run_is_its_exit_code_or_a_fixed_category() {
        use gamelib_core::process::SpecOutput;
        let out = |code, timed_out, cancelled, signal| SpecOutput {
            code,
            stdout: "C:/secret/path".to_string(),
            stderr: "C:/secret/path".to_string(),
            timed_out,
            cancelled,
            truncated: false,
            signal,
        };
        assert_eq!(
            helper_result(&out(Some(0), false, false, None)),
            Ok(HelperExit { code: Some(0) })
        );
        assert_eq!(
            helper_result(&out(Some(3), false, false, None)),
            Ok(HelperExit { code: Some(3) })
        );
        assert_eq!(
            helper_result(&out(None, true, false, None)),
            Err("steamsvc:helper-timeout".to_string())
        );
        assert_eq!(
            helper_result(&out(None, false, true, None)),
            Err("steamsvc:helper-cancelled".to_string())
        );
        assert_eq!(
            helper_result(&out(None, false, false, None)),
            Err("steamsvc:helper-spawn-failed".to_string())
        );
        // A signal-ended child is a finished run with no code.
        assert_eq!(
            helper_result(&out(None, false, false, Some(9))),
            Ok(HelperExit { code: None })
        );
    }

    #[test]
    fn a_progress_report_passes_at_most_once_a_second() {
        let start = std::time::Instant::now();
        let mut throttle = Throttle::new(Duration::from_secs(1));
        assert!(throttle.admit(start));
        assert!(!throttle.admit(start + Duration::from_millis(400)));
        assert!(!throttle.admit(start + Duration::from_millis(999)));
        assert!(throttle.admit(start + Duration::from_millis(1000)));
        assert!(!throttle.admit(start + Duration::from_millis(1500)));
        assert!(throttle.admit(start + Duration::from_millis(2100)));
    }

    #[test]
    fn a_download_lands_on_its_final_name_only_when_whole() {
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let dest = home.root().join("SteamSetup.exe");
        let part = part_path(&dest);
        assert_eq!(part.file_name().unwrap(), "SteamSetup.exe.part");
        // Whole: renamed, no `.part` left.
        std::fs::write(&part, b"12345").expect("write part");
        assert_eq!(finish_download(&part, &dest, 5, Some(5)), Ok(()));
        assert!(dest.exists() && !part.exists());
        std::fs::remove_file(&dest).expect("clear");
        // No announced length: whatever arrived is whole.
        std::fs::write(&part, b"123").expect("write part");
        assert_eq!(finish_download(&part, &dest, 3, None), Ok(()));
        std::fs::remove_file(&dest).expect("clear");
        // Truncated: refused, removed, never launched.
        std::fs::write(&part, b"123").expect("write part");
        assert_eq!(
            finish_download(&part, &dest, 3, Some(5)),
            Err("download incomplete".to_string())
        );
        assert!(!dest.exists() && !part.exists());
    }

    /// A one-connection loopback stand-in for the installer's server: reads the request up to the blank line,
    /// writes `reply` as it is, then closes the connection, or keeps it open until the returned sender is dropped
    /// (`hold`), which is a server that has gone quiet in the middle of a body.
    fn serve_installer(reply: Vec<u8>, hold: bool) -> (String, std::sync::mpsc::Sender<()>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!(
            "http://{}/SteamSetup.exe",
            listener.local_addr().expect("addr")
        );
        let (release, released) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut seen: Vec<u8> = Vec::new();
            let mut buf = [0u8; 4096];
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(n) if n > 0 => seen.extend_from_slice(&buf[..n]),
                    _ => return,
                }
            }
            let _ = stream.write_all(&reply);
            let _ = stream.flush();
            if hold {
                // Ends when the test drops its sender.
                let _ = released.recv();
            }
        });
        (url, release)
    }

    fn with_content_length(announced: usize, body: &str) -> Vec<u8> {
        format!("HTTP/1.1 200 OK\r\nContent-Length: {announced}\r\nConnection: close\r\n\r\n{body}")
            .into_bytes()
    }

    fn chunked(chunks: &[&str], end_chunk: bool) -> Vec<u8> {
        let mut reply =
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
                .to_string();
        for chunk in chunks {
            reply.push_str(&format!("{:x}\r\n{chunk}\r\n", chunk.len()));
        }
        if end_chunk {
            reply.push_str("0\r\n\r\n");
        }
        reply.into_bytes()
    }

    #[test]
    fn a_body_cut_short_never_reaches_the_final_name_and_a_whole_one_replaces_an_older_file() {
        gamelib_steamcm::install_crypto_provider();
        let whole = "the whole installer";
        // (what the server sends, whether the download is accepted)
        let replies: [(&str, Vec<u8>, bool); 4] = [
            (
                "Content-Length 10, 4 bytes sent, connection closed",
                with_content_length(10, "abcd"),
                false,
            ),
            (
                "chunked body whose end chunk never comes",
                chunked(&["abcd", "efgh"], false),
                false,
            ),
            (
                "whole body with a Content-Length",
                with_content_length(whole.len(), whole),
                true,
            ),
            (
                "whole chunked body",
                chunked(&["the whole ", "installer"], true),
                true,
            ),
        ];
        for (what, reply, accepted) in replies {
            let home = FakeHome::new("gamelib-steamsvc-shell-");
            let dest = home.root().join("SteamSetup.exe");
            std::fs::write(&dest, b"older bytes").expect("seed an older file");
            let (url, _release) = serve_installer(reply, false);
            let progress = |_: u64, _: Option<u64>| {};
            let answer = tauri::async_runtime::block_on(download_whole(
                &url,
                &dest,
                &progress,
                &gamelib_core::shutdown::Shutdown::new(),
            ));
            assert_eq!(answer.is_ok(), accepted, "{what}: {answer:?}");
            assert!(!part_path(&dest).exists(), "{what}: no .part is left");
            let expected: &[u8] = if accepted {
                whole.as_bytes()
            } else {
                b"older bytes"
            };
            assert_eq!(
                std::fs::read(&dest).expect("final name"),
                expected,
                "{what}"
            );
        }
    }

    #[test]
    fn a_download_that_dies_mid_body_leaves_the_final_name_alone_and_the_next_one_finishes() {
        gamelib_steamcm::install_crypto_provider();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let dest = home.root().join("SteamSetup.exe");
        let part = part_path(&dest);

        // The server sends 4 of 10 bytes and goes quiet; the future is dropped, as when the app dies.
        let (url, release) = serve_installer(with_content_length(10, "abcd"), true);
        let task = {
            let dest = dest.clone();
            tauri::async_runtime::spawn(async move {
                let progress = |_: u64, _: Option<u64>| {};
                download_whole(
                    &url,
                    &dest,
                    &progress,
                    &gamelib_core::shutdown::Shutdown::new(),
                )
                .await
            })
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while std::fs::read(&part).ok().as_deref() != Some(b"abcd".as_slice()) {
            assert!(
                std::time::Instant::now() < deadline,
                "the 4 bytes never reached the .part"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        task.abort();
        let (ended, ends) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tauri::async_runtime::block_on(task);
            let _ = ended.send(());
        });
        ends.recv_timeout(Duration::from_secs(10))
            .expect("the abandoned download ended");
        drop(release);
        assert!(!dest.exists(), "nothing at the final name");
        assert_eq!(std::fs::read(&part).expect("the left-over .part"), b"abcd");

        // The next download clears the left-over `.part` and finishes whole.
        let whole = "the whole installer";
        let (url, _release) = serve_installer(with_content_length(whole.len(), whole), false);
        let progress = |_: u64, _: Option<u64>| {};
        let answer = tauri::async_runtime::block_on(download_whole(
            &url,
            &dest,
            &progress,
            &gamelib_core::shutdown::Shutdown::new(),
        ));
        assert_eq!(answer, Ok(()));
        assert_eq!(std::fs::read(&dest).expect("final name"), whole.as_bytes());
        assert!(!part.exists(), "the .part was replaced and renamed");
    }

    #[test]
    fn a_download_over_http_is_refused_before_any_request_or_file() {
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let dest = home.root().join("SteamSetup.exe");
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let progress = |_: u64, _: Option<u64>| {
            calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        };
        for url in [
            "http://cdn.example.test/SteamSetup.exe",
            "ftp://cdn.example.test/SteamSetup.exe",
            "file:///etc/passwd",
        ] {
            let answer = tauri::async_runtime::block_on(download_to(url, &dest, &progress));
            assert_eq!(
                answer,
                Err("refused: the installer URL is not https".to_string())
            );
        }
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(!dest.exists() && !part_path(&dest).exists());
    }

    #[test]
    fn the_sign_in_label_names_the_kind_only() {
        use gamelib_steamsvc::ports::Outcome;
        assert_eq!(sign_in_label(SignInChange::SignedIn), "signedIn");
        assert_eq!(sign_in_label(SignInChange::SignedOut), "signedOut");
        assert_eq!(
            sign_in_label(SignInChange::Verdict(Outcome::Expired)),
            "verdict"
        );
    }

    // -- the renderer's native channels (90-15) ---------------------------------------------------------------

    /// A host that does nothing: the steamsvc handlers never reach the native host.
    struct NoHost;
    impl crate::native_router::NativeHost for NoHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
    }

    fn router_ctx() -> Arc<NativeCtx> {
        Arc::new(NativeCtx::for_tests(Arc::new(NoHost), None))
    }

    /// Runs a native handler to completion on the async runtime, as `sidecar_invoke` awaits it.
    fn call(handler: InvokeHandler, args: Vec<Value>) -> Result<Value, String> {
        tauri::async_runtime::block_on(handler(router_ctx(), args))
    }

    /// The `invalid_args` tail of a refusal: its `code` and `channel`.
    fn refusal(err: &str) -> Value {
        let rest = err
            .strip_prefix(crate::ipc_contract::IPC_INVALID_ARGS_MARKER)
            .unwrap_or_else(|| panic!("no INVALID_ARGS marker in {err}"));
        serde_json::from_str(rest.trim()).expect("the tail is JSON")
    }

    #[test]
    fn a_qr_call_before_install_is_not_ready_and_never_a_fallback() {
        let _turn = slot_turn();
        assert_eq!(
            call(steam_start_qr, vec![]),
            Err("steamsvc:not-ready".to_string())
        );
        assert_eq!(
            call(steam_poll_qr, vec![]),
            Err("steamsvc:not-ready".to_string())
        );
    }

    #[test]
    fn a_qr_call_with_an_argument_is_refused_before_the_services_are_read() {
        let _turn = slot_turn();
        for (handler, channel) in [
            (steam_start_qr as InvokeHandler, "steamStartQR"),
            (steam_poll_qr as InvokeHandler, "steamPollQR"),
        ] {
            for args in [vec![json!(1)], vec![json!("x")]] {
                let err = call(handler, args).expect_err("an argument is refused");
                let tail = refusal(&err);
                assert_eq!(tail["code"], crate::ipc_contract::IPC_INVALID_ARGS);
                assert_eq!(tail["channel"], channel);
            }
        }
    }

    #[test]
    fn a_qr_start_answers_the_payload_the_golden_recorded() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-qr-");
        services::install_for_test(fake_services_with(
            &home,
            None,
            StubCm {
                qr_flow: true,
                ..StubCm::default()
            },
        ));
        // golden/signin_qr--start-poll-done: the start is done with the challenge, the next poll is waiting
        // (an unchanged challenge is not repeated).
        assert_eq!(
            call(steam_start_qr, vec![]),
            Ok(json!({ "status": "done", "challengeUrl": "https://s.team/q/1/synthetic-a" }))
        );
        assert_eq!(
            call(steam_poll_qr, vec![]),
            Ok(json!({ "status": "waiting" }))
        );
        services::reset_for_test();
    }

    #[test]
    fn a_qr_start_with_no_flow_answers_error_and_a_poll_without_a_start_waits() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-qr-");
        services::install_for_test(fake_services(&home, None));
        // golden/signin_qr--poll-without-start and --start-no-flow.
        assert_eq!(
            call(steam_poll_qr, vec![]),
            Ok(json!({ "status": "waiting" }))
        );
        assert_eq!(
            call(steam_start_qr, vec![]),
            Ok(json!({ "status": "error" }))
        );
        services::reset_for_test();
    }

    /// A seed that is signed in as a synthetic account.
    fn signed_in_seed() -> Value {
        json!({
            "isLoggedIn": true,
            "userData": { "username": "synthetic-user", "steamId": "76561190000000001" },
            "__internal__": { "gamelib": { "schemaVersion": 1 } }
        })
    }

    /// Every renderer-facing steamsvc invoke handler with a valid argument list.
    fn every_invoke_handler() -> Vec<(&'static str, InvokeHandler, Vec<Value>)> {
        vec![
            ("steamStartQR", steam_start_qr, vec![]),
            ("steamPollQR", steam_poll_qr, vec![]),
            ("steamPollCredential", steam_poll_credential, vec![]),
            (
                "steamStartCredentials",
                steam_start_credentials,
                vec![json!({ "username": "gabe", "password": "hunter2" })],
            ),
            ("steamSubmitGuard", steam_submit_guard, vec![json!("AB12C")]),
            ("getSteamUserInfo", get_steam_user_info, vec![]),
            ("checkSteamInstalled", check_steam_installed, vec![]),
            (
                "redeemSteamKey",
                redeem_steam_key,
                vec![json!({ "store": "steam", "key": "AAAAA-BBBBB-CCCCC" })],
            ),
            ("steamClientSetupStart", steam_client_setup_start, vec![]),
            (
                "steamClientSetupRecheck",
                steam_client_setup_recheck,
                vec![json!("570")],
            ),
        ]
    }

    #[test]
    fn every_renderer_channel_is_not_ready_before_the_install_and_never_a_fallback() {
        let _turn = slot_turn();
        for (channel, handler, args) in every_invoke_handler() {
            assert_eq!(
                call(handler, args),
                Err("steamsvc:not-ready".to_string()),
                "{channel}"
            );
        }
        assert_eq!(steam_logout(), Err("steamsvc:not-ready".to_string()));
    }

    #[test]
    fn the_secret_bearing_args_never_print_their_secrets() {
        let credentials = decode_credentials(&[json!({
            "username": "SENTINEL-ACCOUNT-7f3a",
            "password": "SENTINEL-PASSWORD-7f3a"
        })])
        .expect("a valid credentials argument");
        let guard = decode_guard_code(&[json!("SENTINEL-GUARD")]).expect("a valid guard code");
        let redeem = decode_redeem(&[json!({ "store": "steam", "key": "SENTINEL-KEY-7f3a" })])
            .expect("a valid redeem payload");
        for text in [
            format!("{credentials:?} {guard:?} {redeem:?}"),
            format!("{credentials:#?} {guard:#?} {redeem:#?}"),
        ] {
            assert!(!text.contains("SENTINEL"), "{text}");
            assert!(!text.contains("7f3a"), "{text}");
        }
        // The redeem payload's own redaction names what it hid.
        assert!(format!("{redeem:?}").contains("redacted"));
    }

    #[test]
    fn the_credentials_argument_is_strict_and_bounded() {
        let ok = |v: Value| decode_credentials(&[v]).is_ok();
        assert!(ok(json!({ "username": "gabe", "password": "hunter2" })));
        assert!(ok(
            json!({ "username": "u".repeat(64), "password": "p".repeat(1024) })
        ));
        assert!(!ok(json!({ "username": "u".repeat(65), "password": "p" })));
        assert!(!ok(
            json!({ "username": "u", "password": "p".repeat(1025) })
        ));
        assert!(!ok(json!({ "username": "", "password": "p" })));
        assert!(!ok(json!({ "username": "u", "password": "" })));
        assert!(!ok(json!({ "username": "u" })));
        assert!(!ok(json!({ "username": 1, "password": "p" })));
        assert!(!ok(json!({ "username": "u", "password": "p", "extra": 1 })));
        assert!(!ok(json!("gabe")));
        assert!(decode_credentials(&[]).is_err());
        assert!(
            decode_credentials(&[json!({ "username": "u", "password": "p" }), json!(1)]).is_err()
        );
        // The bound counts UTF-16 units as zod does: 33 astral characters are 66 units.
        assert!(!ok(
            json!({ "username": "\u{1F600}".repeat(33), "password": "p" })
        ));
        assert!(ok(
            json!({ "username": "\u{1F600}".repeat(32), "password": "p" })
        ));
    }

    #[test]
    fn the_guard_code_app_id_and_key_arguments_are_bounded_text() {
        assert!(decode_guard_code(&[json!("AB12C")]).is_ok());
        assert!(decode_guard_code(&[json!("X".repeat(16))]).is_ok());
        assert!(decode_guard_code(&[json!("X".repeat(17))]).is_err());
        assert!(decode_guard_code(&[json!("")]).is_err());
        assert!(decode_guard_code(&[json!(12345)]).is_err());
        assert!(decode_guard_code(&[]).is_err());
        assert!(decode_guard_code(&[json!("AB12C"), json!("extra")]).is_err());
        assert!(text_arg("steamClientSetupRecheck", &[json!("570")], APP_ID_MAX).is_ok());
        assert!(text_arg(
            "steamClientSetupRecheck",
            &[json!("a".repeat(65))],
            APP_ID_MAX
        )
        .is_err());
        assert!(decode_redeem(&[json!({ "store": "steam", "key": "k".repeat(64) })]).is_ok());
        assert!(decode_redeem(&[json!({ "store": "steam", "key": "k".repeat(65) })]).is_err());
        assert!(decode_redeem(&[json!({ "store": "gog", "key": "k" })]).is_err());
        assert!(decode_redeem(&[json!({ "store": "steam", "key": 1 })]).is_err());
        assert!(decode_redeem(&[json!({ "store": "steam", "key": "" })]).is_err());
        assert!(decode_redeem(&[json!({ "store": "steam", "key": "k", "extra": 1 })]).is_err());
        assert!(decode_redeem(&[Value::Null]).is_err());
        assert!(decode_redeem(&[]).is_err());
    }

    #[test]
    fn a_refused_secret_argument_names_its_path_and_code_and_never_its_value() {
        let _turn = slot_turn();
        let secret = "SENTINEL-CREDENTIAL-7f3a";
        let bad: Vec<(&str, InvokeHandler, Vec<Value>)> = vec![
            (
                "steamStartCredentials",
                steam_start_credentials,
                vec![json!({ "username": "gabe", "password": secret, secret: 1 })],
            ),
            (
                "steamStartCredentials",
                steam_start_credentials,
                vec![json!({ "username": 1, "password": secret })],
            ),
            (
                "steamStartCredentials",
                steam_start_credentials,
                vec![json!(secret)],
            ),
            (
                "steamSubmitGuard",
                steam_submit_guard,
                vec![json!({ "code": secret })],
            ),
            (
                "steamSubmitGuard",
                steam_submit_guard,
                vec![json!(secret.repeat(2))],
            ),
            (
                "redeemSteamKey",
                redeem_steam_key,
                vec![json!({ "store": "steam", "key": secret.repeat(4) })],
            ),
            (
                "redeemSteamKey",
                redeem_steam_key,
                vec![json!({ "store": secret, "key": secret })],
            ),
        ];
        for (channel, handler, args) in bad {
            let err = call(handler, args).expect_err("a bad argument is refused");
            assert!(!err.contains(secret), "{channel}: {err}");
            assert!(!err.contains("7f3a"), "{channel}: {err}");
            let tail = refusal(&err);
            assert_eq!(tail["code"], crate::ipc_contract::IPC_INVALID_ARGS);
            assert_eq!(tail["channel"], channel);
        }
    }

    #[test]
    fn a_bad_argument_is_refused_whether_or_not_the_services_are_installed() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-args-");
        let cases: Vec<(InvokeHandler, Vec<Value>)> = vec![
            (steam_poll_credential, vec![json!({})]),
            (steam_start_credentials, vec![json!({ "username": "gabe" })]),
            (steam_submit_guard, vec![json!("")]),
            (get_steam_user_info, vec![json!("x")]),
            (check_steam_installed, vec![json!(1)]),
            (get_steam_synced_at, vec![json!(1)]),
            (
                redeem_steam_key,
                vec![json!({ "store": "gog", "key": "k" })],
            ),
            (steam_client_setup_start, vec![json!("x")]),
            (steam_client_setup_recheck, vec![json!(570)]),
        ];
        for installed in [false, true] {
            if installed {
                services::install_for_test(fake_services(&home, None));
            }
            for (handler, args) in cases.clone() {
                let err = call(handler, args).expect_err("refused");
                assert!(
                    err.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER),
                    "{err}"
                );
            }
        }
        services::reset_for_test();
    }

    #[test]
    fn the_credential_and_guard_channels_answer_the_payloads_their_goldens_recorded() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-cred-");
        services::install_for_test(fake_services(&home, None));
        // golden/signin_credentials: a poll before any attempt waits; a CM that refuses the start is an error; a
        // guard code with no live flow is expired.
        assert_eq!(
            call(steam_poll_credential, vec![]),
            Ok(json!({ "status": "waiting" }))
        );
        assert_eq!(
            call(
                steam_start_credentials,
                vec![json!({ "username": "gabe", "password": "hunter2" })]
            ),
            Ok(json!({ "status": "error" }))
        );
        assert_eq!(
            call(steam_submit_guard, vec![json!("AB12C")]),
            Ok(json!({ "status": "error", "reason": "expired" }))
        );
        services::reset_for_test();
    }

    #[test]
    fn the_identity_and_install_reads_answer_what_the_typescript_did() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-ident-");
        // A signed-out profile has no userData: null, where the TypeScript answered undefined.
        services::install_for_test(fake_services(&home, None));
        assert_eq!(call(get_steam_user_info, vec![]), Ok(Value::Null));
        let svc = services::current().expect("installed");
        assert_eq!(
            call(check_steam_installed, vec![]),
            Ok(Value::Bool(svc.client_setup.is_steam_client_installed()))
        );
        drop(svc);
        services::reset_for_test();

        let home = FakeHome::new("gamelib-steamsvc-ident-");
        services::install_for_test(fake_services(&home, Some(&signed_in_seed())));
        assert_eq!(
            call(get_steam_user_info, vec![]),
            Ok(json!({ "username": "synthetic-user", "steamId": "76561190000000001" }))
        );
        services::reset_for_test();
    }

    #[test]
    fn the_synced_at_read_is_the_owners_stamp_or_null() {
        let _turn = slot_turn();
        let answer = call(get_steam_synced_at, vec![]).expect("a read never fails");
        let expected = OwnerPort::synced_at(&ShellOwnerPort).map_or(Value::Null, Value::from);
        assert_eq!(answer, expected);
        assert!(answer.is_null() || answer.is_u64(), "{answer}");
    }

    #[test]
    fn the_redeem_boundary_and_a_refused_session_answer_the_recorded_payloads() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-redeem-");
        services::install_for_test(fake_services(&home, None));
        // golden/redeem--not-connected: no session can be leased, so the redeem never leaves and the answer is the
        // generic error with the not-connected copy. The key is in no part of the answer.
        let answer = call(
            redeem_steam_key,
            vec![json!({ "store": "steam", "key": "AAAAA-BBBBB-CCCCC" })],
        )
        .expect("a valid payload is answered");
        assert_eq!(
            answer,
            json!({ "store": "steam", "outcome": "error", "message": "not-connected" })
        );
        assert!(!answer.to_string().contains("AAAAA"));
        services::reset_for_test();
    }

    #[test]
    fn the_client_setup_channels_answer_the_recorded_payloads() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-client-");
        services::install_for_test(fake_services(&home, None));
        // golden/client_setup: a non-numeric appId is refused before any probe with its own status (the golden's
        // documented delta, quick 261204-vzf); the Linux guided install opens the download page, and a spawner that
        // cannot is the recorded error.
        assert_eq!(
            call(steam_client_setup_recheck, vec![json!("abc")]),
            Ok(json!({
                "status": "invalid-app-id",
                "ready": false,
                "error": "Invalid appId: \"abc\""
            }))
        );
        let start = call(steam_client_setup_start, vec![]).expect("answered");
        assert_eq!(start["status"], "error");
        assert!(start["error"]
            .as_str()
            .is_some_and(|e| e.starts_with("Failed to open ")));
        services::reset_for_test();
    }

    #[test]
    fn logout_steam_starts_the_sign_out_and_clears_the_stored_account() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-logout-");
        let svc = fake_services(&home, Some(&signed_in_seed()));
        services::install_for_test(Arc::clone(&svc));
        assert!(svc.config.get("isLoggedIn").is_some());
        assert_eq!(steam_logout(), Ok(()));
        // The sign-out runs on the async runtime: wait for it to clear the stored account. It deletes
        // `isLoggedIn` before `userData`, so wait on both keys: waiting on the first alone raced the
        // second delete under a loaded full-workspace run.
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while (svc.config.get("isLoggedIn").is_some() || svc.config.get("userData").is_some())
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(svc.config.get("isLoggedIn").is_none());
        assert!(svc.config.get("userData").is_none());
        services::reset_for_test();
    }

    /// An emitter that keeps every push, for the notice tests.
    #[derive(Default)]
    struct RecEmit {
        pushed: StdMutex<Vec<(String, Vec<Value>)>>,
    }

    impl gamelib_core::emitter::FrontendEmitter for RecEmit {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.pushed
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((channel.to_string(), args));
        }
    }

    impl RecEmit {
        fn pushes(&self) -> Vec<(String, Vec<Value>)> {
            self.pushed
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        }
    }

    /// The services' token store of these tests refuses every delete, so a sign-out here runs a failed delete (quick
    /// 261203-a4l). The sign-out still completes, and the user is told once, in one `showDialog` push.
    #[test]
    fn a_sign_out_whose_token_delete_fails_still_signs_out_and_shows_one_dialog() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-logout-notice-");
        let emitter = Arc::new(RecEmit::default());
        // An empty catalogue: no test reads the operator's real profile, and the text is the English default.
        let sink = Arc::new(ShellSignInSink::new(
            emitter.clone(),
            Box::new(|| Arc::new(Catalog::default())),
        ));
        let svc = fake_services_with_sink(&home, Some(&signed_in_seed()), StubCm::default(), sink);
        services::install_for_test(Arc::clone(&svc));
        assert_eq!(steam_logout(), Ok(()));
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while (svc.config.get("isLoggedIn").is_some() || emitter.pushes().is_empty())
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(svc.config.get("isLoggedIn").is_none());
        assert!(svc.config.get("userData").is_none());
        assert_eq!(
            emitter.pushes(),
            vec![(
                "showDialog".to_string(),
                vec![
                    json!("Sign-out incomplete"),
                    json!(notice_text(TokenNotice::NotRemoved).body),
                    json!("ERROR"),
                    Value::Null,
                ]
            )]
        );
        services::reset_for_test();
    }

    /// The text the dialog falls back to is the text of the real `public/locales/en` entry under the key the table
    /// names: a mistyped key or a drifted text fails here, and a missing key cannot pass by falling back to its own
    /// default (the lookup's default is a sentinel).
    #[test]
    fn each_token_notice_is_an_error_dialog_in_the_catalogue_s_words() {
        let locales = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("public")
            .join("locales");
        let catalog = Catalog::load(&locales, "en");
        let none = serde_json::Map::new();
        for notice in [TokenNotice::NotRemoved, TokenNotice::NotSaved] {
            let text = notice_text(notice);
            assert_eq!(
                catalog.t_unescaped(text.title_key, "SENTINEL", &none),
                text.title,
                "{}: title",
                notice.as_str()
            );
            assert_eq!(
                catalog.t_unescaped(text.body_key, "SENTINEL", &none),
                text.body,
                "{}: body",
                notice.as_str()
            );
            assert_eq!(
                notice_frame(&catalog, notice).args(),
                vec![
                    json!(text.title),
                    json!(text.body),
                    json!("ERROR"),
                    Value::Null
                ]
            );
        }
    }

    #[test]
    fn the_refresh_host_refuses_any_helper_but_the_bundled_one() {
        let root = std::env::temp_dir().join(format!("gamelib-t9059-{}", std::process::id()));
        let bundled_dir = root.join("app/public/bin/arm64/darwin");
        let planted_dir = root.join("planted");
        std::fs::create_dir_all(&bundled_dir).unwrap();
        std::fs::create_dir_all(&planted_dir).unwrap();
        let bundled = bundled_dir.join("steam-bridge-helper");
        let planted = planted_dir.join("steam-bridge-helper");
        std::fs::write(&bundled, b"").unwrap();
        std::fs::write(&planted, b"").unwrap();

        // The bundled helper reaches the host, as the same string.
        assert_eq!(
            guarded_helper_path(Some(bundled.clone())),
            Some(bundled.to_string_lossy().into_owned())
        );
        // No bundled helper known, or one that is not on disk: no Mac Steam source.
        assert_eq!(guarded_helper_path(None), None);
        assert_eq!(
            guarded_helper_path(Some(bundled_dir.join("steam-bridge-helper-missing"))),
            None
        );
        // Anything else the shell could be handed is refused by the check itself.
        let ok = |p: &str, b: Option<&Path>| helper_path_ok(p, b);
        for path in [
            "steam-bridge-helper",
            "/bin/sh",
            "/tmp/steam-bridge-helper/../sh",
            "/tmp/../steam-bridge-helper",
            "/tmp/not-steam-bridge-helper",
            "/tmp/x/steam-bridge-helper",
            "",
        ] {
            assert!(!ok(path, Some(&bundled)), "{path}");
        }
        assert!(
            !ok(planted.to_str().unwrap(), Some(&bundled)),
            "a planted copy under the helper's name passed"
        );
        assert!(
            !ok(bundled.to_str().unwrap(), None),
            "no bundled helper known, yet a path passed"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// T-90-59: a `steamsvc_refresh` call cannot name a helper: its args carry no such field, so the one path the
    /// Refresh host spawns is the shell's own.
    #[test]
    fn the_refresh_args_carry_no_helper_path() {
        let contract = include_str!("ipc_contract.rs");
        let start = contract
            .find("pub(crate) struct SteamsvcRefreshArgsRootsBridgeBottlesItem")
            .expect("the refresh args are in the contract");
        let end = contract[start..]
            .find("impl SteamsvcRefreshArgs {")
            .expect("the refresh args impl follows");
        let region = &contract[start..start + end];
        assert!(
            region.contains("bridge_root_by_app"),
            "the region is the refresh args"
        );
        assert!(!region.contains("helper"), "{region}");
    }

    /// What the backfill's PICS read was asked: the lease, the apps and whether tokens were requested.
    type PicsCall = (u32, Vec<u32>, bool);

    /// A CM that records every product-info read and answers it as down (so a test never reaches the real Steam
    /// services, and nothing is written), and holds no session.
    struct RecordingCm {
        reads: StdMutex<Vec<PicsCall>>,
        /// When set, the next read tells `started` and then blocks until `go` is sent (one-shot).
        gate: StdMutex<Option<(std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>)>>,
    }

    impl gamelib_steaminstall::ports::InstallCm for RecordingCm {
        fn acquire(&self, _: &str, _: Option<&str>) -> gamelib_steaminstall::ports::Acquired {
            gamelib_steaminstall::ports::Acquired::Refused {
                refusal: "not-signed-in".to_string(),
            }
        }
        fn acquire_open(&self, _: &str) -> Option<u32> {
            None
        }
        fn release(&self, _: u32) {}
        fn licenses(&self, _: u32) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn product_info(
            &self,
            lease_id: u32,
            apps: Vec<u32>,
            _packages: Vec<u32>,
            incl_tokens: bool,
            _timeout: Option<std::time::Duration>,
        ) -> Result<Value, String> {
            self.reads.lock().unwrap_or_else(|e| e.into_inner()).push((
                lease_id,
                apps,
                incl_tokens,
            ));
            let gate = self.gate.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some((started, go)) = gate {
                let _ = started.send(());
                let _ = go.recv();
            }
            Err("down".to_string())
        }
        fn depot_key(&self, _: u32, _: u32, _: u32) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn manifest_request_code(
            &self,
            _: u32,
            _: u32,
            _: u32,
            _: String,
            _: String,
        ) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn content_servers(&self, _: u32, _: Option<u32>) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn anon_product_info(
            &self,
            _: Vec<u32>,
            _: Vec<u32>,
            _: bool,
            _: Option<std::time::Duration>,
        ) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn ensure_client_ready(&self, _: &str) -> Value {
            json!({ "status": "needs-install", "ready": false })
        }
        fn persisted_steam_id64(&self) -> Option<String> {
            None
        }
    }

    /// A store that holds no `.bridge` record for any app and refuses every write.
    struct EmptyBridgeStore;

    impl gamelib_steambridge::ports::BridgeStore for EmptyBridgeStore {
        fn bridge_record(&self, _app_id: &str) -> Option<Value> {
            None
        }
        fn replace_bridge_record(&self, _a: &str, _r: Option<Value>) -> Result<bool, String> {
            Ok(false)
        }
    }

    fn bridge_ctx_over(cm: Arc<RecordingCm>) -> gamelib_steambridge::ports::BridgeCtx {
        let home = PathBuf::from("/gamelib-steambackfill-test-home");
        gamelib_steambridge::ports::BridgeCtx {
            store: Arc::new(EmptyBridgeStore),
            paths: gamelib_steambridge::ports::BridgePaths {
                user_home: home.clone(),
                built_shim86: home.join("steam_api.dll"),
                built_shim64: home.join("steam_api64.dll"),
            },
            scans: Arc::new(gamelib_steambridge::prod::InProcessScans),
            cm,
            shutdown: gamelib_core::shutdown::Shutdown::new(),
        }
    }

    /// 95-11: no bridge context installed means nothing to record, and no read of any kind.
    #[test]
    fn the_bridge_backfill_without_a_context_records_nothing() {
        assert_eq!(run_bridge_backfill(None, 3, &["10".to_string()]), 0);
    }

    /// 95-11: the shell's backfill reaches `backfill_launch_targets` with the Refresh's own lease: one bulk read on
    /// that lease, for the numeric ids that hold no stored target, with tokens. A read that fails records 0 and never
    /// fails the caller (P-03). The CM is a recording stand-in, so no test reaches the real Steam.
    #[test]
    fn the_bridge_backfill_reads_pics_once_on_the_held_lease_and_fails_soft() {
        let cm = Arc::new(RecordingCm {
            reads: StdMutex::new(Vec::new()),
            gate: StdMutex::new(None),
        });
        let ctx = bridge_ctx_over(Arc::clone(&cm));
        let ids = ["10", "20", "not-an-app"].map(String::from);
        assert_eq!(run_bridge_backfill(Some(&ctx), 7, &ids), 0);
        assert_eq!(
            *cm.reads.lock().unwrap_or_else(|e| e.into_inner()),
            vec![(7, vec![10, 20], true)]
        );
    }

    /// WR-02: the backfill's blocking worker holds a shutdown registrant for exactly as long as it runs, so a Refresh
    /// the shutdown cut short leaves a worker the exit can see (and name), not unaccounted work on a released lease.
    #[test]
    fn the_bridge_backfill_worker_holds_a_shutdown_registrant_until_it_ends() {
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (go_tx, go_rx) = std::sync::mpsc::channel();
        let cm = Arc::new(RecordingCm {
            reads: StdMutex::new(Vec::new()),
            gate: StdMutex::new(Some((started_tx, go_rx))),
        });
        let ctx = Arc::new(bridge_ctx_over(Arc::clone(&cm)));
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        let worker = spawn_registered_backfill(
            &shutdown,
            Some(ctx),
            7,
            vec!["10".to_string(), "20".to_string()],
        );
        started_rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the worker reached its PICS read");
        // Drain with no budget: the Refresh side is gone and the worker is still inside its read.
        assert_eq!(
            shutdown.drain(std::time::Duration::ZERO),
            ["steam-bridge-backfill"]
        );
        go_tx.send(()).expect("the read is waiting");
        assert_eq!(tauri::async_runtime::block_on(worker).unwrap_or(99), 0);
        assert!(
            shutdown.drain(std::time::Duration::ZERO).is_empty(),
            "the registrant is released when the worker ends"
        );
    }
}
