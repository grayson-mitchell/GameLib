//! The shell's [`TokenSource`] for the Steam refresh token (Phase 90, D-10, SC2): the one slot the sidecar's
//! `SidecarKeyringTokenStore` already uses, behind the cache in `gamelib-steamsvc`'s `CachedToken`.
//!
//! The token stays in the keyring slot `steam-refresh-token` under the unchanged `KEYRING_SERVICE`.
//! [`KeyringSteamTokenSource`] makes exactly the `Entry` calls `keyring_dispatch` and `info_secrets.rs` make
//! (the shared `keyring_*_account` core there, one bounded read through `KEYRING_READ_TIMEOUT`), resolves the
//! account through `keyring_account`'s allowlist (so a renamed slot fails a test here and the crate names no
//! account), and logs only the channel label, the account and the outcome. The signed binary's Keychain ACL
//! therefore sees the same item as before and no new prompt appears (SC3 of Phase 85). A value never reaches a
//! log line or an error: the errors it answers are the fixed categories `timeout` and `unavailable` (T-28-04).
//!
//! The Keychain call blocks (it can wait on a person answering a prompt), so each call runs on the blocking
//! pool holding a `steam-keychain` shutdown registrant for exactly as long as it really runs: an exit waits for
//! an abandoned call within the one exit budget, and once shutdown has begun no new call starts.
//!
//! [`DevVaultSteamTokenSource`] is the Steam half of the plaintext dev vault. It
//! exists so `pnpm tauri:dev` keeps its no-Keychain-prompt property, and it is used only when
//! `GAMELIB_DEV_SECRET_VAULT` is exactly `1` AND `tauri::is_dev()` is true.
//! The vault exists only in a `tauri dev` build (`cfg(all(dev, debug_assertions))`, emitted by tauri-build), so
//! a release or packaged binary has no vault code. It shares the vault file,
//! `<temp>/gamelib-dev-secret-vault.json`, with the info and Humble sources
//! (the O_NOFOLLOW read, the exclusive-create-then-rename write and the one in-process read-modify-write mutex
//! all live in `info_secrets.rs`), under the key the TS vault uses (`steam-refresh-token`).
//!
//! `gamelib-steamsvc` has no `keyring` dependency: this file is where the Keychain meets the crate.

use super::*;

use std::path::Path;

use gamelib_steamsvc::ports::{PortFuture, TokenFailure, TokenSource};
use gamelib_steamsvc::trigger::SteamAuthTrigger;

use crate::info_secrets::{
    keyring_delete_account, keyring_read_account, keyring_write_account, SourceKind,
};
#[cfg(all(dev, debug_assertions))]
use crate::info_secrets::{open_vault, DevVaultSecretSource, DEV_SECRET_VAULT_ENV};

/// The renderer-facing slot name of the Steam refresh token in the keyring allowlist.
const SLOT_NAME: &str = "steam-refresh-token";

#[cfg(all(dev, debug_assertions))]
/// The key the token has in the vault file (the TS vault's Steam key, verbatim).
const VAULT_KEY: &str = "steam-refresh-token";

/// The label a log line carries for each operation (`keyring {channel} account=... outcome=...`).
const CHANNEL_READ: &str = "steam_token_get";
const CHANNEL_WRITE: &str = "steam_token_set";
const CHANNEL_CLEAR: &str = "steam_token_delete";

/// The Keychain account of the token, resolved through `keyring_account`'s allowlist: this file names no
/// account of its own, so a slot the allowlist drops answers `keyring:unknown-slot` instead of reaching an
/// arbitrary Keychain entry (T-90-17).
pub(crate) fn token_account() -> Result<&'static str, String> {
    keyring_account(SLOT_NAME)
}

/// The failure a `keyring_*_account` category crosses into the crate as: `timeout` is the shell's own read
/// bound, every other answer is unavailable.
fn failure_of(category: &str) -> TokenFailure {
    if category == "timeout" {
        TokenFailure::Timeout
    } else {
        TokenFailure::Unavailable
    }
}

