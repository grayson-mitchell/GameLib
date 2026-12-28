//! The Mac arch group (D-04, D-28): the Mach-O verdict on a library entry and the `steam_metadata` keys
//! that carry it.
//!
//! The entry's `mac_arch` (`'32' | '64' | 'unknown'`) is written only here: by [`Owner::apply_mac_arch_verdict`]
//! and by [`Owner::seed_known_fix`] (which also writes `unknown` when it retracts a seed). A Refresh or an
//! enrichment never writes it onto an existing entry (`groups::MAC_ARCH_KEY`).
//!
//! The same verdict also goes to `steam_metadata` (`mac_arch`, `mac_arch_source`, `mac_arch_verified`),
//! as dot-path sub-key writes in that order, never as a whole entry: the TS writes the whole entry in its
//! own read-modify-writes, and a whole-entry write from here would lose whatever the TS wrote between the
//! read and the write (T-89-18). When the app has no metadata entry the TS's fabricated base goes in first.
//!
//! The i386 recovery prompt and its reinstall (D-04) are the shell's: it takes the `steamMacArchVerdict` frame
//! in process (98.3-11). A `32` frame and its known-fix report go out only for a game the library holds as
//! installed. What stays TS: the separate Mac arch store the prompt's guard reads (D-28): nothing here writes it.

use gamelib_store::json::{Json, Obj};
use serde_json::json;

use crate::groups::{AcfSource, MAC_ARCH_KEY};
use crate::owner::{Effect, HostPlatform, KnownFixOp, KnownFixReport, OpReply, Owner};
use crate::persist::PersistClass;

/// The one-way frame that tells the shell a verdict landed: `[{appId, verdict}]`.
pub const MAC_ARCH_VERDICT_FRAME: &str = "steamMacArchVerdict";

/// The Mach-O verdict the probe reaches, on the wire as `"32"` or `"64"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacArch {
    Bit32,
    Bit64,
}

impl MacArch {
    pub fn as_str(self) -> &'static str {
        match self {
            MacArch::Bit32 => "32",
            MacArch::Bit64 => "64",
        }
    }

    /// `"32"` or `"64"`; anything else is not a verdict.
    pub fn parse(text: &str) -> Option<MacArch> {
        match text {
            "32" => Some(MacArch::Bit32),
            "64" => Some(MacArch::Bit64),
            _ => None,
        }
    }
}

/// `{ art_cover: '', art_square: '', extra: { reqs: [] } }`: the entry the TS fabricates when it writes a
/// verdict or a seed for an app that has no metadata yet.
fn fabricated_base() -> Json {
    let mut extra = Obj::new();
    extra.insert_js("reqs", Json::Arr(Vec::new()));
    let mut base = Obj::new();
    base.insert_js("art_cover", Json::Str(String::new()));
    base.insert_js("art_square", Json::Str(String::new()));
    base.insert_js("extra", Json::Obj(extra));
    Json::Obj(base)
}

fn str_key<'a>(entry: &'a Option<Json>, key: &str) -> Option<&'a str> {
    entry.as_ref()?.get(key)?.as_str()
}

fn is_true(entry: &Option<Json>, key: &str) -> bool {
    entry.as_ref().and_then(|e| e.get(key)) == Some(&Json::Bool(true))
}

/// The check gate's metadata half: the arch is settled when it is verified, or is a Mach-O `'32'` (a
/// curated known-fix `'32'` does not settle it: the Mach-O check keeps the last word). Shared by the gate
/// and the verdict op, so the two cannot disagree.
fn arch_settled(meta: &Option<Json>) -> bool {
    let macho_32 = str_key(meta, "mac_arch") == Some("32")
        && str_key(meta, "mac_arch_source") != Some("known-fix");
    is_true(meta, "mac_arch_verified") || macho_32
}

impl Owner {
    /// `macArchCheckNeeded`: whether a Mach-O check is worth running for `app_id`. Only a native install on a
    /// Mac whose arch is not already verified, and is not already a Mach-O `'32'` (a curated known-fix `'32'`
    /// does not skip: the Mach-O check keeps the last word).
    pub fn mac_arch_check_needed(
        &self,
        app_id: &str,
        source: AcfSource,
        platform: HostPlatform,
    ) -> bool {
        if source != AcfSource::Native || platform != HostPlatform::Mac {
            return false;
        }
        !arch_settled(&self.metadata_entry(app_id))
    }

