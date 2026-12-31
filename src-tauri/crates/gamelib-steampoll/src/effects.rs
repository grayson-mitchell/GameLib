//! Effect model. Pure machines are `fn step(state: &mut S, obs: Observation) -> Vec<Effect>`;
//! async tasks gather observations and apply the effects ([`apply_effects`], below).
//!
//! D-05: on a transition the state event is applied first, through the in-process
//! [`StateSink`], and the entry pushed; the poll's own `gameStatusUpdate` and notification follow
//! it. Nothing is queued, retried or acked: `apply` does its work when it is called.
//!
//! Logging rule: appId and kind only.

use crate::events::StateEvent;
use crate::host::{ApplyOutcome, Notification, NotifyText, PollHost, PollRun, StateSink};
use serde_json::{json, Map, Value};
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Frontend {
        channel: String,
        args: Vec<Value>,
    },
    Notify(Notification),
    /// Apply a state event through the sink, then run `then.resolve(&outcome)`.
    Transition {
        event: StateEvent,
        then: Continuation,
    },
    Log {
        level: LogLevel,
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
}

/// One variant per post-apply branch. `resolve` reads the [`ApplyOutcome`] (title, macArchCheck)
/// so the effect list after the apply can depend on library state.
#[derive(Debug, Clone, PartialEq)]
pub enum Continuation {
    /// Nothing follows the apply.
    None,
    /// Bottle install marked incomplete: `gameStatusUpdate` done.
    InstallIncomplete { app_id: String },
    /// `installed` applied: badge done (or bridge finishing) then the notifications.
    Installed {
        app_id: String,
        installer_owns_completion: bool,
        bridge_install_finalized: bool,
        skipped_depots: Vec<String>,
        notify_restart_steam: bool,
    },
    /// `updateDone` applied: updating, then done (74 UAT 12).
    UpdateDone { app_id: String, completed: bool },
    /// `uninstalled` applied. `survivor_source` is set when a copy survives.
    Uninstalled {
        app_id: String,
        removed_source: String,
        survivor_source: Option<String>,
    },
}

pub fn status_update(app_id: &str, status: &str, extra: Option<(&str, Value)>) -> Effect {
    let mut m = Map::new();
    m.insert("appName".into(), json!(app_id));
    m.insert("runner".into(), json!("steam"));
    m.insert("status".into(), json!(status));
    if let Some((k, v)) = extra {
        m.insert(k.into(), v);
    }
    Effect::Frontend {
        channel: "gameStatusUpdate".into(),
        args: vec![Value::Object(m)],
    }
}

fn key_text(key: &str, default: &str, params: Map<String, Value>) -> NotifyText {
    NotifyText::Key {
        key: key.into(),
        default: default.into(),
        params,
    }
}

/// `copySourceLabel` (installRoot.ts) fallback strings; an unknown source passes through.
pub fn copy_source_label(source: &str) -> String {
    match source {
        "native" => "Mac Steam",
        "bottle" => "Windows Steam (CrossOver)",
        "bridge" => "Steam bridge",
        other => other,
    }
    .to_string()
}

pub fn restart_steam_notice(title: &str) -> Effect {
    let mut params = Map::new();
    params.insert("game".into(), json!(title));
    Effect::Notify(Notification {
        title: NotifyText::Literal(title.into()),
        body: key_text(
            "steam.waitingForSteam.notify",
            "Restart Steam to finish installing {{game}}",
            params,
        ),
    })
}

impl Continuation {
    /// Re-reads the bridge-finalized marker for an installer-owned `Installed` continuation
    /// (80-REVIEW C-WR-05). The step snapshots the marker at the start of the tick, then the apply
    /// is awaited; the installer may finalize and send `done` meanwhile. The
    /// applier calls this after the apply, right before the post-apply effects are emitted, so a
    /// late finalization is not followed by a stale "finishing" status. Other continuations, and
    /// an `Installed` the installer does not own, are returned unchanged.
    pub fn refresh_bridge_finalized(self, is_finalized: &dyn Fn(&str) -> bool) -> Self {
        match self {
            Continuation::Installed {
                app_id,
                installer_owns_completion: true,
                bridge_install_finalized: _,
                skipped_depots,
                notify_restart_steam,
            } => {
                // The live value wins, as the TS read at the send site did.
                let now = is_finalized(&app_id);
                Continuation::Installed {
                    app_id,
                    installer_owns_completion: true,
                    bridge_install_finalized: now,
                    skipped_depots,
                    notify_restart_steam,
                }
            }
            other => other,
        }
    }

