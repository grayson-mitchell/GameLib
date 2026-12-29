//! The field groups of an entry (D-10) and the ops that write them.
//!
//! The install group is `is_installed` and `install` (`install_path`, `install_size`, `platform`,
//! `version`; `install_size` only for a readable SizeOnDisk, quick 261204-qz4). It is written only by [`Owner::install_set`] and [`Owner::install_clear`] here (and the
//! survivor and bridge ops built on them), and an op touches no key outside it. Each op replaces the
//! whole `install` object, as the TS `{...existing, is_installed, install: {...}}` does, so the resume
//! keys inside `install` go with it.
//!
//! The resume group is the four `install.steamResume*` keys. It is written by [`Owner::resume`]
//! (`ResumeOp`); `steamResumePending` has four TS writers (the ACF startup scan, `markSteamInstallIncomplete`,
//! the breadcrumb start and `resumeInterruptedSteamInstall`), and all four are an op here, so the disk
//! group can only ask to surface an incomplete install, never write the key itself. The one install-group
//! write that also sets a resume key is [`write_cleared_resumable`], the install-state diff's clear of an
//! entry whose native manifest is there but not fully installed: it writes `steamResumePending` alone
//! (quick 261204-wqi).

use gamelib_steampoll::update::format_file_size;
use gamelib_store::json::{Json, Num, Obj};

use crate::owner::{Effect, HostPlatform, OpReply, Owner};
use crate::persist::PersistClass;

/// Where an ACF came from (`AcfSource` in the TS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcfSource {
    Native,
    Bottle,
    Bridge,
}

impl AcfSource {
    /// The event's `source` text. Anything that is not a bottle or a bridge is native, as the TS
    /// `installPlatformForSource` treats it.
    pub fn parse(text: &str) -> AcfSource {
        match text {
            "bottle" => AcfSource::Bottle,
            "bridge" => AcfSource::Bridge,
            _ => AcfSource::Native,
        }
    }
}

/// The install facts an ACF gives, as the poll sends them: strings, unvalidated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallFields {
    pub install_path: String,
    /// The raw ACF `SizeOnDisk`: it may be empty or not a number. Only a readable one becomes an
    /// `install_size`; an unreadable one leaves the key out (quick 261204-qz4).
    pub size_on_disk: String,
    pub buildid: Option<String>,
    pub source: AcfSource,
}

/// `installPlatformForSource`: a bottle or bridge install is a Windows depot whatever the host is.
pub fn install_platform_for_source(source: AcfSource, host: HostPlatform) -> &'static str {
    match source {
        AcfSource::Bottle | AcfSource::Bridge => HostPlatform::Windows.install_label(),
        AcfSource::Native => host.install_label(),
    }
}

/// `installVersionField`: a missing, empty or `0` buildid yields no `version` key at all.
pub fn install_version_field(buildid: Option<&str>) -> Option<String> {
    let trimmed = buildid?.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if trimmed.is_empty() || trimmed == "0" {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// JS `Number(raw)`, `None` for NaN. Rust's float parser accepts `inf` and `nan` spellings JS reads as
/// NaN; both end as "not finite" in the caller, so the difference cannot show.
pub(crate) fn js_number(raw: &str) -> Option<f64> {
    let t = raw.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if t.is_empty() {
        return Some(0.0);
    }
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0b", 2),
        ("0B", 2),
        ("0o", 8),
        ("0O", 8),
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            return u128::from_str_radix(rest, radix).ok().map(|v| v as f64);
        }
    }
    t.parse::<f64>().ok()
}

/// The bytes a `SizeOnDisk` reads as. An unreadable size (after trimming whitespace and U+FEFF: empty,
/// not a number, not finite, or negative) is `None`, and is withheld, never recorded as `0 B` (quick
/// 261204-qz4). A real `0` is `Some(0.0)`.
pub fn size_on_disk_bytes(raw: &str) -> Option<f64> {
    let t = raw.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if t.is_empty() {
        return None;
    }
    match js_number(t) {
        Some(n) if n.is_finite() && n >= 0.0 => Some(n),
        _ => None,
    }
}

