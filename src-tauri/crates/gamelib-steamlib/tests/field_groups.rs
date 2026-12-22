//! D-10, pinned per group: an op of one field group changes no key that belongs to another.
//!
//! An entry's keys belong to four groups: install (`is_installed` and `install`'s install keys), resume
//! (`install`'s `steamResume*` keys), owner_meta (`OWNER_META_KEYS`) and mac_arch (`mac_arch`). `install`
//! is one top-level key shared by the install and resume groups, so a test looks inside it.
//!
//! The generator is deterministic (xorshift, a fixed seed), so a failure names a round that reproduces.
//! Each round builds random entries with keys from all four groups, applies the group's ops and checks,
//! key by key and in order, that nothing outside the group moved. The one named exception is the TS's:
//! `install: {}` on a full uninstall drops the resume keys inside `install` (`{...existing,
//! is_installed: false, install: {}}`).

mod common;

use std::time::Duration;

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_steamlib::groups::{
    is_owner_meta_key, AcfSource, InstallFields, ResumeOp, MAC_ARCH_KEY, OWNER_META_KEYS,
};
use gamelib_steamlib::mac_arch::MacArch;
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::refresh::RefreshInput;
use gamelib_store::json::{Json, Num, Obj};

const RESUME_KEYS: [&str; 4] = [
    "steamResumePending",
    "steamResumeTargetSteamappsDir",
    "steamResumeInstalldir",
    "steamResumeInstalledAtStart",
];
const INSTALL_KEYS: [&str; 4] = ["install_path", "install_size", "platform", "version"];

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
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i as u64 + 1) as usize;
            items.swap(i, j);
        }
    }
}

fn text(rng: &mut Rng, key: &str) -> Json {
    Json::Str(format!("{key}-{}", rng.below(1000)))
}

/// A value that is valid for `key` under the entry schema, so the Refresh's strip keeps it.
fn meta_value(rng: &mut Rng, key: &str) -> Json {
    match key {
        "canRunOffline"
        | "installable"
        | "is_mac_native"
        | "is_linux_native"
        | "is_windows_native"
        | "is_delisted"
        | "steamPlatformsCaptured" => Json::Bool(rng.coin()),
        "extra" => {
            let mut extra = Obj::new();
            extra.insert_js("reqs", Json::Arr(Vec::new()));
            extra.insert_js("steamPlaytimeMinutes", Json::Num(Num::U(rng.below(10_000))));
            Json::Obj(extra)
        }
        _ => text(rng, key),
    }
}

/// The owner_meta keys a generated entry may hold (all strings, booleans or `extra`).
const META_POOL: [&str; 11] = [
    "title",
    "art_cover",
    "art_square",
    "store_url",
    "developer",
    "canRunOffline",
    "installable",
    "is_delisted",
    "is_mac_native",
    "steamPlatformsCaptured",
    "extra",
];

fn install_object(rng: &mut Rng) -> Json {
    let mut keys: Vec<&str> = Vec::new();
    for k in INSTALL_KEYS.iter().chain(RESUME_KEYS.iter()) {
        if rng.coin() {
            keys.push(k);
        }
    }
    rng.shuffle(&mut keys);
    let mut install = Obj::new();
    for k in keys {
        let value = match k {
            "steamResumePending" | "steamResumeInstalledAtStart" => Json::Bool(rng.coin()),
            "platform" => Json::Str(["Mac", "Windows", "linux"][rng.below(3) as usize].to_string()),
            other => text(rng, other),
        };
        install.insert_js(k, value);
    }
    Json::Obj(install)
}

/// A random entry for `app_id` with keys from all four groups, in a random order.
fn random_entry(rng: &mut Rng, app_id: &str) -> Json {
    let mut keys: Vec<&str> = vec!["app_name", "runner", "is_installed", "install"];
    for k in META_POOL {
        if rng.coin() {
            keys.push(k);
        }
    }
    if rng.coin() {
        keys.push(MAC_ARCH_KEY);
    }
    rng.shuffle(&mut keys);
    let mut entry = Obj::new();
    for key in keys {
        let value = match key {
            "app_name" => Json::Str(app_id.to_string()),
            "runner" => Json::Str("steam".to_string()),
            "is_installed" => Json::Bool(rng.coin()),
            "install" => install_object(rng),
            MAC_ARCH_KEY => Json::Str(["32", "64", "unknown"][rng.below(3) as usize].to_string()),
            other => meta_value(rng, other),
        };
        entry.insert_js(key, value);
    }
    // The entry schema requires these four; a Refresh result always carries them.
    for (key, value) in [
        ("title", Json::Str(format!("Game {app_id}"))),
        ("art_cover", Json::Str(String::new())),
        ("art_square", Json::Str(String::new())),
        ("canRunOffline", Json::Bool(false)),
    ] {
        if entry.get(key).is_none() {
            entry.insert_js(key, value);
        }
    }
    Json::Obj(entry)
}