/// The label a read's log line carries for what asked: the auth trigger's own word, so the count of
/// `issuing` lines per trigger can be checked against an observed Keychain prompt count. Anything that is not
/// one of the seven trigger words is `unspecified`, so the free text the crate hands over never reaches a log.
fn trigger_label(trigger: &str) -> &'static str {
    SteamAuthTrigger::from_label(trigger).map_or("unspecified", SteamAuthTrigger::as_str)
}

/// The line announcing a real Keychain read before it is issued (the one call that can raise an approval
/// prompt), as the TS slot store logged it.
fn issuing_message(account: &'static str, trigger: &str) -> String {
    format!(
        "keyring {CHANNEL_READ} account={account} issuing (may prompt) trigger={}",
        trigger_label(trigger)
    )
}

/// Runs one blocking secret call on the blocking pool holding a `steam-keychain` shutdown registrant for
/// exactly as long as the call really runs (the registrant moves into the closure). `None` once shutdown has
/// begun, or when the call panicked.
async fn offload<R, F>(work: F) -> Option<R>
where
    R: Send + 'static,
    F: FnOnce() -> R + Send + 'static,
{
    let shutdown = gamelib_core::shutdown::global();
    if shutdown.token().is_cancelled() {
        return None;
    }
    let registrant = shutdown.register("steam-keychain");
    tauri::async_runtime::spawn_blocking(move || {
        let _registrant = registrant;
        work()
    })
    .await
    .ok()
}

/// The Keychain-backed source: the production [`TokenSource`] unless the dev vault is in use.
pub(crate) struct KeyringSteamTokenSource;

impl TokenSource for KeyringSteamTokenSource {
    fn read(&self, trigger: String) -> PortFuture<'_, Result<Option<String>, TokenFailure>> {
        Box::pin(async move {
            offload(move || {
                token_account()
                    .and_then(|account| {
                        shell_log(&issuing_message(account, &trigger));
                        keyring_read_account(CHANNEL_READ, account)
                    })
                    .map_err(|category| failure_of(&category))
            })
            .await
            .unwrap_or(Err(TokenFailure::Unavailable))
        })
    }

    fn write(&self, token: String) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async move {
            offload(move || {
                token_account()
                    .and_then(|account| keyring_write_account(CHANNEL_WRITE, account, &token))
                    .map_err(|category| failure_of(&category))
            })
            .await
            .unwrap_or(Err(TokenFailure::Unavailable))
        })
    }

    fn clear(&self) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async move {
            offload(|| {
                token_account()
                    .and_then(|account| keyring_delete_account(CHANNEL_CLEAR, account))
                    .map_err(|category| failure_of(&category))
            })
            .await
            .unwrap_or(Err(TokenFailure::Unavailable))
        })
    }
}

#[cfg(all(dev, debug_assertions))]
/// The plaintext dev vault for the Steam slot.
pub(crate) struct DevVaultSteamTokenSource {
    vault: Arc<DevVaultSecretSource>,
}

#[cfg(all(dev, debug_assertions))]
impl TokenSource for DevVaultSteamTokenSource {
    fn read(&self, _trigger: String) -> PortFuture<'_, Result<Option<String>, TokenFailure>> {
        let vault = Arc::clone(&self.vault);
        Box::pin(async move {
            offload(move || Ok(vault.read_key(VAULT_KEY)))
                .await
                .unwrap_or(Err(TokenFailure::Unavailable))
        })
    }

    fn write(&self, token: String) -> PortFuture<'_, Result<(), TokenFailure>> {
        let vault = Arc::clone(&self.vault);
        Box::pin(async move {
            offload(move || {
                vault
                    .write_key(VAULT_KEY, &token, false)
                    .map_err(|category| failure_of(&category))
            })
            .await
            .unwrap_or(Err(TokenFailure::Unavailable))
        })
    }

    /// A wipe stores the empty string, as the TS vault does: it reads back as "never stored".
    fn clear(&self) -> PortFuture<'_, Result<(), TokenFailure>> {
        let vault = Arc::clone(&self.vault);
        Box::pin(async move {
            offload(move || {
                vault
                    .write_key(VAULT_KEY, "", true)
                    .map_err(|category| failure_of(&category))
            })
            .await
            .unwrap_or(Err(TokenFailure::Unavailable))
        })
    }
}