/// The `install` object an ACF's facts make, keys in the order the TS spread writes them. `install_size`
/// is written only for a readable size (quick 261204-qz4).
pub(crate) fn install_object(fields: &InstallFields, host: HostPlatform) -> Json {
    let mut install = Obj::new();
    install.insert_js("install_path", Json::Str(fields.install_path.clone()));
    if let Some(bytes) = size_on_disk_bytes(&fields.size_on_disk) {
        install.insert_js("install_size", Json::Str(format_file_size(bytes)));
    }
    install.insert_js(
        "platform",
        Json::Str(install_platform_for_source(fields.source, host).to_string()),
    );
    if let Some(version) = install_version_field(fields.buildid.as_deref()) {
        install.insert_js("version", Json::Str(version));
    }
    Json::Obj(install)
}

/// The keys of the install group. An op writes these and no other top-level key of the entry.
pub const INSTALL_GROUP_KEYS: [&str; 2] = ["is_installed", "install"];

/// The key of the mac_arch group: the Mach-O verdict (`'32' | '64' | 'unknown'`). Written only by the
/// mac_arch ops (`mac_arch.rs`); a Refresh or an enrichment never writes it onto an existing entry.
pub const MAC_ARCH_KEY: &str = "mac_arch";

/// The top-level keys of the owner_meta group (D-10): what a Refresh or an enrichment may write onto an
/// existing entry. Re-derived from `gamelib-steamcm/src/refresh/assemble.rs` (`assemble_library`) and the
/// `GameInfoCore` / `SteamGameInfo` types: every key the assembler writes is here except the three it
/// shares with another group (`is_installed` and `install` are the install and resume groups', `mac_arch`
/// the mac_arch group's). `extra` is owned whole: the assembler rebuilds it (`reqs`, the cached keys,
/// then the playtime pair), so a Refresh replaces it as one value, not key by key. `version` here is the
/// top-level store release version; `install.version` is the install group's and a different key.
///
/// The RESEARCH table lists the same keys. The one difference is spelling: the table writes
/// `extra.*` and `is_*_native` where this list holds `extra` and the three `is_*_native` keys.
///
/// The list holds the two [`IDENTITY_KEYS`] because a Refresh writes them: it takes each result's map key
/// from the same `app_name`, so they cannot disagree. An enrichment is told its target separately and
/// skips them.
pub const OWNER_META_KEYS: &[&str] = &[
    "app_name",
    "runner",
    "title",
    "store_url",
    "art_cover",
    "art_logo",
    "art_background",
    "art_icon",
    "art_square",
    "cloud_save_enabled",
    "developer",
    "extra",
    "folder_name",
    "save_folder",
    "canRunOffline",
    "installable",
    "thirdPartyManagedApp",
    "is_mac_native",
    "is_linux_native",
    "is_windows_native",
    "metacritic_score",
    "description",
    "version",
    "overrides",
    "is_delisted",
    "steamPlatformsCaptured",
];

/// The keys that say which app an entry is. The owner keys its map by the app id, so an enrichment never
/// writes them onto an entry the owner holds (89 WR-07).
pub const IDENTITY_KEYS: [&str; 2] = ["app_name", "runner"];

/// Whether `key` belongs to the owner_meta group.
pub fn is_owner_meta_key(key: &str) -> bool {
    OWNER_META_KEYS.contains(&key)
}

/// `{...existing, is_installed: true, install: {...}}`: an existing key keeps its place, a new one goes
/// last.
pub(crate) fn write_installed(entry: &mut Obj, install: Json) {
    entry.insert_js("is_installed", Json::Bool(true));
    entry.insert_js("install", install);
}

