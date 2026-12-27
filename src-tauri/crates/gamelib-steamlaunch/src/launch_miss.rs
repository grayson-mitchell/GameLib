//! Why a watched Steam launch ended with no game, and the notice that says so (quick 261227-hqg).
//!
//! The watch calls [`LaunchMisses::missed`] only when its start window ended the search: there GameLib
//! showed Launching and saw no game. The notice advises; nothing is launched or changed because of it.
//! The payload is the appId, the library title, a closed kind and the shared notice seq, and the log
//! line is the appId and the kind.

use std::sync::Arc;

use gamelib_steampoll::acf_state::{is_acf_update_pending, AcfSource, AcfUpdateFields};
use gamelib_steampoll::update::is_update_running;
use serde_json::{json, Value};

use crate::direct::{emit_notice, NoticeSeq, ACF_READ_UPDATE};
use crate::ports::LaunchCtx;
use crate::watch::READ_RUNNING_APP_ID;

/// Steam is updating the game, so it did not start yet.
pub const NOTICE_UPDATING: &str = "launch-steam-updating";
/// The game did not seem to start, and GameLib cannot say why.
pub const NOTICE_NOT_STARTED: &str = "launch-not-started";

/// The notice kind for what the game's manifest says (`None`: no manifest, or a failed read). An update
/// counts when Steam is running it now, or when one is pending with bytes left: a fully installed
/// manifest keeps the last download's byte counters, so the counters alone say nothing.
pub fn notice_kind(fields: Option<&AcfUpdateFields>) -> &'static str {
    let updating = fields.is_some_and(|f| {
        is_update_running(f)
            || (is_acf_update_pending(f) && f.bytes_to_download > f.bytes_downloaded)
    });
    if updating {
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
}

impl MissNotice {
    pub fn new(notice_seq: Arc<NoticeSeq>) -> MissNotice {
        MissNotice { notice_seq }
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
fn steam_root(ctx: &LaunchCtx) -> Option<String> {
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

impl LaunchMisses for MissNotice {
    fn missed(&self, ctx: &LaunchCtx, app_id: &str) {
        // A game Steam reports running did start, whatever the watch saw.
        if ctx.shutting_down() || steam_reports(ctx, app_id) {
            return;
        }
        let fields = steam_root(ctx).and_then(|root| update_fields(ctx, &root, app_id));
        let kind = notice_kind(fields.as_ref());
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
                    notice_kind(Some(&fields(flags, to_download, downloaded))),
                    NOTICE_UPDATING,
                    "flags {flags}, {downloaded} of {to_download}"
                );
            }
        }
    }

    #[test]
    fn a_pending_update_is_updating_only_with_bytes_left() {
        assert_eq!(notice_kind(Some(&fields(6, 500, 100))), NOTICE_UPDATING);
        assert_eq!(notice_kind(Some(&fields(6, 0, 0))), NOTICE_NOT_STARTED);
    }

    #[test]
    fn old_download_counters_are_not_an_update() {
        assert_eq!(notice_kind(Some(&fields(4, 500, 500))), NOTICE_NOT_STARTED);
    }

    #[test]
    fn no_manifest_is_not_started() {
        assert_eq!(notice_kind(None), NOTICE_NOT_STARTED);
    }
}