    /// `applyMacArchVerdict`: the metadata write, then the entry write and its push, then the known-fix
    /// report (remove on a contradicted curated `'32'`, add on `'32'`), then the one-way frame the i386
    /// prompt starts from. An entry the library does not hold is not fabricated: the push is skipped and
    /// logged once per app.
    ///
    /// The `'32'` report and the `'32'` frame need a game that is there: they go out only when the entry
    /// `edit_existing` answers, taken under the owner's lock, holds `is_installed` exactly true. With no
    /// entry, or one that is not installed, the verdict is stored and nothing offers to reinstall the game
    /// (quick 261229-c3h). The `remove` report and the `'64'` frame do not wait for that.
    ///
    /// A verdict for an arch already settled (verified, or a Mach-O `'32'`) is refused: nothing is written,
    /// pushed, reported or framed, one line is logged, and the reply is the entry as held. The check gate
    /// runs before the probe, so two probes for one app can race; the gate's metadata half is re-read here
    /// under `mac_arch_op`, held from that read to the return (quick 261204-9na, the golden/poll_events
    /// refusal delta). Its source/platform half is not re-read: a verdict carries no source, and the host
    /// cannot change. The lock is still held while `edit_existing` delivers the effects, which is safe
    /// because no host callback calls a Mac arch op.
    pub fn apply_mac_arch_verdict(&self, app_id: &str, verdict: MacArch) -> OpReply {
        let _verdict_lock = self
            .inner
            .mac_arch_op
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let existing = self.metadata_entry(app_id);
        if arch_settled(&existing) {
            self.inner.host.log(&format!(
                "app {app_id}: the Mach-O verdict '{}' was refused; steam_metadata already holds a settled mac_arch '{}'",
                verdict.as_str(),
                str_key(&existing, "mac_arch").unwrap_or("unknown")
            ));
            return self.current_reply(app_id);
        }
        let was_known_fix_32 = str_key(&existing, "mac_arch_source") == Some("known-fix")
            && str_key(&existing, "mac_arch") == Some("32");

        let write = self.write_metadata_entry_or_subkeys(
            app_id,
            fabricated_base(),
            vec![
                ("mac_arch", Json::Str(verdict.as_str().to_string())),
                ("mac_arch_source", Json::Str("macho".to_string())),
                ("mac_arch_verified", Json::Bool(true)),
            ],
        );
        match write {
            Ok(true) => self.inner.host.log(&format!(
                "app {app_id}: Mach-O ground truth resolved mac_arch to '{}'",
                verdict.as_str()
            )),
            Ok(false) => self.inner.host.log(&format!(
                "app {app_id}: steam_metadata is unavailable; the Mach-O verdict was not stored there"
            )),
            Err(e) => self.inner.host.log(&format!(
                "app {app_id}: the Mach-O verdict could not be written to steam_metadata ({:?})",
                e.kind()
            )),
        }

        let mut after_push = Vec::new();
        if was_known_fix_32 && verdict == MacArch::Bit64 {
            self.inner.host.log(&format!(
                "app {app_id}: the curated known-fix macArch '32' is contradicted by the Mach-O ground truth ('64') and should be removed"
            ));
            after_push.push(Effect::KnownFix(KnownFixReport {
                app_id: app_id.to_string(),
                key: "macArch",
                op: KnownFixOp::Remove,
                detector: "macho",
            }));
        }
        let frame_args = || vec![json!({"appId": app_id, "verdict": verdict.as_str()})];
        // The '64' frame goes with the push; the '32' one waits for the entry, below.
        match verdict {
            MacArch::Bit32 => self.inner.host.log(&format!(
                "app {app_id}: Mach-O ground truth says the Mac build is 32-bit"
            )),
            MacArch::Bit64 => after_push.push(Effect::Frame {
                channel: MAC_ARCH_VERDICT_FRAME,
                args: frame_args(),
            }),
        }

        let reply = self.edit_existing(app_id, PersistClass::Coalesced, after_push, |entry| {
            entry.insert_js(MAC_ARCH_KEY, Json::Str(verdict.as_str().to_string()));
        });
        if reply.entry.is_none() {
            self.log_once(
                app_id,
                "mac_arch verdict, no library entry",
                &format!(
                    "app {app_id}: the Mach-O verdict has no library entry to update; the push was skipped"
                ),
            );
        }
        if let (MacArch::Bit32, Some(entry)) = (verdict, &reply.entry) {
            if entry.get("is_installed") == Some(&Json::Bool(true)) {
                // The one effect queue is in order, so these follow the push above.
                self.report_known_fix(KnownFixReport {
                    app_id: app_id.to_string(),
                    key: "macArch",
                    op: KnownFixOp::Add,
                    detector: "macho",
                });
                self.send_frame(MAC_ARCH_VERDICT_FRAME, frame_args());
            } else {
                self.inner.host.log(&format!(
                    "app {app_id}: the game is not installed, so its 32-bit build is neither offered nor reported"
                ));
            }
        }
        reply
    }