/// `{...existing, is_installed: false, install: {}}`: the whole `install` object goes, resume keys too.
pub(crate) fn write_cleared(entry: &mut Obj) {
    entry.insert_js("is_installed", Json::Bool(false));
    entry.insert_js("install", Json::Obj(Obj::new()));
}

/// `{...existing, is_installed: false, install: {steamResumePending: true}}`: the install-state diff's clear
/// of an entry whose native manifest exists but is not fully installed (an update killed mid-download).
/// It keeps the marker the boot surface sets from that same manifest, so the resume offer survives the
/// diff (quick 261204-wqi). The ACF facts and the other three resume keys go, as with [`write_cleared`].
pub(crate) fn write_cleared_resumable(entry: &mut Obj) {
    let mut install = Obj::new();
    install.insert_js("steamResumePending", Json::Bool(true));
    entry.insert_js("is_installed", Json::Bool(false));
    entry.insert_js("install", Json::Obj(install));
}

/// Raises `extra`'s number `key` to `value`; `false` when it is not larger than what is there.
fn raise_number(extra: &mut Obj, key: &str, value: Option<i64>) -> bool {
    let Some(value) = value.and_then(|value| u64::try_from(value).ok()) else {
        return false;
    };
    let now = extra.get(key).and_then(Json::as_f64).unwrap_or(0.0);
    if value as f64 <= now {
        return false;
    }
    extra.insert_js(key, Json::Num(Num::U(value)));
    true
}

impl Owner {
    /// The play time the Steam client noted for an entry (minutes, and unix seconds of the last run), read after a game ended
    /// (quick 261230-tdo). Each only ever grows, so the larger one wins, as in a Refresh over Mac Steam. An entry it does not
    /// change is not pushed.
    pub fn play_time_set(
        &self,
        app_id: &str,
        minutes: Option<i64>,
        last_played: Option<i64>,
    ) -> OpReply {
        self.edit_existing_when(app_id, PersistClass::Coalesced, Vec::new(), |entry| {
            let Some(Json::Obj(extra)) = entry.get_mut("extra") else {
                return false;
            };
            let grew = raise_number(extra, "steamPlaytimeMinutes", minutes);
            raise_number(extra, "steamLastPlayed", last_played) || grew
        })
    }

    /// An install poll saw the app fully installed. Existing entries only: the owner never fabricates
    /// one. The reply carries the entry the renderer is pushed.
    pub fn install_set(
        &self,
        app_id: &str,
        fields: &InstallFields,
        class: PersistClass,
    ) -> OpReply {
        let install = install_object(fields, self.host_platform());
        self.edit_existing(app_id, class, Vec::new(), |entry| {
            write_installed(entry, install)
        })
    }

    /// The app is gone from this source but another install survives (an uninstall poll with a
    /// survivor): the entry stays installed, and its install facts are the survivor's.
    pub fn install_survivor(
        &self,
        app_id: &str,
        survivor: &InstallFields,
        class: PersistClass,
    ) -> OpReply {
        self.install_set(app_id, survivor, class)
    }

    /// The app is not installed anywhere: `is_installed: false` and `install: {}`, which drops the
    /// resume keys inside `install` too, as the TS does.
    pub fn install_clear(&self, app_id: &str, class: PersistClass) -> OpReply {
        self.edit_existing(app_id, class, Vec::new(), write_cleared)
    }

    /// `markBridgeGameUninstalled`: [`Owner::install_clear`], then a `gameStatusUpdate` `done` after
    /// the push. The status goes out when the entry is absent too, so the renderer's pill clears
    /// whether or not the library holds the app.
    pub fn bridge_uninstalled(&self, app_id: &str, class: PersistClass) -> OpReply {
        let status = Effect::Emit {
            channel: "gameStatusUpdate",
            args: vec![serde_json::json!({
                "appName": app_id,
                "runner": "steam",
                "status": "done",
            })],
        };
        self.edit_existing(app_id, class, vec![status], write_cleared)
    }
}