/// The source for these inputs: the vault when `GAMELIB_DEV_SECRET_VAULT` is exactly `1` in a dev build and
/// the file can be made owner-only, the keyring otherwise (T-90-19).
pub(crate) fn choose_steam_token_source(
    env: Option<&str>,
    is_dev: bool,
    temp: &Path,
) -> (Arc<dyn TokenSource>, SourceKind) {
    #[cfg(all(dev, debug_assertions))]
    if let Some(vault) = open_vault(env, is_dev, temp, "steam") {
        let source = DevVaultSteamTokenSource {
            vault: Arc::new(vault),
        };
        return (Arc::new(source), SourceKind::DevVault);
    }
    #[cfg(not(all(dev, debug_assertions)))]
    let _ = (env, is_dev, temp);
    (Arc::new(KeyringSteamTokenSource), SourceKind::Keyring)
}

/// The source the Steam services are given. Reads the variable once, here.
pub(crate) fn steam_token_source() -> Arc<dyn TokenSource> {
    #[cfg(all(dev, debug_assertions))]
    let env = std::env::var(DEV_SECRET_VAULT_ENV).ok();
    #[cfg(not(all(dev, debug_assertions)))]
    let env: Option<String> = None;
    let (source, kind) =
        choose_steam_token_source(env.as_deref(), tauri::is_dev(), &std::env::temp_dir());
    shell_log(&format!("steam token source: {}", kind.word()));
    source
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::keyring_dispatch::{keyring_outcome_message, KeyringOutcome};

    // Nothing here builds a keyring entry: the Keychain is the operator's real one. The impls above and the
    // shared core in `info_secrets.rs` are the only places that open one.

    #[test]
    fn the_token_account_is_the_allowlisted_steam_constant() {
        assert_eq!(token_account(), keyring_account("steam-refresh-token"));
        // Pinned as a literal too: a rename is a silent sign-out plus a fresh Keychain prompt.
        assert_eq!(token_account(), Ok("steam-refresh-token"));
        assert_eq!(token_account(), Ok(KEYRING_ACCOUNT));
    }

    #[test]
    fn any_other_slot_name_is_refused_and_no_other_slot_shares_the_account() {
        for other in [
            "",
            "steam",
            "refresh-token",
            "STEAM-REFRESH-TOKEN",
            "steam-refresh-token ",
            "../steam-refresh-token",
            "steam-refresh-token/../x",
        ] {
            assert_eq!(
                keyring_account(other),
                Err("keyring:unknown-slot".to_string()),
                "{other:?}"
            );
        }
        let steam = token_account().unwrap();
        for other in [
            "humble-session",
            "humble-csrf",
            "itad-api-key",
            "steamgrid-api-key",
        ] {
            assert_ne!(steam, keyring_account(other).unwrap());
        }
    }

    #[test]
    fn a_failure_category_maps_to_the_two_fixed_failures() {
        assert_eq!(failure_of("timeout"), TokenFailure::Timeout);
        assert_eq!(failure_of("unavailable"), TokenFailure::Unavailable);
        // Anything else (an OS message, the allowlist refusal) is unavailable, never a timeout.
        assert_eq!(
            failure_of("keyring:unknown-slot"),
            TokenFailure::Unavailable
        );
        assert_eq!(failure_of("keyring:timeout"), TokenFailure::Unavailable);
    }

    #[test]
    fn each_outcome_renders_channel_account_and_outcome_and_never_a_value() {
        let account = token_account().unwrap();
        let sentinel = "fake-refresh-token-0001";
        for (channel, outcome, word) in [
            (CHANNEL_READ, KeyringOutcome::Found, "found"),
            (CHANNEL_READ, KeyringOutcome::Absent, "absent"),
            (CHANNEL_WRITE, KeyringOutcome::Stored, "stored"),
            (CHANNEL_CLEAR, KeyringOutcome::Deleted, "deleted"),
        ] {
            let line = keyring_outcome_message(channel, account, outcome);
            assert_eq!(
                line,
                format!("keyring {channel} account=steam-refresh-token outcome={word}")
            );
            assert!(!line.contains(sentinel));
        }
    }

    #[test]
    fn the_issuing_line_names_a_trigger_word_and_never_free_text() {
        assert_eq!(
            issuing_message("steam-refresh-token", "boot-probe"),
            "keyring steam_token_get account=steam-refresh-token issuing (may prompt) trigger=boot-probe"
        );
        for word in ["startup", "user-refresh", "login", "user-play"] {
            assert!(issuing_message("steam-refresh-token", word).ends_with(word));
        }
        let leaked = issuing_message("steam-refresh-token", "fake-refresh-token-0001");
        assert!(leaked.ends_with("trigger=unspecified"), "{leaked}");
        assert!(!leaked.contains("fake-refresh"));
    }

    #[cfg(all(dev, debug_assertions))]
    #[test]
    fn the_vault_is_chosen_only_for_one_in_a_dev_build() {
        let home = gamelib_testutil::FakeHome::new("steam-vault-");
        let file = home.root().join("gamelib-dev-secret-vault.json");
        for (env, is_dev) in [
            (Some("1"), false),
            (Some("true"), true),
            (Some("0"), true),
            (Some("yes"), true),
            (None, true),
            (None, false),
        ] {
            let (_, kind) = choose_steam_token_source(env, is_dev, home.root());
            assert_eq!(kind, SourceKind::Keyring, "{env:?} dev={is_dev}");
            assert!(!file.exists(), "a refused vault leaves no file");
        }
        let (_, kind) = choose_steam_token_source(Some("1"), true, home.root());
        assert_eq!(kind, SourceKind::DevVault);
        let (_, kind) = choose_steam_token_source(Some("1"), true, &home.root().join("missing"));
        assert_eq!(
            kind,
            SourceKind::Keyring,
            "a vault that cannot be made falls back"
        );
    }

    #[cfg(all(dev, debug_assertions))]
    #[test]
    fn the_vault_round_trips_the_token_keeps_other_slots_and_a_wipe_reads_as_empty() {
        let home = gamelib_testutil::FakeHome::new("steam-vault-");
        let path = home.root().join("gamelib-dev-secret-vault.json");
        std::fs::write(
            &path,
            r#"{"sessionCookie":"humble-1","itadApiKey":"itad-1"}"#,
        )
        .unwrap();
        let (source, kind) = choose_steam_token_source(Some("1"), true, home.root());
        assert_eq!(kind, SourceKind::DevVault);
        macro_rules! run {
            ($future:expr) => {
                tauri::async_runtime::block_on($future)
            };
        }

        assert_eq!(run!(source.read("test".into())), Ok(None));
        assert_eq!(run!(source.write("fake-refresh-token-0001".into())), Ok(()));
        assert_eq!(
            run!(source.read("test".into())),
            Ok(Some("fake-refresh-token-0001".to_string()))
        );
        let file: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(file["steam-refresh-token"], "fake-refresh-token-0001");
        assert_eq!(
            file["sessionCookie"], "humble-1",
            "the other slots are kept"
        );
        assert_eq!(file["itadApiKey"], "itad-1");

        assert_eq!(run!(source.clear()), Ok(()));
        assert_eq!(run!(source.read("test".into())), Ok(None));
        let file: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            file["steam-refresh-token"], "",
            "the wipe left the empty string, as TS does"
        );
        assert_eq!(file["sessionCookie"], "humble-1");
    }

    #[cfg(all(dev, debug_assertions))]
    /// A vault that does not parse reads as empty, but a write refuses instead of rebuilding the file from
    /// one slot, which would erase the other slots the vault holds.
    #[test]
    fn a_corrupt_vault_reads_as_empty_and_a_write_refuses() {
        let home = gamelib_testutil::FakeHome::new("steam-vault-");
        let path = home.root().join("gamelib-dev-secret-vault.json");
        std::fs::write(&path, "not json {").unwrap();
        let (source, _) = choose_steam_token_source(Some("1"), true, home.root());
        macro_rules! run {
            ($future:expr) => {
                tauri::async_runtime::block_on($future)
            };
        }
        assert_eq!(run!(source.read("test".into())), Ok(None));
        assert_eq!(
            run!(source.write("fake-refresh-token-0001".into())),
            Err(TokenFailure::Unavailable)
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json {");
    }
}
