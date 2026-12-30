//! The in-process sink: the library owner as the polls see it (89-11, D-10, SC3).
//!
//! `impl StateSink for Owner` applies each [`StateEvent`] the sidecar's `steamPollStateEvent` handler
//! applied, through the field-group ops, and answers with the [`ApplyOutcome`] the poll reads instead of
//! the sidecar's ack. The work is done when `apply` is called, not when its future is polled, so an event
//! applied and then dropped is still applied, and the entry is pushed before the future resolves (the
//! D-05 order: the poll's own status and notification follow the push).
//!
//! The owner has no `seq`: the polls call it in process, so there is no replay to guard against, and the
//! TS handler's last-applied-seq map is not carried.

use serde_json::{json, Value};

use gamelib_steampoll::events::StateEvent;
use gamelib_steampoll::host::{ApplyOutcome, BoxFuture, PollRun, PollRunKind, StateSink};
use gamelib_store::json::Json;

use crate::groups::{AcfSource, InstallFields, ResumeOp};
use crate::mac_arch::MacArch;
use crate::owner::Owner;
use crate::persist::PersistClass;
use crate::runs::{RunKind, RunToken};

/// The one-way frame that carries an adoption reading to the owner host: `[{appId, adopted, signedIn}]`. The shell's
/// host hands it in process to the steamlaunch slice (`adoption::on_adoption_state`, 90.2-25), not to the sidecar.
pub const ADOPTION_STATE_FRAME: &str = "steamAdoptionState";

fn run_kind(kind: PollRunKind) -> RunKind {
    match kind {
        PollRunKind::Install => RunKind::Install,
        PollRunKind::Update => RunKind::Update,
        PollRunKind::Uninstall => RunKind::Uninstall,
    }
}

impl Owner {
    /// The entry's current title; empty when there is no entry or it holds no string title (the TS
    /// `library.get(appId)?.title ?? ''`).
    fn title_of(&self, app_id: &str) -> String {
        self.get(app_id)
            .as_ref()
            .and_then(|e| e.get("title"))
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string()
    }

    /// Applies one event, synchronously. One arm per kind, and no catch-all: a ninth kind must be decided here.
    ///
    /// The reply is the entry's title after the apply, and for `installed` whether the Mach-O check is
    /// worth running (the host platform is the owner host's, so a test can say it is a Mac or not).
    ///
    /// The Mach-O check is asked for only when the install op found an entry. An install event for an app
    /// the library does not hold changes nothing, and its probe's verdict would write `steam_metadata`, send
    /// the known-fix report and send the i386 frame for an app the library does not hold (quick 261204-5kw,
    /// the golden/poll_events reply delta).
    fn apply_event(&self, ev: StateEvent) -> ApplyOutcome {
        let class = PersistClass::Coalesced;
        let app_id = ev.app_id().to_string();
        let mut mac_arch_check = false;
        match ev {
            StateEvent::Installed {
                source,
                install_path,
                size_on_disk,
                buildid,
                ..
            } => {
                let source = AcfSource::parse(&source);
                let fields = InstallFields {
                    install_path,
                    size_on_disk,
                    buildid,
                    source,
                };
                let reply = self.install_set(&app_id, &fields, class);
                mac_arch_check = reply.entry.is_some()
                    && self.mac_arch_check_needed(&app_id, source, self.host_platform());
            }
            StateEvent::InstallIncomplete { .. } => {
                self.resume(&app_id, ResumeOp::MarkIncomplete);
            }
            StateEvent::UpdateDone { completed, .. } => {
                self.update_invalidate(&app_id);
                // A completed update re-pushes the entry as held; nothing about it changed.
                if completed {
                    if let Some(entry) = self.get(&app_id) {
                        self.emit("pushGameToLibrary", vec![entry.to_value()]);
                    }
                }
            }
            StateEvent::Uninstalled { survivor, .. } => match survivor {
                Some(survivor) => {
                    let fields = InstallFields {
                        install_path: survivor.install_path,
                        size_on_disk: survivor.size_on_disk,
                        buildid: survivor.buildid,
                        source: AcfSource::parse(&survivor.source),
                    };
                    self.install_survivor(&app_id, &fields, class);
                }
                None => {
                    self.install_clear(&app_id, class);
                }
            },
            StateEvent::BridgeUninstalled { .. } => {
                self.bridge_uninstalled(&app_id, class);
            }
            StateEvent::ForcedWindowsViaBottleCleared { .. } => {
                // The flag is not in the entry, so the entry is pushed as held; a deferring tick sends this event
                // with no `uninstalled` one to push after it (quick 261204-nnf).
                if self.clear_forced_windows(&app_id) {
                    self.push_held(&app_id);
                }
            }
            StateEvent::MacArchVerdict { verdict, .. } => match MacArch::parse(&verdict) {
                Some(verdict) => {
                    self.apply_mac_arch_verdict(&app_id, verdict);
                }
                None => self.inner.host.log(&format!(
                    "app {app_id}: a Mac arch verdict that is not 32 or 64 was ignored"
                )),
            },
            // D-27: the adoption record and the page status are the steamlaunch slice's (90.2-13), so the owner
            // forwards the reading and that is all: one frame to its host, no ack, no retry, no outbox. The
            // shell's host handles it in process (90.2-25); it no longer reaches the sidecar.
            StateEvent::AdoptionState {
                adopted,
                signed_in,
                steam_running,
                ..
            } => {
                self.send_frame(
                    ADOPTION_STATE_FRAME,
                    vec![json!({
                        "appId": app_id,
                        "adopted": adopted,
                        "signedIn": signed_in,
                        "steamRunning": steam_running,
                    })],
                );
            }
        }
        ApplyOutcome {
            title: self.title_of(&app_id),
            mac_arch_check,
        }
    }
}

impl StateSink for Owner {
    fn apply(&self, ev: StateEvent) -> BoxFuture<ApplyOutcome> {
        let outcome = self.apply_event(ev);
        Box::pin(async move { outcome })
    }

    fn emit_status(&self, run: PollRun, args: Vec<Value>) {
        let status = args.first().and_then(|a| {
            Some((
                a.get("appName")?.as_str()?.to_string(),
                a.get("status")?.as_str()?.to_string(),
            ))
        });
        let token = RunToken {
            kind: run_kind(run.kind),
            gen: run.gen,
        };
        {
            let mut st = self.inner.lock();
            if let Some((app_id, status)) = &status {
                // Generations come from one counter, so a newer one is a newer run. An older one must
                // not replace the run that superseded it: its statuses are the late ones to drop.
                let adopt = st.runs.current(app_id).map_or(true, |c| run.gen > c.gen);
                if adopt {
                    st.runs.begin_run_with(app_id, token);
                }
                if !st.runs.status(app_id, token, status) {
                    return;
                }
            }
            st.effects.push_back(crate::owner::Effect::Emit {
                channel: "gameStatusUpdate",
                args,
            });
        }
        self.kick();
    }

    fn native_in_flight(&self, app_id: &str) -> bool {
        Owner::native_in_flight(self, app_id)
    }

    /// The entry's install is in Steam's own library: a bottle or bridge install on a Mac carries the
    /// Windows label (`install_platform_for_source`).
    fn is_native_installed(&self, app_id: &str) -> bool {
        let Some(entry) = self.get(app_id) else {
            return false;
        };
        entry.get("is_installed") == Some(&Json::Bool(true))
            && entry
                .get("install")
                .and_then(|install| install.get("platform"))
                .and_then(Json::as_str)
                == Some(self.host_platform().install_label())
    }
}