/// The keys of the resume group, all inside `install`, in the order the breadcrumb start writes them.
pub const RESUME_GROUP_KEYS: [&str; 4] = [
    "steamResumePending",
    "steamResumeTargetSteamappsDir",
    "steamResumeInstalldir",
    "steamResumeInstalledAtStart",
];

/// One write of the resume group (D-10). Each is the TS function of the same name, key order included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeOp {
    /// `markSteamNativeInstallStarted` (260821-rb5): the crash-surviving breadcrumb, written the moment a
    /// native depot download starts. All four keys, in order; `is_installed` is not touched (an update of
    /// an installed game is still launchable). [`PersistClass::Immediate`]: a `kill -9` a microsecond
    /// later leaves no ACF, so the file is the only record.
    MarkStarted {
        target_steamapps_dir: String,
        installdir: String,
        /// The manifest had StateFlags & 4 when the job began (`installedAtStart === true`).
        installed_at_start: bool,
    },
    /// `clearSteamResumeBreadcrumb`: drops the three breadcrumb keys and sets `steamResumePending: false`.
    /// A no-op (no push, no write) when the entry carries none of the four. [`PersistClass::Immediate`]: a
    /// restart in the middle of a cancel must not read a stale breadcrumb (89 WR-05).
    Clear,
    /// `markSteamInstallIncomplete`: `is_installed: false` and `steamResumePending: true`.
    /// [`PersistClass::Immediate`]: a restart in the middle of a cancel must not read a stale installed
    /// flag (89 WR-05).
    MarkIncomplete,
    /// The up-front clear of `resumeInterruptedSteamInstall`: `steamResumePending: false`, pushed and
    /// written to the library on the coalescing schedule, so a window reload or a restart reads what the
    /// click left (the TS pushed it and never wrote it: the delta of `golden/resume`, quick 261203-chy). A
    /// no-op when the entry is not pending. The marker's end is this, [`ResumeOp::ClearUnbacked`], an install
    /// op or [`ResumeOp::Clear`]; a restart surfaces a really interrupted install again, because the manifest
    /// or the breadcrumb is evidence.
    ClearPending,
    /// The boot surface of `init()`: `install.steamResumePending: true` on an entry whose install was
    /// interrupted (a breadcrumb, or a manifest that is not fully installed). The entry is pushed every
    /// time, even when it already says so, and the marker is on disk after the coalescing window (the TS
    /// never wrote it). `is_installed` is left alone, so an interrupted update stays installed. A marker
    /// nothing backs any more is ended by [`ResumeOp::ClearUnbacked`] at the next boot.
    Surface,
    /// The boot pass's end of a marker: `steamResumePending: false` on an entry whose marker nothing
    /// backs ([`marker_is_unbacked`]), and a no-op on any other, which is checked inside the edit under
    /// the owner's lock (an install started right after the pass selected the entry has written its
    /// breadcrumb by then). Only [`Owner::reconcile_with`]'s boot pass runs it; it has no wire form.
    ClearUnbacked,
}

impl ResumeOp {
    /// How the op reaches the disk.
    fn persist_class(&self) -> PersistClass {
        match self {
            ResumeOp::MarkStarted { .. } | ResumeOp::Clear | ResumeOp::MarkIncomplete => {
                PersistClass::Immediate
            }
            ResumeOp::ClearUnbacked | ResumeOp::ClearPending | ResumeOp::Surface => {
                PersistClass::Coalesced
            }
        }
    }
}

/// JS truthiness of a breadcrumb key: `true`, or a non-empty string.
fn truthy(value: Option<&Json>) -> bool {
    match value {
        Some(Json::Bool(b)) => *b,
        Some(Json::Str(s)) => !s.is_empty(),
        _ => false,
    }
}

