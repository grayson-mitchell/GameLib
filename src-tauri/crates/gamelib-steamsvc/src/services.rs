//! The services assembly (Phase 90, 90-14, SC2, D-10): every piece of this crate built over one set of ports and
//! shared, plus the one install slot the shell's rustInvoke handlers read.
//!
//! [`Services::new`] wires the pieces the way the TypeScript `SteamUser` shared them: ONE [`CachedToken`] (the boot
//! probe and the first Refresh are one Keychain read), ONE [`AuthTriggerState`] (a grant armed by a dispatch is
//! consumed by the Refresh that dispatch triggered), ONE [`SessionPolicy`] (with the configure gate in front of every
//! call that opens or checks a session, which the goldens built without) and ONE [`SignIn`]. The ports are the
//! shell's: the Keychain, the `steam_store/config` document, the emitter, the sign-in sink, the owner and the
//! spawner. This module reads no environment variable and starts no task or timer.
//!
//! The handler-facing methods return the wire shapes the TS shim layer (90-16) receives, and none of them takes or
//! returns a token (T-90-42): an acquire answers a lease id, a SteamID and the licence list; the token stays in the
//! [`CachedToken`] and the CM port.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use gamelib_core::shutdown::Shutdown;
use gamelib_store::host::Store;
use serde_json::{json, Value};

use crate::client_setup::{ClientPlatform, ClientSetup, EnsureReply, SteamPathSetting};
use crate::configure::ConfigureGate;
use crate::ports::{
    BridgeBackfill, Clock, CmPort, ConfigPort, Emitter, Outcome, OwnerPort, SignInSink, SpawnPort,
    TokenSource,
};
use crate::probe::probe_credential_presence;
use crate::refresh::{refresh, RefreshCall, RefreshDeps, RefreshHost, RefreshOutcome};
use crate::session::{AcquireReply, SessionPolicy};
use crate::signin::SignIn;
use crate::token::CachedToken;
use crate::trigger::{AuthTriggerState, SteamAuthTrigger};

/// What the client setup needs that is the host's to resolve.
pub struct ClientConfig {
    pub platform: ClientPlatform,
    pub home: PathBuf,
    /// The Steam support directory (`steam_store`); the installer lands under `<it>/redist`.
    pub support_dir: PathBuf,
    /// `defaultSteamPath`, read fresh on each question.
    pub default_steam_path: SteamPathSetting,
}

/// Everything [`Services::new`] builds from. Each field is a port or a fact the shell supplies.
pub struct ServicesConfig {
    pub cm: Arc<dyn CmPort>,
    pub config: Arc<dyn ConfigPort>,
    pub token_source: Arc<dyn TokenSource>,
    pub clock: Arc<dyn Clock>,
    pub sink: Arc<dyn SignInSink>,
    pub emitter: Arc<dyn Emitter>,
    pub owner: Arc<dyn OwnerPort>,
    /// The bridge launch-target backfill a CM-path Refresh runs after its apply.
    pub backfill: Arc<dyn BridgeBackfill>,
    pub spawn: Arc<dyn SpawnPort>,
    /// The app folder the CM client is configured with (`steamcm_configure`).
    pub app_folder: String,
    /// The `steam_metadata` cache store.
    pub metadata: Arc<Store>,
    /// The shutdown handle a Refresh registers with; the shell passes `gamelib_core::shutdown::global().clone()`.
    pub shutdown: Shutdown,
    pub host: RefreshHost,
    pub client: ClientConfig,
}

/// The Steam services of one process.
pub struct Services {
    pub cm: Arc<dyn CmPort>,
    pub config: Arc<dyn ConfigPort>,
    pub token: Arc<CachedToken>,
    pub trigger: Arc<AuthTriggerState>,
    pub gate: Arc<ConfigureGate>,
    pub policy: Arc<SessionPolicy>,
    pub sign_in: Arc<SignIn>,
    pub client_setup: Arc<ClientSetup>,
    pub refresh: RefreshDeps,
}