    pub fn resolve(self, outcome: &ApplyOutcome) -> Vec<Effect> {
        let title = outcome.title.clone();
        match self {
            Continuation::None => vec![],
            Continuation::InstallIncomplete { app_id } => {
                vec![status_update(&app_id, "done", None)]
            }
            Continuation::Installed {
                app_id,
                installer_owns_completion,
                bridge_install_finalized,
                skipped_depots,
                notify_restart_steam,
            } => {
                let mut out = vec![];
                if !(installer_owns_completion && bridge_install_finalized) {
                    out.push(if installer_owns_completion {
                        status_update(
                            &app_id,
                            "installing",
                            Some((
                                "context",
                                json!(crate::constants::STEAM_BRIDGE_FINISHING_CONTEXT),
                            )),
                        )
                    } else {
                        status_update(&app_id, "done", None)
                    });
                }
                if !installer_owns_completion {
                    out.push(Effect::Notify(Notification {
                        title: NotifyText::Literal(title.clone()),
                        body: key_text(
                            "notify.install.finished",
                            "Installation Finished",
                            Map::new(),
                        ),
                    }));
                }
                if !skipped_depots.is_empty() {
                    let mut params = Map::new();
                    params.insert("depots".into(), json!(skipped_depots.join(", ")));
                    out.push(Effect::Notify(Notification {
                        title: NotifyText::Literal(title.clone()),
                        body: key_text(
                            "steam.download.notify.depotSkipped",
                            "Installed without depot {{depots}}. Steam wouldn't release its key for this account, so that content was skipped — the game should still run.",
                            params,
                        ),
                    }));
                }
                if notify_restart_steam {
                    out.push(restart_steam_notice(&title));
                }
                out
            }
            Continuation::UpdateDone { app_id, .. } => vec![
                status_update(&app_id, "updating", Some(("managedBySteam", json!(true)))),
                status_update(&app_id, "done", None),
            ],
            Continuation::Uninstalled {
                app_id,
                removed_source,
                survivor_source,
            } => {
                let mut out = vec![status_update(&app_id, "done", None)];
                out.push(Effect::Notify(match survivor_source {
                    Some(survivor) => {
                        let mut params = Map::new();
                        params.insert("removed".into(), json!(copy_source_label(&removed_source)));
                        params.insert("survivor".into(), json!(copy_source_label(&survivor)));
                        Notification {
                            title: NotifyText::Literal(title),
                            body: key_text(
                                "gamelib:steam.uninstall.copySurvives",
                                "Removed the {{removed}} copy. A {{survivor}} copy is still installed. To remove it too, uninstall the game again.",
                                params,
                            ),
                        }
                    }
                    None => Notification {
                        title: NotifyText::Literal(title),
                        body: key_text("notify.uninstalled", "Game Uninstalled", Map::new()),
                    },
                }));
                out
            }
        }
    }
}

/// Apply `effects` in list order. Post-apply effects of a `Transition` run in place, before the
/// next effect of the outer list. `title_cache` is the poll's last known title (R2).
/// Returns the outcome of every `Transition`, in order (the install loop reads `mac_arch_check`
/// from the `installed` one).
///
/// `run` is the poll's own run identity: when set, its `gameStatusUpdate` goes through
/// [`StateSink::emit_status`] and the run ledger (D-29); everything else goes to the host. The
/// running poll holds no run token (RESEARCH D-09) and passes `None`.
pub async fn apply_effects(
    host: &dyn PollHost,
    sink: &dyn StateSink,
    run: Option<PollRun>,
    effects: Vec<Effect>,
    title_cache: &mut String,
) -> Vec<ApplyOutcome> {
    apply_effects_with(host, sink, run, effects, title_cache, None).await
}

/// [`apply_effects`] with a live read of the bridge-finalized marker. When `bridge_finalized` is
/// set, an installer-owned `Installed` continuation re-reads it after the apply, right before its
/// effects run, instead of trusting the tick's snapshot (80-REVIEW C-WR-05). There is no await
/// between that read and the status emit.
pub async fn apply_effects_with(
    host: &dyn PollHost,
    sink: &dyn StateSink,
    run: Option<PollRun>,
    effects: Vec<Effect>,
    title_cache: &mut String,
    bridge_finalized: Option<&(dyn Fn(&str) -> bool + Sync)>,
) -> Vec<ApplyOutcome> {
    let mut outcomes: Vec<ApplyOutcome> = vec![];
    let mut work: VecDeque<Effect> = effects.into();
    while let Some(effect) = work.pop_front() {
        match effect {
            Effect::Frontend { channel, args } => emit_frontend(host, sink, run, &channel, args),
            Effect::Notify(n) => host.notify(n),
            Effect::Transition { event, then } => {
                let mut outcome = sink.apply(event).await;
                if !outcome.title.is_empty() {
                    *title_cache = outcome.title.clone();
                } else if !title_cache.is_empty() {
                    outcome.title = title_cache.clone();
                }
                let then = match bridge_finalized {
                    Some(read) => then.refresh_bridge_finalized(read),
                    None => then,
                };
                let resolved = then.resolve(&outcome);
                outcomes.push(outcome);
                for e in resolved.into_iter().rev() {
                    work.push_front(e);
                }
            }
            Effect::Log { level, message } => {
                let tag = match level {
                    LogLevel::Info => "info",
                    LogLevel::Warn => "warn",
                };
                log(format!("[{tag}] {message}"));
            }
        }
    }
    outcomes
}

/// One webview message of a poll: a `gameStatusUpdate` of a poll that holds a run goes through the
/// sink's run ledger, anything else straight to the host.
pub fn emit_frontend(
    host: &dyn PollHost,
    sink: &dyn StateSink,
    run: Option<PollRun>,
    channel: &str,
    args: Vec<Value>,
) {
    match run {
        Some(run) if channel == "gameStatusUpdate" => sink.emit_status(run, args),
        _ => host.emit_frontend(channel, args),
    }
}

fn log(message: String) {
    eprintln!("gamelib-steampoll: {message}");
}