/// A resume marker nothing on this entry backs: `steamResumePending` is set and neither directory key of
/// the install-start breadcrumb is. A manifest that is not fully installed, or a live install, backs a
/// marker too, but those are not on the entry: the boot pass checks the scan and the live installs, and
/// this is the half that is. One predicate, so the boot pass's selection and the edit cannot disagree.
pub(crate) fn marker_is_unbacked(entry: &Obj) -> bool {
    match entry.get("install") {
        Some(Json::Obj(install)) => {
            truthy(install.get("steamResumePending"))
                && !truthy(install.get("steamResumeTargetSteamappsDir"))
                && !truthy(install.get("steamResumeInstalldir"))
        }
        _ => false,
    }
}

/// The entry's `install` object, made an object if it is missing or not one (`{...undefined}` is `{}`).
fn install_obj_mut(entry: &mut Obj) -> &mut Obj {
    if !matches!(entry.get("install"), Some(Json::Obj(_))) {
        entry.insert_js("install", Json::Obj(Obj::new()));
    }
    match entry.get_mut("install") {
        Some(Json::Obj(install)) => install,
        _ => unreachable!("install was just made an object"),
    }
}

impl Owner {
    /// Writes the resume group of an existing entry; an absent entry is left absent. The reply carries
    /// the entry the renderer is pushed (or, for a no-op, the entry as it is).
    pub fn resume(&self, app_id: &str, op: ResumeOp) -> OpReply {
        let class = op.persist_class();
        self.edit_existing_when(app_id, class, Vec::new(), |entry| match op {
            ResumeOp::MarkStarted {
                target_steamapps_dir,
                installdir,
                installed_at_start,
            } => {
                let install = install_obj_mut(entry);
                install.insert_js("steamResumePending", Json::Bool(true));
                install.insert_js(
                    "steamResumeTargetSteamappsDir",
                    Json::Str(target_steamapps_dir),
                );
                install.insert_js("steamResumeInstalldir", Json::Str(installdir));
                install.insert_js(
                    "steamResumeInstalledAtStart",
                    Json::Bool(installed_at_start),
                );
                true
            }
            ResumeOp::Clear => {
                let carries_any = match entry.get("install") {
                    Some(Json::Obj(install)) => {
                        RESUME_GROUP_KEYS.iter().any(|key| truthy(install.get(key)))
                    }
                    _ => false,
                };
                if !carries_any {
                    return false;
                }
                let install = install_obj_mut(entry);
                install.remove("steamResumeTargetSteamappsDir");
                install.remove("steamResumeInstalldir");
                install.remove("steamResumeInstalledAtStart");
                install.insert_js("steamResumePending", Json::Bool(false));
                true
            }
            ResumeOp::MarkIncomplete => {
                entry.insert_js("is_installed", Json::Bool(false));
                install_obj_mut(entry).insert_js("steamResumePending", Json::Bool(true));
                true
            }
            ResumeOp::ClearPending => {
                let pending = match entry.get("install") {
                    Some(Json::Obj(install)) => truthy(install.get("steamResumePending")),
                    _ => false,
                };
                if !pending {
                    return false;
                }
                install_obj_mut(entry).insert_js("steamResumePending", Json::Bool(false));
                true
            }
            ResumeOp::Surface => {
                install_obj_mut(entry).insert_js("steamResumePending", Json::Bool(true));
                true
            }
            ResumeOp::ClearUnbacked => {
                if !marker_is_unbacked(entry) {
                    return false;
                }
                install_obj_mut(entry).insert_js("steamResumePending", Json::Bool(false));
                true
            }
        })
    }

    /// The appIds whose resume marker nothing on the entry backs ([`marker_is_unbacked`]), in library
    /// order. The boot pass narrows it by the scan and the live installs, which are not on the entry.
    pub(crate) fn unbacked_marker_app_ids(&self) -> Vec<String> {
        let st = self.inner.lock();
        st.entries
            .iter()
            .filter(|(_, slot)| slot.entry.as_object().is_some_and(marker_is_unbacked))
            .map(|(app_id, _)| app_id.clone())
            .collect()
    }