impl Services {
    pub fn new(config: ServicesConfig) -> Services {
        let ServicesConfig {
            cm,
            config: doc,
            token_source,
            clock,
            sink,
            emitter,
            owner,
            backfill,
            spawn,
            app_folder,
            metadata,
            shutdown,
            host,
            client,
        } = config;
        let token = Arc::new(CachedToken::new(token_source, Arc::clone(&clock)));
        let trigger = Arc::new(AuthTriggerState::new());
        let gate = Arc::new(ConfigureGate::new(Arc::clone(&cm), app_folder));
        let policy = Arc::new(
            SessionPolicy::new(
                Arc::clone(&cm),
                Arc::clone(&doc),
                Arc::clone(&token),
                Arc::clone(&trigger),
                Arc::clone(&sink),
            )
            .with_configure_gate(Arc::clone(&gate)),
        );
        let sign_in = SignIn::new(
            Arc::clone(&policy),
            Arc::clone(&token),
            Arc::clone(&trigger),
            Arc::clone(&doc),
            sink,
            Arc::clone(&cm),
        );
        let client_setup = Arc::new(ClientSetup::new(
            client.platform,
            client.home,
            client.support_dir,
            client.default_steam_path,
            spawn,
            Arc::clone(&emitter),
        ));
        let refresh = RefreshDeps::new(
            Arc::clone(&policy),
            Arc::clone(&trigger),
            Arc::clone(&cm),
            owner,
            emitter,
            backfill,
            metadata,
            clock,
            shutdown,
            host,
        );
        Services {
            cm,
            config: doc,
            token,
            trigger,
            gate,
            policy,
            sign_in,
            client_setup,
            refresh,
        }
    }

    /// `probeCredentialPresence`: `unknown` for a signed-out account, else `healthy` or `expired` from the one
    /// shared token read. A second probe makes no Keychain call.
    pub async fn probe_credential(&self) -> Outcome {
        probe_credential_presence(&*self.config, &self.trigger, &self.token).await
    }

    /// `acquireAuthenticated` for the shim: `{ok:true, leaseId, steamId, licenses}` or `{ok:false, refusal}`.
    pub async fn session_acquire(&self, reason: &str) -> Value {
        self.policy.acquire(reason).await.to_wire()
    }

    /// `acquireOpen` for the shim: the same success shape, or `{ok:false}` when no session is already open.
    pub async fn session_acquire_open(&self, reason: &str) -> Value {
        match self.policy.acquire_open(reason).await {
            Some(grant) => AcquireReply::Granted(grant).to_wire(),
            None => json!({ "ok": false }),
        }
    }

    /// `ensureSteamClientReady`'s answer for one app (`{status, ready, error?}`).
    pub fn ensure_client_ready(&self, app_id: &str) -> EnsureReply {
        self.client_setup.ensure_steam_client_ready(app_id)
    }

    /// Notes a deliberate trigger. The shell's channel never admits `boot-probe`: only the probe op notes it (T-49-16).
    pub fn note_auth_trigger(&self, trigger: SteamAuthTrigger) {
        self.trigger.note(trigger);
    }

    /// `noteRefreshTrigger`: through the crate's origin allowlist (an unknown origin is `startup`).
    pub fn note_refresh_trigger(&self, runner: Option<&str>, origin: Option<&str>) {
        self.trigger.note_refresh_trigger(runner, origin);
    }

    /// One whole Refresh (SC1).
    pub async fn refresh(&self, call: RefreshCall) -> RefreshOutcome {
        refresh(&self.refresh, call).await
    }

    /// `releaseForShutdown`'s fence: a late acquire opens no new session. Never waits.
    pub fn mark_shutting_down(&self) {
        self.policy.mark_shutting_down();
    }
}

static SLOT: RwLock<Option<Arc<Services>>> = RwLock::new(None);

/// Installs the process's one [`Services`]. `false` when one is already installed (the first stays).
pub fn install(services: Arc<Services>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(services);
    true
}

/// The installed services, `None` before the shell's boot installed them.
pub fn current() -> Option<Arc<Services>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed services (a test's own).
pub fn install_for_test(services: Arc<Services>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(services);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}
