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
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::global;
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
    ConfigPort, HelperExit, OwnerPort, PortFuture, SignInChange, SignInSink, SpawnPort,
};
use gamelib_steamsvc::refresh::RefreshHost;
use gamelib_steamsvc::services::{self, ClientConfig, Services, ServicesConfig};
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

/// What the services tell the sign-in probe owner. Labels only: nothing here carries a token, an account name or
/// a SteamID.
pub(crate) struct ShellSignInSink;

impl SignInSink for ShellSignInSink {
    fn changed(&self, change: SignInChange) {
        shell_eprintln!("[shell] steamsvc sign-in change: {}", sign_in_label(change));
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

/// The spawner and downloader the client setup uses. Task 3 of 90-14 fills the helper spawn and the download.
pub(crate) struct ShellSpawnPort {
    host: Arc<dyn native_router::NativeHost>,
}

impl SpawnPort for ShellSpawnPort {
    fn open_url(&self, url: &str) -> Result<(), String> {
        native_handlers::open_external_url(&self.host, url.to_string())
    }

    fn spawn_helper<'a>(
        &'a self,
        _program: &'a str,
        _argv: &'a [String],
    ) -> PortFuture<'a, Result<HelperExit, String>> {
        Box::pin(async { Err("steamsvc:spawn-unavailable".to_string()) })
    }

    fn download<'a>(
        &'a self,
        _url: &'a str,
        _dest: &'a Path,
        _progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
    ) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async { Err("steamsvc:download-unavailable".to_string()) })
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
    Some(Services::new(ServicesConfig {
        cm: Arc::new(SteamCmPort),
        config: Arc::new(ShellConfigPort { store: config }),
        token_source: steam_secrets::steam_token_source(),
        clock: Arc::new(SystemClock),
        sink: Arc::new(ShellSignInSink),
        emitter: Arc::new(TauriFrontendEmitter(app.clone())),
        owner: Arc::new(ShellOwnerPort),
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
            helper_path: bundled_bridge_helper_path(app)
                .map(|path| path.to_string_lossy().into_owned()),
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
    let Some(built) = build_services(app, store_host, user_data, PathBuf::from(home)) else {
        shell_eprintln!(
            "[shell] steamsvc not installed: a store or the known-fix context is missing"
        );
        return false;
    };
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

/// The installed services, or the not-ready refusal.
fn installed() -> Result<Arc<Services>, String> {
    services::current().ok_or_else(|| "steamsvc:not-ready".to_string())
}

/// `steamsvc_probe_credential`: the Steam boot sign-in probe. Answers `"unknown"`, `"healthy"` or `"expired"`.
pub(crate) fn rpc_steamsvc_probe_credential(args: &[Value]) -> Result<Value, String> {
    SteamsvcProbeCredentialArgs::from_args(args)?;
    let svc = installed()?;
    let outcome = asyncapi::block_on(svc.probe_credential())?;
    shell_eprintln!("[shell] steamsvc_probe_credential: {}", outcome.as_str());
    Ok(Value::String(outcome.as_str().to_string()))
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

    /// A CM port that refuses everything: the tests that use it never reach the CM.
    pub(super) struct StubCm;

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
            signin_status(f: String),
            signin_cancel(f: String),
            wrap_restore_if_owed(t: RestoreTrigger),
            refresh(a: Value),
            shutdown_all(b: std::time::Duration),
        );
        fn configure(&self, _app_folder: String) -> PortFuture<'_, Result<Value, String>> {
            Box::pin(async { Ok(json!({})) })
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
            Box::pin(async { Err("stub".to_string()) })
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
            cm: Arc::new(StubCm),
            config: Arc::new(ShellConfigPort { store: config }),
            token_source: Arc::new(UnavailableTokenSource),
            clock: Arc::new(SystemClock),
            sink: Arc::new(ShellSignInSink),
            emitter: Arc::new(NoEmit),
            owner: Arc::new(ShellOwnerPort),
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
}
