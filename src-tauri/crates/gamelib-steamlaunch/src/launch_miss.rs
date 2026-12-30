//! Why a watched Steam launch ended with no game, and the notice that says so (quick 261227-hqg).
//!
//! The watch calls [`LaunchMisses::missed`] only when its start window ended the search: there GameLib
//! showed Launching, saw no process under the install folder and, on macOS, found no run of the game open
//! in Steam's log. The notice advises; nothing is launched or changed because of it.
//! The payload is the appId, the library title, a closed kind and the shared notice seq, and the log
//! line is the appId and the kind: the two SteamID64s compared here go into neither, and no account name
//! is read at all.

use std::path::Path;
use std::sync::Arc;

use gamelib_steamfiles::readers::read_loginusers_current_id64;
use gamelib_steampoll::acf_state::{
    is_acf_update_pending, AcfSource, AcfUpdateFields, STATE_FLAG_UPDATE_REQUIRED,
};
use gamelib_steampoll::update::is_update_running;
use serde_json::{json, Value};

use crate::direct::{emit_notice, NoticeSeq, ACF_READ_UPDATE};
use crate::ports::LaunchCtx;
use crate::watch::READ_RUNNING_APP_ID;

/// Steam is updating the game, so it did not start yet.
pub const NOTICE_UPDATING: &str = "launch-steam-updating";
/// The Steam client is signed in to another account than GameLib.
pub const NOTICE_OTHER_ACCOUNT: &str = "launch-steam-other-account";
/// The game did not seem to start, and GameLib cannot say why.
pub const NOTICE_NOT_STARTED: &str = "launch-not-started";

/// The notice kind for what the game's manifest says (`None`: no manifest, or a failed read) and the
/// SteamID64s of GameLib (`own`) and of the Steam client (`client`). In this order:
///
/// 1. Steam is running an update now.
/// 2. Both ids are known and they differ. This is before a pending update, because an account that does
///    not own the game also leaves an update pending for ever.
/// 3. The manifest says an update is required, or one is pending with bytes left. While Steam prepares
///    an update it has the required flag only: no running flag, no target build and no bytes yet. A fully
///    installed manifest keeps the last download's byte counters, so the counters alone say nothing.
/// 4. None of these: the game only did not seem to start.
pub fn notice_kind(
    fields: Option<&AcfUpdateFields>,
    own: Option<u64>,
    client: Option<u64>,
) -> &'static str {
    if fields.is_some_and(is_update_running) {
        NOTICE_UPDATING
    } else if own.zip(client).is_some_and(|(own, client)| own != client) {
        NOTICE_OTHER_ACCOUNT
    } else if fields.is_some_and(|f| {
        f.state_flags & STATE_FLAG_UPDATE_REQUIRED != 0
            || (is_acf_update_pending(f) && f.bytes_to_download > f.bytes_downloaded)
    }) {
        NOTICE_UPDATING
    } else {
        NOTICE_NOT_STARTED
    }
}

/// What a watch tells when its start window ended with no game.
pub trait LaunchMisses: Send + Sync {
    fn missed(&self, ctx: &LaunchCtx, app_id: &str);
}

/// The production [`LaunchMisses`]: names the reason and pushes its notice.
pub struct MissNotice {
    notice_seq: Arc<NoticeSeq>,
    own_id: OwnSteamId,
}

/// Answers GameLib's own SteamID64, `None` when it has none.
pub type OwnSteamId = Arc<dyn Fn() -> Option<u64> + Send + Sync>;

impl MissNotice {
    pub fn new(notice_seq: Arc<NoticeSeq>, own_id: OwnSteamId) -> MissNotice {
        MissNotice { notice_seq, own_id }
    }
}

/// Steam's RunningAppID names this game, read now. A failed read does not name it.
fn steam_reports(ctx: &LaunchCtx, app_id: &str) -> bool {
    let running = ctx
        .poll
        .op(READ_RUNNING_APP_ID, json!({ "strict": false }))
        .ok()
        .and_then(|id| id.as_u64())
        .unwrap_or(0);
    running != 0 && app_id.parse::<u64>().is_ok_and(|wanted| wanted == running)
}

/// The Steam root of the `defaultSteamPath` setting.
pub(crate) fn steam_root(ctx: &LaunchCtx) -> Option<String> {
    ctx.store
        .global_settings()
        .and_then(|s| s.get("defaultSteamPath")?.as_str().map(str::to_string))
        .map(|root| root.replace('\'', ""))
}

/// The update fields of the game's manifest in Steam's own libraries (only a launch through native
/// Steam is watched here).
fn update_fields(ctx: &LaunchCtx, steam_root: &str, app_id: &str) -> Option<AcfUpdateFields> {
    let roots = json!({
        "steamRoot": steam_root,
        "bottleSteamappsRoot": Value::Null,
        "bridgeSteamappsRoot": Value::Null,
    });
    let args = json!({ "roots": roots, "appId": app_id, "source": AcfSource::Native });
    let reply = ctx.poll.op(ACF_READ_UPDATE, args).ok()?;
    serde_json::from_value::<Option<AcfUpdateFields>>(reply).ok()?
}