    /// `seedMacArchFromKnownFix`'s write and propagate. `says_mac32` is the TS's `knownFixSaysMac32` answer
    /// (Apple silicon, not already verified, the curated fix says `'32'`): the known-fix catalogue is TS
    /// until Phase 90, so the caller reads it.
    ///
    /// A hint seeds `mac_arch: '32'` / `mac_arch_source: 'known-fix'` and never `mac_arch_verified`; an
    /// already-seeded app is left alone. No hint retracts a seed that is not verified: the source key goes and
    /// `mac_arch` becomes `'unknown'`. Both propagate to the library entry.
    ///
    /// A hint for an arch already verified is refused: nothing is written or pushed, one line is logged, and
    /// the reply is the entry as held. `says_mac32` comes from the TS's own metadata read, so a verdict that
    /// lands between that read and this op would otherwise be overwritten; the verified term is re-read here
    /// under `mac_arch_op`, held from before the read to the return on both branches (quick 261204-bjv, the
    /// golden/mac_arch stale-read replay). Only the verified term is re-read, because it is the one metadata
    /// term of the TS's answer. The lock also closes the retraction's own read-to-write window. It is still
    /// held while `edit_existing` delivers the effects, which is safe, as for the verdict, because no host
    /// callback calls a Mac arch op.
    pub fn seed_known_fix(&self, app_id: &str, says_mac32: bool) -> OpReply {
        let _seed_lock = self
            .inner
            .mac_arch_op
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let existing = self.metadata_entry(app_id);
        let seeded = str_key(&existing, "mac_arch") == Some("32")
            && str_key(&existing, "mac_arch_source") == Some("known-fix");

        if says_mac32 {
            if is_true(&existing, "mac_arch_verified") {
                self.inner.host.log(&format!(
                    "app {app_id}: the known-fix seed was refused; steam_metadata already holds a verified mac_arch '{}'",
                    str_key(&existing, "mac_arch").unwrap_or("unknown")
                ));
                return self.current_reply(app_id);
            }
            if seeded {
                return self.current_reply(app_id);
            }
            let write = self.write_metadata_entry_or_subkeys(
                app_id,
                fabricated_base(),
                vec![
                    ("mac_arch", Json::Str("32".to_string())),
                    ("mac_arch_source", Json::Str("known-fix".to_string())),
                ],
            );
            self.log_seed_write(
                app_id,
                write,
                "seeded mac_arch '32' from a curated known fix",
            );
            return self.propagate_mac_arch(app_id, "32");
        }

        let retract = str_key(&existing, "mac_arch_source") == Some("known-fix")
            && !is_true(&existing, "mac_arch_verified");
        if !retract {
            return self.current_reply(app_id);
        }
        let removed = self.remove_metadata_subkey(app_id, "mac_arch_source");
        let written = removed.and_then(|_| {
            self.write_metadata_entry_or_subkeys(
                app_id,
                fabricated_base(),
                vec![("mac_arch", Json::Str("unknown".to_string()))],
            )
        });
        self.log_seed_write(
            app_id,
            written,
            "retracted the known-fix mac_arch seed (the hint is gone)",
        );
        self.propagate_mac_arch(app_id, "unknown")
    }

    fn log_seed_write(&self, app_id: &str, write: std::io::Result<bool>, what: &str) {
        match write {
            Ok(true) => self.inner.host.log(&format!("app {app_id}: {what}")),
            Ok(false) => self.inner.host.log(&format!(
                "app {app_id}: steam_metadata is unavailable; the known-fix mac_arch was not stored there"
            )),
            Err(e) => self.inner.host.log(&format!(
                "app {app_id}: the known-fix mac_arch could not be written to steam_metadata ({:?})",
                e.kind()
            )),
        }
    }

    /// `propagateToLibrary`: the entry's `mac_arch`, pushed. An app the library does not hold is left alone.
    fn propagate_mac_arch(&self, app_id: &str, value: &str) -> OpReply {
        self.edit_existing(app_id, PersistClass::Coalesced, Vec::new(), |entry| {
            entry.insert_js(MAC_ARCH_KEY, Json::Str(value.to_string()));
        })
    }

    /// What an op that changed nothing reports: the current `rev` and the entry as held.
    fn current_reply(&self, app_id: &str) -> OpReply {
        OpReply {
            rev: self.rev(),
            entry: self.get(app_id),
        }
    }

    /// One log line per (appId, topic) until the bounded set of remembered pairs turns over.
    fn log_once(&self, app_id: &str, topic: &str, line: &str) {
        let first = {
            let mut st = self.inner.lock();
            if st.clamp_logged.len() >= 4_096 {
                st.clamp_logged.clear();
            }
            st.clamp_logged
                .insert((app_id.to_string(), topic.to_string()))
        };
        if first {
            self.inner.host.log(line);
        }
    }
}