fn obj(entry: &Json) -> &Obj {
    match entry {
        Json::Obj(o) => o,
        other => panic!("not an object: {other:?}"),
    }
}

/// The keys of `entry` that satisfy `keep`, with their values, sorted by key: where each key sits among
/// the others is not part of what a group owns (the Refresh follows the result's order).
fn keys_by_name(entry: &Json, keep: impl Fn(&str) -> bool) -> Vec<(String, Json)> {
    let mut keys = keys_where(entry, keep);
    keys.sort_by(|a, b| a.0.cmp(&b.0));
    keys
}

/// The keys of `entry` that satisfy `keep`, with their values, in order.
fn keys_where(entry: &Json, keep: impl Fn(&str) -> bool) -> Vec<(String, Json)> {
    obj(entry)
        .iter()
        .filter(|(k, _)| keep(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// The resume keys inside `install`, with their values, in order.
fn resume_keys_of(entry: &Json) -> Vec<(String, Json)> {
    match obj(entry).get("install") {
        Some(Json::Obj(install)) => install
            .iter()
            .filter(|(k, _)| RESUME_KEYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        _ => Vec::new(),
    }
}

/// The install keys inside `install`, with their values, in order.
fn install_keys_of(entry: &Json) -> Vec<(String, Json)> {
    match obj(entry).get("install") {
        Some(Json::Obj(install)) => install
            .iter()
            .filter(|(k, _)| INSTALL_KEYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        _ => Vec::new(),
    }
}

fn is_install_top_key(key: &str) -> bool {
    key == "is_installed" || key == "install"
}

fn fields_for(rng: &mut Rng) -> InstallFields {
    InstallFields {
        install_path: format!("/fake/steamapps/common/G{}", rng.below(100)),
        size_on_disk: rng.below(1 << 40).to_string(),
        buildid: rng.coin().then(|| rng.below(100).to_string()),
        source: [AcfSource::Native, AcfSource::Bottle, AcfSource::Bridge][rng.below(3) as usize],
    }
}

fn open_owner(fx: &Fixture) -> Owner {
    fx.seed(&[], Some(PINNED_NOW_MS));
    fx.open_with_shutdown(tokio::runtime::Handle::current(), Shutdown::new())
}

/// Replaces the owner's library without a push or a write.
fn load(owner: &Owner, entries: &[Json]) {
    owner.replace_entries(entries.to_vec(), PersistClass::Skip);
}

#[tokio::test]
async fn install_ops_touch_only_install_keys() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_owner(&fx);
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for round in 0..400 {
        let before = random_entry(&mut rng, "1000");
        load(&owner, std::slice::from_ref(&before));
        let fields = fields_for(&mut rng);
        let op = rng.below(5);
        let reply = match op {
            0 => owner.install_set("1000", &fields, PersistClass::Skip),
            1 => owner.install_survivor("1000", &fields, PersistClass::Skip),
            2 => owner.install_clear("1000", PersistClass::Skip),
            3 => owner.bridge_uninstalled("1000", PersistClass::Skip),
            _ => owner.bridge_installed("1000", &fields.install_path, PersistClass::Skip),
        };
        let after = reply.entry.expect("the entry is held");
        assert_eq!(
            keys_where(&before, |k| !is_install_top_key(k)),
            keys_where(&after, |k| !is_install_top_key(k)),
            "round {round} op {op}: an install op moved a key outside is_installed and install"
        );
        if op == 2 || op == 3 {
            // The one named exception: `install: {}` drops the resume keys inside `install`.
            assert_eq!(obj(&after).get("install"), Some(&Json::Obj(Obj::new())));
            assert_eq!(obj(&after).get("is_installed"), Some(&Json::Bool(false)));
        } else {
            assert_eq!(obj(&after).get("is_installed"), Some(&Json::Bool(true)));
            assert!(
                resume_keys_of(&after).is_empty(),
                "round {round}: a fresh install object holds no resume key (the TS builds a new one)"
            );
        }
    }
}

/// The keys of the `install` object that are not resume keys, with their values, in order.
fn non_resume_install_keys(entry: &Json) -> Vec<(String, Json)> {
    match obj(entry).get("install") {
        Some(Json::Obj(install)) => install
            .iter()
            .filter(|(k, _)| !RESUME_KEYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        _ => Vec::new(),
    }
}

#[tokio::test]
async fn resume_ops_touch_only_resume_keys() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_owner(&fx);
    let mut rng = Rng(0xA5A5_1234_9E37_79B1);
    for round in 0..600 {
        let before = random_entry(&mut rng, "1000");
        load(&owner, std::slice::from_ref(&before));
        let op_no = rng.below(6);
        let op = match op_no {
            0 => ResumeOp::MarkStarted {
                target_steamapps_dir: format!("/fake/steamapps-{}", rng.below(10)),
                installdir: format!("Dir{}", rng.below(10)),
                installed_at_start: rng.coin(),
            },
            1 => ResumeOp::Clear,
            2 => ResumeOp::MarkIncomplete,
            3 => ResumeOp::ClearPending,
            4 => ResumeOp::Surface,
            _ => ResumeOp::ClearUnbacked,
        };
        let after = owner
            .resume("1000", op)
            .entry
            .expect("the entry is held (a no-op still reports it)");

        // Outside `install` nothing moves, with the one named exception of the TS: markSteamInstallIncomplete
        // also writes is_installed: false (an installIncomplete event is "not installed, resumable").
        let outside = |k: &str| k != "install" && !(op_no == 2 && k == "is_installed");
        assert_eq!(
            keys_where(&before, outside),
            keys_where(&after, outside),
            "round {round} op {op_no}: a resume op moved a key outside `install`"
        );
        if op_no == 2 {
            assert_eq!(obj(&after).get("is_installed"), Some(&Json::Bool(false)));
        }
        // Inside `install`, every key that is not a resume key keeps its value and its place.
        assert_eq!(
            non_resume_install_keys(&before),
            non_resume_install_keys(&after),
            "round {round} op {op_no}: a resume op moved an install key"
        );
        if op_no == 0 {
            // The breadcrumb start writes all four, and the caller's values.
            assert_eq!(resume_keys_of(&after).len(), 4);
            assert_eq!(
                obj(&after)
                    .get("install")
                    .and_then(|i| i.get("steamResumePending")),
                Some(&Json::Bool(true))
            );
        }
    }
}

/// The result entry a Refresh would send for a held entry: a fresh random one for the owner_meta keys,
/// and install, resume and mac_arch values that differ from the held ones (a stale snapshot).
fn stale_result_for(rng: &mut Rng, held: &Json) -> Json {
    let mut result = random_entry(rng, jstr(held, "app_name"));
    if let Json::Obj(o) = &mut result {
        // A snapshot that saw the opposite install state, and a verdict nobody wrote.
        o.insert_js("is_installed", Json::Bool(rng.coin()));
        o.insert_js("install", install_object(rng));
        o.insert_js(MAC_ARCH_KEY, Json::Str("unknown".to_string()));
    }
    result
}

#[tokio::test]
async fn refresh_and_enrichment_touch_only_owner_meta_on_existing_entries() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_owner(&fx);
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    for round in 0..300 {
        // A library of 1 to 6 entries, appIds 1000 to 1005.
        let held_count = 1 + rng.below(6) as usize;
        let held: Vec<Json> = (0..held_count)
            .map(|i| random_entry(&mut rng, &format!("{}", 1000 + i)))
            .collect();
        load(&owner, &held);

        // The result: some held entries (in a random order), maybe a new one, some dropped.
        let mut ids: Vec<usize> = (0..held_count).filter(|_| rng.below(4) != 0).collect();
        rng.shuffle(&mut ids);
        let mut result: Vec<Json> = ids
            .iter()
            .map(|i| stale_result_for(&mut rng, &held[*i]))
            .collect();
        let new_id = format!("{}", 2000 + rng.below(3));
        let adds_new = rng.coin();
        if adds_new {
            result.push(random_entry(&mut rng, &new_id));
        }

        let reply = owner.apply_refresh(RefreshInput {
            entries: result.clone(),
            synced_at_ms: PINNED_NOW_MS,
        });
        let after = owner.snapshot().games;

        // Order is the result's order, and nothing else is held.
        let want_order: Vec<&str> = result.iter().map(|g| jstr(g, "app_name")).collect();
        let got_order: Vec<&str> = after.iter().map(|g| jstr(g, "app_name")).collect();
        assert_eq!(got_order, want_order, "round {round}: entry order");
        assert_eq!(
            reply.upserts, after,
            "round {round}: upserts are the held entries"
        );

        for (got, sent) in after.iter().zip(&result) {
            let app_id = jstr(got, "app_name");
            match held.iter().find(|h| jstr(h, "app_name") == app_id) {
                Some(was) => {
                    // The install, resume and mac_arch groups are the held entry's own, key by key.
                    assert_eq!(
                        keys_by_name(was, |k| !is_owner_meta_key(k)),
                        keys_by_name(got, |k| !is_owner_meta_key(k)),
                        "round {round} app {app_id}: a Refresh wrote a non-owner_meta key"
                    );
                    assert_eq!(install_keys_of(was), install_keys_of(got));
                    assert_eq!(resume_keys_of(was), resume_keys_of(got));
                    // The owner_meta group is the result's, including a key the result lacks.
                    assert_eq!(
                        keys_by_name(sent, is_owner_meta_key),
                        keys_by_name(got, is_owner_meta_key),
                        "round {round} app {app_id}: owner_meta is the result's"
                    );
                    assert!(!reply.needs_reconcile.contains(&app_id.to_string()));
                }
                None => {
                    assert_eq!(got, sent, "round {round}: a new entry is inserted whole");
                    assert!(reply.needs_reconcile.contains(&app_id.to_string()));
                }
            }
        }
        let want_removed: Vec<String> = held
            .iter()
            .map(|h| jstr(h, "app_name").to_string())
            .filter(|id| !want_order.contains(&id.as_str()))
            .collect();
        assert_eq!(reply.removed, want_removed, "round {round}: removed");

        // Enrichment: the same rule, one entry at a time.
        for app in 1000..1000 + held_count {
            let app_id = app.to_string();
            let Some(before) = owner.get(&app_id) else {
                // Dropped by the Refresh: an enrichment must not bring it back.
                let enriched = random_entry(&mut rng, &app_id);
                let reply = owner.apply_enrichment(&app_id, enriched);
                assert_eq!(reply.entry, None, "round {round}: never fabricated");
                assert_eq!(owner.get(&app_id), None);
                continue;
            };
            let enriched = stale_result_for(&mut rng, &before);
            let got = owner
                .apply_enrichment(&app_id, enriched.clone())
                .entry
                .expect("held");
            assert_eq!(
                keys_by_name(&before, |k| !is_owner_meta_key(k)),
                keys_by_name(&got, |k| !is_owner_meta_key(k)),
                "round {round} app {app_id}: enrichment wrote a non-owner_meta key"
            );
            // Every owner_meta key the enriched game carries is now the entry's.
            for (key, value) in keys_by_name(&enriched, is_owner_meta_key) {
                assert_eq!(obj(&got).get(&key), Some(&value), "round {round}: {key}");
            }
            // A key the game lacks keeps the value the entry had (a merge, not a replace).
            for (key, value) in keys_by_name(&before, is_owner_meta_key) {
                if obj(&enriched).get(&key).is_none() {
                    assert_eq!(obj(&got).get(&key), Some(&value));
                }
            }
        }
    }
    assert!(owner.flush(Duration::from_secs(10)));
}

/// 89 WR-07: `app_name` and `runner` say which app an entry is. The owner keys its map by the app id, so
/// an enrichment called directly never writes them onto the entry it holds.
#[tokio::test]
async fn an_enrichment_keeps_the_identity_keys_of_the_entry_it_holds() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_owner(&fx);
    load(&owner, &[game("1000")]);

    let enriched =
        parse_text(r#"{"app_name":"2000","runner":"gog","title":"A New Title","art_cover":""}"#);
    let got = owner
        .apply_enrichment("1000", enriched)
        .entry
        .expect("held");

    assert_eq!(jstr(&got, "app_name"), "1000");
    assert_eq!(jstr(&got, "runner"), "steam");
    assert_eq!(jstr(&got, "title"), "A New Title");
    assert_eq!(owner.get("1000"), Some(got));
    assert_eq!(owner.get("2000"), None);
    assert!(owner.flush(Duration::from_secs(10)));
}

/// An independent reference for a settled Mac arch (not the code under test): verified, or a Mach-O `'32'`.
fn arch_settled(meta: &Option<Json>) -> bool {
    let Some(meta) = meta else {
        return false;
    };
    let verified = meta.get("mac_arch_verified") == Some(&Json::Bool(true));
    let macho_32 = meta.get("mac_arch").and_then(Json::as_str) == Some("32")
        && meta.get("mac_arch_source").and_then(Json::as_str) != Some("known-fix");
    verified || macho_32
}

#[tokio::test]
async fn mac_arch_ops_touch_only_mac_arch_key() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_owner(&fx);
    let mut rng = Rng(0x51_7CC1_B727_220A);
    let mut seeds_over_verified = 0;
    for round in 0..600 {
        let before = random_entry(&mut rng, "1000");
        load(&owner, std::slice::from_ref(&before));
        let op_no = rng.below(4);
        // Reopen the arch on half the rounds, so a verdict meets both a settled and an unsettled arch
        // (the metadata store outlives a round: after the first verdict the arch stays verified).
        if rng.below(2) == 0 {
            for key in ["mac_arch_verified", "mac_arch"] {
                owner
                    .remove_metadata_subkey("1000", key)
                    .expect("reopen the arch");
            }
        }
        let meta = owner.metadata_entry("1000");
        let settled = arch_settled(&meta);
        let verified =
            meta.as_ref().and_then(|m| m.get("mac_arch_verified")) == Some(&Json::Bool(true));
        let reply = match op_no {
            0 => owner.apply_mac_arch_verdict("1000", MacArch::Bit32),
            1 => owner.apply_mac_arch_verdict("1000", MacArch::Bit64),
            2 => owner.seed_known_fix("1000", true),
            _ => owner.seed_known_fix("1000", false),
        };
        let after = reply.entry.expect("the entry is held");

        // Every key but `mac_arch` is the held entry's, with its value and its place.
        assert_eq!(
            keys_where(&before, |k| k != MAC_ARCH_KEY),
            keys_where(&after, |k| k != MAC_ARCH_KEY),
            "round {round} op {op_no}: a Mac arch op moved a key other than mac_arch"
        );
        // `mac_arch` keeps its place when the entry had one, and goes last when it is new.
        let position = |e: &Json| obj(e).iter().position(|(k, _)| k == MAC_ARCH_KEY);
        if let (Some(was), Some(now)) = (position(&before), position(&after)) {
            assert_eq!(was, now, "round {round}: mac_arch moved");
        }
        let got = obj(&after).get(MAC_ARCH_KEY);
        match op_no {
            // A verdict for a settled arch is refused (quick 261204-9na): `mac_arch` is the loaded entry's.
            0 | 1 if settled => assert_eq!(
                got,
                obj(&before).get(MAC_ARCH_KEY),
                "round {round} op {op_no}: a verdict for a settled arch changed mac_arch"
            ),
            0 => assert_eq!(got, Some(&Json::Str("32".to_string()))),
            1 => assert_eq!(got, Some(&Json::Str("64".to_string()))),
            // A hint for a verified arch is refused (quick 261204-bjv): `mac_arch` is the loaded entry's.
            2 if verified => {
                seeds_over_verified += 1;
                assert_eq!(
                    got,
                    obj(&before).get(MAC_ARCH_KEY),
                    "round {round} op {op_no}: a seed over a verified arch changed mac_arch"
                );
            }
            // An app already seeded in `steam_metadata` is left alone: nothing is written.
            2 => assert!(
                got == Some(&Json::Str("32".to_string())) || got == obj(&before).get(MAC_ARCH_KEY),
                "round {round}: a seed wrote {got:?}"
            ),
            // Retracting a seed writes `unknown`; with nothing to retract nothing is written.
            _ => assert!(
                got == obj(&before).get(MAC_ARCH_KEY)
                    || got == Some(&Json::Str("unknown".to_string())),
                "round {round}: a retraction wrote {got:?}"
            ),
        }
    }
    assert!(
        seeds_over_verified > 0,
        "the seed arm never met a verified arch"
    );
    assert!(owner.flush(Duration::from_secs(10)));
}

#[test]
fn owner_meta_keys_hold_no_key_of_another_group() {
    for key in OWNER_META_KEYS {
        assert!(!is_install_top_key(key), "{key} is the install group's");
        assert_ne!(*key, MAC_ARCH_KEY, "mac_arch is its own group");
        // `version` is both a top-level owner_meta key and `install.version`: different keys.
        assert!(!RESUME_KEYS.contains(key), "{key} lives inside `install`");
    }
}