/// The Steam client's current user under the Steam root.
fn client_steam_id64(steam_root: &str) -> Option<u64> {
    let path = Path::new(steam_root).join("config").join("loginusers.vdf");
    read_loginusers_current_id64(&path)
}

impl LaunchMisses for MissNotice {
    fn missed(&self, ctx: &LaunchCtx, app_id: &str) {
        // A game Steam reports running did start, whatever the watch saw.
        if ctx.shutting_down() || steam_reports(ctx, app_id) {
            return;
        }
        let root = steam_root(ctx);
        let root = root.as_deref();
        let fields = root.and_then(|root| update_fields(ctx, root, app_id));
        // The client's account is read only when there is one of GameLib's to compare it with.
        let own = (self.own_id)();
        let client = own.and(root).and_then(client_steam_id64);
        let kind = notice_kind(fields.as_ref(), own, client);
        emit_notice(ctx, &self.notice_seq, app_id, kind);
        log::info!("SteamGame.watch: appId {app_id}: launch notice {kind} pushed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(state_flags: u32, to_download: u64, downloaded: u64) -> AcfUpdateFields {
        AcfUpdateFields {
            steamapps_dir: "/fake/Steam/steamapps".to_string(),
            buildid: "100".to_string(),
            target_build_id: None,
            state_flags,
            bytes_to_download: to_download,
            bytes_downloaded: downloaded,
            bytes_to_stage: 0,
            scheduled_auto_update: 0,
            beta_key: None,
        }
    }

    #[test]
    fn a_running_update_is_updating_whatever_the_counters_say() {
        for flags in [1026, 1030, 1282] {
            for (to_download, downloaded) in [(0, 0), (500, 100), (500, 500)] {
                assert_eq!(
                    notice_kind(Some(&fields(flags, to_download, downloaded)), None, None),
                    NOTICE_UPDATING,
                    "flags {flags}, {downloaded} of {to_download}"
                );
            }
        }
    }

    #[test]
    fn a_required_update_is_updating_whatever_the_counters_say() {
        for (to_download, downloaded) in [(0, 0), (500, 100), (500, 500)] {
            assert_eq!(
                notice_kind(Some(&fields(6, to_download, downloaded)), None, None),
                NOTICE_UPDATING,
                "{downloaded} of {to_download}"
            );
        }
    }

    /// Project Zomboid (108600) on 2026-12-30, while Steam prepared its update.
    #[test]
    fn an_update_steam_still_prepares_is_updating() {
        let preparing = AcfUpdateFields {
            target_build_id: Some("0".to_string()),
            ..fields(6, 0, 0)
        };
        assert_eq!(notice_kind(Some(&preparing), None, None), NOTICE_UPDATING);
    }

    #[test]
    fn another_target_build_is_updating_only_with_bytes_left() {
        for (downloaded, kind) in [(100, NOTICE_UPDATING), (500, NOTICE_NOT_STARTED)] {
            let retargeted = AcfUpdateFields {
                target_build_id: Some("200".to_string()),
                ..fields(4, 500, downloaded)
            };
            assert_eq!(notice_kind(Some(&retargeted), None, None), kind);
        }
    }

    #[test]
    fn old_download_counters_are_not_an_update() {
        assert_eq!(
            notice_kind(Some(&fields(4, 500, 500)), None, None),
            NOTICE_NOT_STARTED
        );
    }

    #[test]
    fn no_manifest_is_not_started() {
        assert_eq!(notice_kind(None, None, None), NOTICE_NOT_STARTED);
    }

    const OWN: Option<u64> = Some(76_561_197_960_266_839);
    const OTHER: Option<u64> = Some(76_561_197_960_267_950);

    #[test]
    fn a_running_update_is_named_before_a_different_account() {
        assert_eq!(
            notice_kind(Some(&fields(1026, 0, 0)), OWN, OTHER),
            NOTICE_UPDATING
        );
    }

    #[test]
    fn a_different_account_is_named_before_a_pending_update() {
        for fields_read in [
            None,
            Some(fields(4, 500, 500)),
            Some(fields(6, 0, 0)),
            Some(fields(6, 500, 100)),
        ] {
            assert_eq!(
                notice_kind(fields_read.as_ref(), OWN, OTHER),
                NOTICE_OTHER_ACCOUNT,
                "{fields_read:?}"
            );
        }
    }

    #[test]
    fn equal_or_unknown_accounts_never_count_as_another_account() {
        for (own, client) in [(OWN, OWN), (OWN, None), (None, OTHER), (None, None)] {
            assert_eq!(notice_kind(None, own, client), NOTICE_NOT_STARTED);
            assert_eq!(
                notice_kind(Some(&fields(6, 500, 100)), own, client),
                NOTICE_UPDATING
            );
        }
    }
}