    /// The appIds whose install-start breadcrumb is present (both `steamResumeInstalldir` and
    /// `steamResumeTargetSteamappsDir` set), in library order: `getSteamResumeBreadcrumbAppIds`.
    pub fn breadcrumb_app_ids(&self) -> Vec<String> {
        let st = self.inner.lock();
        st.entries
            .iter()
            .filter(|(_, slot)| match slot.entry.get("install") {
                Some(Json::Obj(install)) => {
                    truthy(install.get("steamResumeInstalldir"))
                        && truthy(install.get("steamResumeTargetSteamappsDir"))
                }
                _ => false,
            })
            .map(|(app_id, _)| app_id.clone())
            .collect()
    }

    /// `markBridgeGameInstalled` (site 5): a bridge install has no ACF poll to observe completion, so the
    /// install group is written directly: `install_path`, `install_size: ''` and platform `Windows`, no
    /// `version`, and no status (the install is still running; quick 261029-mbi). An absent entry stays
    /// absent.
    pub fn bridge_installed(
        &self,
        app_id: &str,
        install_path: &str,
        class: PersistClass,
    ) -> OpReply {
        let mut install = Obj::new();
        install.insert_js("install_path", Json::Str(install_path.to_string()));
        install.insert_js("install_size", Json::Str(String::new()));
        install.insert_js(
            "platform",
            Json::Str(HostPlatform::Windows.install_label().to_string()),
        );
        self.edit_existing(app_id, class, Vec::new(), |entry| {
            write_installed(entry, Json::Obj(install))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// xorshift64*: deterministic, no dependency.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
        fn coin(&mut self) -> bool {
            self.below(2) == 0
        }
    }

    const OWNER_META: [&str; 8] = [
        "runner",
        "title",
        "art_cover",
        "art_square",
        "canRunOffline",
        "store_url",
        "developer",
        "is_delisted",
    ];
    const INSTALL_KEYS: [&str; 4] = ["install_path", "install_size", "platform", "version"];
    const RESUME_KEYS: [&str; 4] = [
        "steamResumePending",
        "steamResumeTargetSteamappsDir",
        "steamResumeInstalldir",
        "steamResumeInstalledAtStart",
    ];

    fn value_for(rng: &mut Rng, key: &str) -> Json {
        match key {
            "steamResumePending" | "steamResumeInstalledAtStart" | "canRunOffline" => {
                Json::Bool(rng.coin())
            }
            _ => Json::Str(format!("{key}-{}", rng.below(1000))),
        }
    }

    /// A random entry with keys from all four groups, in a random order.
    fn random_entry(rng: &mut Rng) -> Obj {
        let mut keys: Vec<&str> = vec!["app_name"];
        for k in OWNER_META {
            if rng.coin() {
                keys.push(k);
            }
        }
        if rng.coin() {
            keys.push("is_installed");
        }
        if rng.coin() {
            keys.push("install");
        }
        if rng.coin() {
            keys.push("mac_arch");
        }
        // Fisher-Yates.
        for i in (1..keys.len()).rev() {
            let j = rng.below(i as u64 + 1) as usize;
            keys.swap(i, j);
        }
        let mut entry = Obj::new();
        for key in keys {
            let value = match key {
                "is_installed" => Json::Bool(rng.coin()),
                "install" => {
                    let mut install = Obj::new();
                    let mut names: Vec<&str> = Vec::new();
                    for k in INSTALL_KEYS.iter().chain(RESUME_KEYS.iter()) {
                        if rng.coin() {
                            names.push(k);
                        }
                    }
                    for k in names {
                        install.insert_js(k, value_for(rng, k));
                    }
                    Json::Obj(install)
                }
                "mac_arch" => Json::Str(if rng.coin() { "64" } else { "32" }.to_string()),
                "app_name" => Json::Str("1000".to_string()),
                other => value_for(rng, other),
            };
            entry.insert_js(key, value);
        }
        entry
    }

    fn fields_for(rng: &mut Rng) -> InstallFields {
        InstallFields {
            install_path: format!("/fake/steamapps/common/G{}", rng.below(100)),
            size_on_disk: rng.below(1 << 40).to_string(),
            buildid: if rng.coin() {
                Some(rng.below(100).to_string())
            } else {
                None
            },
            source: match rng.below(3) {
                0 => AcfSource::Native,
                1 => AcfSource::Bottle,
                _ => AcfSource::Bridge,
            },
        }
    }

    /// Every key outside the install group is still there, with the same value, in the same order.
    fn assert_outside_group_untouched(before: &Obj, after: &Obj, op: &str) {
        let outside = |o: &Obj| -> Vec<(String, Json)> {
            o.iter()
                .filter(|(k, _)| !INSTALL_GROUP_KEYS.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        };
        assert_eq!(
            outside(before),
            outside(after),
            "{op} touched a key outside the install group"
        );
    }

    /// Where an install-group key sits among all keys: an existing key keeps its place.
    fn position(o: &Obj, key: &str) -> Option<usize> {
        o.iter().position(|(k, _)| k == key)
    }

    #[test]
    fn install_set_survivor_and_clear_touch_nothing_outside_the_install_group() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for round in 0..2_000 {
            let before = random_entry(&mut rng);
            let fields = fields_for(&mut rng);
            let platform = [
                HostPlatform::Mac,
                HostPlatform::Linux,
                HostPlatform::Windows,
            ][rng.below(3) as usize];

            // install_set and install_survivor are the same write.
            let mut set = before.clone();
            write_installed(&mut set, install_object(&fields, platform));
            assert_outside_group_untouched(&before, &set, "install_set");
            assert_eq!(
                set.get("is_installed"),
                Some(&Json::Bool(true)),
                "round {round}"
            );
            let Some(Json::Obj(install)) = set.get("install") else {
                panic!("round {round}: install is not an object");
            };
            // The install object is the ACF's facts and nothing else: the resume keys inside the old
            // `install` object go with it (the TS builds a fresh object).
            for key in RESUME_KEYS {
                assert!(
                    install.get(key).is_none(),
                    "install_set kept resume key {key}"
                );
            }
            for key in ["install_path", "install_size", "platform"] {
                assert!(install.get(key).is_some(), "install_set wrote no {key}");
            }
            // An existing key keeps its place; a new one goes last.
            for key in INSTALL_GROUP_KEYS {
                match position(&before, key) {
                    Some(at) => assert_eq!(position(&set, key), Some(at), "{key} moved"),
                    None => assert!(position(&set, key).is_some_and(|p| p >= before.len())),
                }
            }

            let mut cleared = before.clone();
            write_cleared(&mut cleared);
            assert_outside_group_untouched(&before, &cleared, "install_clear");
            assert_eq!(cleared.get("is_installed"), Some(&Json::Bool(false)));
            // The two named exceptions inside `install`: `install: {}` drops the resume keys, and the
            // resumable clear below keeps exactly `steamResumePending: true`.
            assert_eq!(cleared.get("install"), Some(&Json::Obj(Obj::new())));
            for key in INSTALL_GROUP_KEYS {
                if let Some(at) = position(&before, key) {
                    assert_eq!(position(&cleared, key), Some(at), "{key} moved");
                }
            }

            let mut resumable = before.clone();
            write_cleared_resumable(&mut resumable);
            assert_outside_group_untouched(&before, &resumable, "install_clear_resumable");
            assert_eq!(
                resumable.get("is_installed"),
                Some(&Json::Bool(false)),
                "round {round}"
            );
            // The ACF facts and the other three resume keys go; the marker stays, alone.
            let mut marker = Obj::new();
            marker.insert_js("steamResumePending", Json::Bool(true));
            assert_eq!(
                resumable.get("install"),
                Some(&Json::Obj(marker)),
                "round {round}"
            );
            for key in INSTALL_GROUP_KEYS {
                match position(&before, key) {
                    Some(at) => assert_eq!(position(&resumable, key), Some(at), "{key} moved"),
                    None => assert!(position(&resumable, key).is_some_and(|p| p >= before.len())),
                }
            }
        }
    }

    #[test]
    fn the_install_object_follows_the_ts_spread() {
        let host = HostPlatform::Mac;
        let native = InstallFields {
            install_path: "/p".to_string(),
            size_on_disk: "1048576".to_string(),
            buildid: Some(" 77 ".to_string()),
            source: AcfSource::Native,
        };
        let Json::Obj(o) = install_object(&native, host) else {
            panic!("not an object")
        };
        let keys: Vec<&str> = o.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            ["install_path", "install_size", "platform", "version"]
        );
        assert_eq!(o.get("install_size"), Some(&Json::Str("1 MiB".to_string())));
        assert_eq!(o.get("platform"), Some(&Json::Str("Mac".to_string())));
        assert_eq!(o.get("version"), Some(&Json::Str("77".to_string())));
        // A bottle or bridge install is a Windows depot whatever the host is; no buildid, no version.
        for source in [AcfSource::Bottle, AcfSource::Bridge] {
            let f = InstallFields {
                source,
                buildid: Some("0".to_string()),
                ..native.clone()
            };
            let Json::Obj(o) = install_object(&f, HostPlatform::Linux) else {
                panic!("not an object")
            };
            assert_eq!(o.get("platform"), Some(&Json::Str("Windows".to_string())));
            assert!(o.get("version").is_none());
        }
    }

    #[test]
    fn an_unreadable_size_is_no_size() {
        for raw in [
            "",
            "  ",
            "\u{feff}",
            "abc",
            "-5",
            "NaN",
            "Infinity",
            "-Infinity",
            "1e999",
            "0x",
        ] {
            assert_eq!(size_on_disk_bytes(raw), None, "{raw:?}");
        }
        assert_eq!(size_on_disk_bytes("1048576"), Some(1_048_576.0));
        assert_eq!(size_on_disk_bytes(" 12 "), Some(12.0));
        assert_eq!(size_on_disk_bytes("1e3"), Some(1000.0));
        assert_eq!(size_on_disk_bytes("0x10"), Some(16.0));
        assert_eq!(size_on_disk_bytes("0"), Some(0.0));
        assert_eq!(size_on_disk_bytes(" 0 "), Some(0.0));
    }

    #[test]
    fn the_install_object_withholds_an_unreadable_size() {
        let with_size = |raw: &str| InstallFields {
            install_path: "/p".to_string(),
            size_on_disk: raw.to_string(),
            buildid: Some("77".to_string()),
            source: AcfSource::Native,
        };
        for raw in ["", "not-a-number", "-5", "\u{feff}"] {
            let Json::Obj(o) = install_object(&with_size(raw), HostPlatform::Mac) else {
                panic!("not an object")
            };
            let keys: Vec<&str> = o.iter().map(|(k, _)| k.as_str()).collect();
            assert_eq!(keys, ["install_path", "platform", "version"], "{raw:?}");
        }
        // A real 0 is still 0 B.
        let Json::Obj(o) = install_object(&with_size("0"), HostPlatform::Mac) else {
            panic!("not an object")
        };
        assert_eq!(o.get("install_size"), Some(&Json::Str("0 B".to_string())));
    }

    #[test]
    fn the_version_field_drops_empty_and_zero_buildids() {
        assert_eq!(install_version_field(None), None);
        assert_eq!(install_version_field(Some("")), None);
        assert_eq!(install_version_field(Some("  ")), None);
        assert_eq!(install_version_field(Some("0")), None);
        assert_eq!(install_version_field(Some(" 0 ")), None);
        assert_eq!(install_version_field(Some("12")), Some("12".to_string()));
        assert_eq!(install_version_field(Some("00")), Some("00".to_string()));
    }
}
