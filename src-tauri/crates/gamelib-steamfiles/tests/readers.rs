//! Fixture tests for the non-ACF readers (plan 75-08).
//!
//! The committed `valve/*.vdf` fixtures wrap the manifest in a `steam_client_win64` root, so
//! the TS oracle (and therefore Rust) reports `no win64 root` for all of them (see
//! `expected.json`). The real Valve manifest has `win64` at the top level; the cases that need
//! that shape are generated inline by `manifest()`.

use gamelib_steamfiles::readers::*;
use std::path::{Path, PathBuf};

fn fx(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(rel)
}

const FILE_OK: &str = "bins_win64.zip.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SHA_OK: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn manifest(version: &str, file: &str, sha: &str, size: &str) -> String {
    format!(
        "\"win64\"\n{{\n\t\"version\"\t{version}\n\t\"bins_win64\"\n\t{{\n\t\t\"file\"\t\"{file}\"\n\t\t\"sha2\"\t\"{sha}\"\n\t\t\"size\"\t{size}\n\t}}\n}}\n"
    )
}

fn check(text: &str) -> ValveManifestResult {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("m.vdf");
    std::fs::write(&p, text).unwrap();
    parse_valve_manifest(&p)
}

fn reason(text: &str) -> String {
    let r = check(text);
    assert!(!r.ok, "{text}");
    r.reason.unwrap()
}

#[test]
fn valve_good() {
    let r = check(&manifest("\"1700000000\"", FILE_OK, SHA_OK, "\"1048576\""));
    assert!(r.ok);
    let pkg = r.pkg.unwrap();
    assert_eq!(pkg.manifest_version, "1700000000");
    assert_eq!(pkg.file, FILE_OK);
    assert_eq!(pkg.sha2, SHA_OK);
    assert_eq!(pkg.size, 1_048_576);
}

#[test]
fn valve_fixtures_match_oracle_wrapped_shape() {
    for n in [
        "good",
        "no-bins",
        "no-win64",
        "bad-file",
        "bad-sha",
        "size-too-big",
        "size-as-string",
        "version-number",
    ] {
        let r = parse_valve_manifest(&fx(&format!("valve/{n}.vdf")));
        assert!(!r.ok, "{n}");
        assert_eq!(r.reason.as_deref(), Some("no win64 root"), "{n}");
    }
}

#[test]
fn valve_forbidden_key_before_parse() {
    let r = parse_valve_manifest(&fx("valve/forbidden-proto.vdf"));
    assert_eq!(r.reason.as_deref(), Some("forbidden key __proto__"));
    // Even an unparseable file is rejected on the forbidden key first.
    assert_eq!(
        reason("\"constructor\" { \"a\" "),
        "forbidden key constructor"
    );
}

#[test]
fn valve_too_large_from_metadata() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("big.vdf");
    std::fs::write(&p, vec![b' '; MAX_VALVE_MANIFEST_BYTES as usize + 1]).unwrap();
    assert_eq!(
        parse_valve_manifest(&p).reason.as_deref(),
        Some("manifest too large")
    );
}

#[test]
fn valve_missing_and_non_utf8_are_not_text() {
    let r = parse_valve_manifest(&fx("valve/does-not-exist.vdf"));
    assert!(!r.ok);
    assert_eq!(r.reason.as_deref(), Some("not text"));
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("b.vdf");
    std::fs::write(&p, [0xff, 0xfe, 0x00]).unwrap();
    assert_eq!(parse_valve_manifest(&p).reason.as_deref(), Some("not text"));
}

#[test]
fn valve_malformed_did_not_parse() {
    assert_eq!(reason("\"win64\" {"), "manifest did not parse");
}

#[test]
fn valve_shape_reasons() {
    assert_eq!(reason("\"linux64\" { \"a\" \"b\" }"), "no win64 root");
    assert_eq!(
        reason("\"win64\" { \"version\" \"1\" }"),
        "no bins_win64 node"
    );
    assert_eq!(
        reason(&manifest("\"1\"", "bins_win64.zip.zzzz", SHA_OK, "\"5\"")),
        "bad bins_win64 file"
    );
    assert_eq!(
        reason(&manifest("\"1\"", FILE_OK, "nothex", "\"5\"")),
        "bad bins_win64 sha2"
    );
    assert_eq!(
        reason(&manifest("\"1\"", FILE_OK, SHA_OK, "\"999999999999\"")),
        "bad bins_win64 size"
    );
    assert_eq!(
        reason(&manifest("\"1\"", FILE_OK, SHA_OK, "\"0\"")),
        "bad bins_win64 size"
    );
    assert_eq!(
        reason(&manifest("\"x\"", FILE_OK, SHA_OK, "\"5\"")),
        "bad manifest version"
    );
}

#[test]
fn valve_size_leading_zeros_and_unquoted_version() {
    let r = check(&manifest("1700000000", FILE_OK, SHA_OK, "\"0000000042\""));
    assert!(r.ok);
    let pkg = r.pkg.unwrap();
    assert_eq!(pkg.size, 42);
    assert_eq!(pkg.manifest_version, "1700000000");
}

#[test]
fn installscript_duplicate_entries_in_file_order() {
    let r = read_installscript(&fx("installscript/dotnet-duplicate.vdf"));
    assert!(r.exists);
    let e = r.entries.unwrap();
    assert_eq!(e.len(), 2);
    assert_eq!(e[0].name, "4.8");
    assert_eq!(e[1].name, "4.8");
    assert!(e[0].processes[0]
        .process
        .ends_with("dotNetFx40_Full_x86_x64.exe"));
    assert!(e[1].processes[0]
        .process
        .ends_with("NDP48-x86-x64-AllOS-ENU.exe"));
    assert_eq!(e[1].processes[0].command.as_deref(), Some("/q /norestart"));
    assert_eq!(e[0].minimum_has_run_value, 1);
}

#[test]
fn installscript_conditionals_ignored() {
    let e = read_installscript(&fx("installscript/conditionals.vdf"))
        .entries
        .unwrap();
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].name, "VC 2019");
    assert_eq!(
        e[0].processes[0].process,
        "%INSTALLDIR%\\vcredist\\VC_redist.x64.exe"
    );
}

#[test]
fn installscript_escapes_decoded() {
    let e = read_installscript(&fx("installscript/escapes.vdf"))
        .entries
        .unwrap();
    assert_eq!(
        e[0].processes[0].process,
        "%INSTALLDIR%\\Redist\\DXSETUP.exe"
    );
    assert_eq!(
        e[0].processes[0].command.as_deref(),
        Some("/silent \"quoted\"")
    );
}

/// 75 WR-06: a single-backslash Windows path keeps `\n` / `\t` literally (only `\\` and `\"`
/// are decoded, as the replaced `parseKv1` did).
#[test]
fn installscript_single_backslash_paths_not_control_decoded() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("i.vdf");
    std::fs::write(
        &p,
        r#""InstallScript" { "Run Process" { "DotNet\tools" {
            "HasRunKey" "HKLM\Software\Valve\ndp"
            "Process 1" "%INSTALLDIR%\_CommonRedist\DotNet\4.8\ndp48-x86-x64-allos-enu.exe"
            "Command 1" "/q \"x\" \tools\new" } } }"#,
    )
    .unwrap();
    let e = read_installscript(&p).entries.unwrap();
    assert_eq!(
        e[0].processes[0].process,
        r"%INSTALLDIR%\_CommonRedist\DotNet\4.8\ndp48-x86-x64-allos-enu.exe"
    );
    assert_eq!(
        e[0].processes[0].command.as_deref(),
        Some(r#"/q "x" \tools\new"#)
    );
    assert_eq!(
        e[0].has_run_key.as_deref(),
        Some(r"HKLM\Software\Valve\ndp")
    );
    assert_eq!(e[0].name, r"DotNet\tools");
}

#[test]
fn installscript_none_cases() {
    for n in ["no-run-process", "malformed"] {
        let r = read_installscript(&fx(&format!("installscript/{n}.vdf")));
        assert!(r.exists, "{n}");
        assert!(r.entries.is_none(), "{n}");
    }
    let r = read_installscript(&fx("installscript/missing.vdf"));
    assert!(!r.exists);
    assert!(r.entries.is_none());
}

#[test]
fn installscript_fields() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("i.vdf");
    std::fs::write(
        &p,
        "\"InstallScript\" { \"Run Process\" { \"X\" { \"HasRunKey\" \"HKLM\\\\k\" \
         \"MinimumHasRunValue\" \"3\" \"Process 1\" \"a.exe\" \"Process 2\" \"b.exe\" \
         \"Command 2\" \"/q\" \"Requirement_OS\" { \"Is64BitWindows\" \"1\" \"OSType\" \"Windows 10\" } } } }",
    )
    .unwrap();
    let e = read_installscript(&p).entries.unwrap();
    assert_eq!(e[0].has_run_key.as_deref(), Some("HKLM\\k"));
    assert_eq!(e[0].minimum_has_run_value, 3);
    assert_eq!(e[0].processes.len(), 2);
    assert_eq!(e[0].processes[0].command, None);
    let os = e[0].requirement_os.as_ref().unwrap();
    assert_eq!(os.is64_bit_windows.as_deref(), Some("1"));
    assert_eq!(os.os_type.as_deref(), Some("Windows 10"));
    let j = serde_json::to_value(&e[0]).unwrap();
    assert!(j.get("hasRunKey").is_some() && j["requirementOs"].get("is64BitWindows").is_some());
}

fn running(text: &str) -> u32 {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("registry.vdf");
    std::fs::write(&p, text).unwrap();
    read_running_app_id(&p).running_app_id
}

#[test]
fn registry_fixtures() {
    let id = |n: &str| read_running_app_id(&fx(&format!("registry/{n}.vdf"))).running_app_id;
    assert_eq!(id("running"), 1_245_620);
    assert_eq!(id("not-running"), 0);
    assert_eq!(id("missing-key"), 0);
    assert_eq!(id("missing"), 0);
    // Divergence from the case-exact TS oracle (returned 0), recorded in plan 23.
    assert_eq!(id("lowercase"), 1_245_620);
}

#[test]
fn registry_malformed_and_garbage_are_zero() {
    assert_eq!(running("\"Registry\" { \"HKCU\" {"), 0);
    let wrap = |v: &str| {
        format!(
            "\"Registry\" {{ \"HKCU\" {{ \"Software\" {{ \"Valve\" {{ \"Steam\" {{ \"RunningAppID\" \"{v}\" }} }} }} }} }}"
        )
    };
    assert_eq!(running(&wrap("abc")), 0);
    assert_eq!(running(&wrap("99999999999")), 0);
    assert_eq!(running(&wrap("42")), 42);
}

/// Binary KV: `UserConfig { BetaKey "<key>" }` as the first root map, hex-encoded.
fn blob_hex(key: &str) -> String {
    let mut b = vec![0u8];
    b.extend_from_slice(b"UserConfig\0");
    b.push(1);
    b.extend_from_slice(b"BetaKey\0");
    b.extend_from_slice(key.as_bytes());
    b.push(0);
    b.extend_from_slice(&[8, 8]);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn localconfig(app_entries: &str) -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("localconfig.vdf");
    std::fs::write(
        &p,
        format!(
            "\"UserLocalConfigStore\"\n{{\n\t\"UserAppConfig\"\n\t{{\n{app_entries}\n\t}}\n}}\n"
        ),
    )
    .unwrap();
    (d, p)
}

#[test]
fn localconfig_decodes_binary_blob() {
    let (_d, p) = localconfig(&format!("\"10\" \"{}\"", blob_hex("beta_a")));
    assert_eq!(
        read_localconfig_beta_key(&p, "10").beta_key.as_deref(),
        Some("beta_a")
    );
    assert_eq!(read_localconfig_beta_key(&p, "20").beta_key, None);
    assert_eq!(read_localconfig_beta_key(&p, "abc").beta_key, None);
}

#[test]
fn localconfig_fixtures() {
    // The committed hex is plain ASCII, not a binary KV blob: no key. Outside-block app 10 too.
    let p = fx("localconfig/userappconfig.vdf");
    assert_eq!(read_localconfig_beta_key(&p, "10").beta_key, None);
    assert_eq!(read_localconfig_beta_key(&p, "20").beta_key, None);
    let n = fx("localconfig/none.vdf");
    assert_eq!(read_localconfig_beta_key(&n, "10").beta_key, None);
    assert_eq!(
        read_localconfig_beta_key(&fx("localconfig/missing.vdf"), "10").beta_key,
        None
    );
}

#[test]
fn localconfig_app_outside_block_is_ignored() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("lc.vdf");
    std::fs::write(
        &p,
        format!(
            "\"S\" {{ \"apps\" {{ \"10\" {{ \"BetaKey\" \"x\" }} }} \"UserAppConfig\" {{ \"20\" \"{}\" }} }}",
            blob_hex("b")
        ),
    )
    .unwrap();
    assert_eq!(read_localconfig_beta_key(&p, "10").beta_key, None);
    assert_eq!(
        read_localconfig_beta_key(&p, "20").beta_key.as_deref(),
        Some("b")
    );
}

#[test]
fn localconfig_bad_blobs_are_none() {
    for hex in [
        "abc".to_string(),                    // odd length
        "zz".to_string(),                     // not hex
        String::new(),                        // empty
        "0055736572436f6e666967".to_string(), // truncated binary KV
        blob_hex("bad key!"),                 // fails is_valid_beta_key
        blob_hex(&"a".repeat(65)),            // too long
    ] {
        let (_d, p) = localconfig(&format!("\"10\" \"{hex}\""));
        assert_eq!(read_localconfig_beta_key(&p, "10").beta_key, None, "{hex}");
    }
}

#[test]
fn localconfig_beta_key_only_inside_userconfig() {
    // BetaKey at the blob root (not under UserConfig) is not a beta key.
    let mut b = vec![1u8];
    b.extend_from_slice(b"BetaKey\0beta_a\0\x08");
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let (_d, p) = localconfig(&format!("\"10\" \"{hex}\""));
    assert_eq!(read_localconfig_beta_key(&p, "10").beta_key, None);
}

#[test]
fn results_serialize_camel_case() {
    let j = serde_json::to_value(RunningAppIdResult { running_app_id: 5 }).unwrap();
    assert_eq!(j["runningAppId"], 5);
    let j = serde_json::to_value(LocalConfigBetaKeyResult { beta_key: None }).unwrap();
    assert!(j.get("betaKey").is_some());
}

#[test]
fn localconfig_path_for_derives_account_id() {
    let root = Path::new("/s");
    assert_eq!(
        localconfig_path_for(root, 76561198000000001),
        Some(PathBuf::from("/s/userdata/39734273/config/localconfig.vdf"))
    );
    assert_eq!(localconfig_path_for(root, STEAM_ID64_BASE), None);
    assert_eq!(localconfig_path_for(root, 5), None);
    assert_eq!(
        localconfig_path_for(root, STEAM_ID64_BASE + (1u64 << 32)),
        None
    );
}

#[test]
fn playtime_reader_reads_fixture() {
    let m = read_localconfig_playtime(&fx("localconfig/playtime.vdf"));
    let lp = |p, l| LocalPlaytime {
        playtime_minutes: p,
        last_played: l,
    };
    assert_eq!(m.get(&10), Some(&lp(Some(120), Some(1700000000))));
    assert_eq!(m.get(&20), Some(&lp(Some(5), Some(1600000000))));
    assert_eq!(m.get(&30), Some(&lp(None, Some(1650000000))));
    assert_eq!(m.get(&40), Some(&lp(Some(77), None)));
    assert!(!m.contains_key(&50));
    assert!(!m.contains_key(&60));
    assert!(!m.contains_key(&70));
    assert_eq!(m.get(&80), Some(&lp(None, Some(12))));
    assert_eq!(m.len(), 5);
}

#[test]
fn playtime_reader_fail_soft() {
    assert!(read_localconfig_playtime(&fx("localconfig/none.vdf")).is_empty());
    assert!(read_localconfig_playtime(&fx("localconfig/missing.vdf")).is_empty());
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("localconfig.vdf");
    std::fs::write(&p, "\"UserLocalConfigStore\"\n{\n\"Software\"\n{\n").unwrap();
    assert!(read_localconfig_playtime(&p).is_empty());
}

#[test]
fn playtime_reader_rejects_over_cap() {
    let p = fx("localconfig/playtime.vdf");
    assert!(!read_localconfig_playtime_capped(&p, 1 << 20).is_empty());
    assert!(read_localconfig_playtime_capped(&p, 16).is_empty());
}

fn loginusers(text: &str) -> Option<bool> {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("loginusers.vdf");
    std::fs::write(&p, text).unwrap();
    read_loginusers_offline_mode(&p).wants_offline_mode
}

fn user(id: &str, most_recent: &str, offline: Option<&str>) -> String {
    let offline = offline
        .map(|v| format!("\"WantsOfflineMode\" \"{v}\""))
        .unwrap_or_default();
    format!(
        "\"{id}\" {{ \"AccountName\" \"a{id}\" \"MostRecent\" \"{most_recent}\" {offline} \"SkipOfflineModeWarning\" \"0\" }}"
    )
}

#[test]
fn loginusers_offline_mode_reads_the_most_recent_user() {
    let users = |body: String| format!("\"users\" {{ {body} }}");
    // Mac Steam's own file on 2026-11-21 after a "Logged In Elsewhere" kick: one user, "0".
    assert_eq!(
        loginusers(&users(user("765611", "1", Some("0")))),
        Some(false)
    );
    assert_eq!(
        loginusers(&users(user("765611", "1", Some("1")))),
        Some(true)
    );
    // Key absent is not offline mode.
    assert_eq!(loginusers(&users(user("765611", "1", None))), Some(false));
    // The MostRecent user wins over file order.
    let two = format!("{}{}", user("1", "0", Some("1")), user("2", "1", Some("0")));
    assert_eq!(loginusers(&users(two)), Some(false));
    let two = format!("{}{}", user("1", "1", Some("1")), user("2", "0", Some("0")));
    assert_eq!(loginusers(&users(two)), Some(true));
    // A sole user with no MostRecent mark is still the user.
    assert_eq!(loginusers(&users(user("1", "0", Some("1")))), Some(true));
    // Several users and none marked: no pick.
    let two = format!("{}{}", user("1", "0", Some("1")), user("2", "0", Some("1")));
    assert_eq!(loginusers(&users(two)), None);
    // Case-insensitive keys, as Steam's KV is.
    assert_eq!(
        loginusers("\"Users\" { \"1\" { \"mostrecent\" \"1\" \"wantsofflinemode\" \"1\" } }"),
        Some(true)
    );
}

#[test]
fn loginusers_offline_mode_fails_soft() {
    assert_eq!(loginusers(""), None);
    assert_eq!(loginusers("\"users\" { \"1\" {"), None);
    assert_eq!(loginusers("\"users\" \"x\""), None);
    assert_eq!(loginusers("\"users\" { }"), None);
    assert_eq!(
        read_loginusers_offline_mode(Path::new("/nonexistent/gamelib/loginusers.vdf"))
            .wants_offline_mode,
        None
    );
}

fn current_id(text: &str) -> Option<u64> {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("loginusers.vdf");
    std::fs::write(&p, text).unwrap();
    read_loginusers_current_id64(&p)
}

// Made-up SteamID64s, above the individual-universe base.
const FIRST_ID: u64 = 76_561_197_960_266_839;
const SECOND_ID: u64 = 76_561_197_960_267_950;

#[test]
fn loginusers_current_id_is_the_most_recent_user() {
    let users = |body: String| format!("\"users\" {{ {body} }}");
    let (first, second) = (FIRST_ID.to_string(), SECOND_ID.to_string());
    let two = format!("{}{}", user(&first, "0", None), user(&second, "1", None));
    assert_eq!(current_id(&users(two)), Some(SECOND_ID));
    let two = format!("{}{}", user(&first, "1", None), user(&second, "0", None));
    assert_eq!(current_id(&users(two)), Some(FIRST_ID));
    // Case-insensitive keys, as Steam's KV is.
    assert_eq!(
        current_id(&format!(
            "\"Users\" {{ \"{first}\" {{ \"mostrecent\" \"0\" }} \"{second}\" {{ \"mostrecent\" \"1\" }} }}"
        )),
        Some(SECOND_ID)
    );
    // A sole user with no mark is the user; several unmarked users give no pick.
    assert_eq!(current_id(&users(user(&first, "0", None))), Some(FIRST_ID));
    let two = format!("{}{}", user(&first, "0", None), user(&second, "0", None));
    assert_eq!(current_id(&users(two)), None);
}

/// Steam for Windows on 2027-01-02: `AutoLogin` and no `MostRecent`.
#[test]
fn loginusers_current_id_is_the_auto_login_user_when_none_is_most_recent() {
    let block = |id: u64, auto_login: &str, timestamp: u32| {
        format!(
            "\"{id}\" {{ \"AccountName\" \"a{id}\" \"RememberPassword\" \"1\" \"WantsOfflineMode\" \"{auto_login}\" \"AutoLogin\" \"{auto_login}\" \"timestamp\" \"{timestamp}\" }}"
        )
    };
    let users = |first: String, second: String| format!("\"users\" {{ {first} {second} }}");
    let text = users(block(FIRST_ID, "0", 100), block(SECOND_ID, "1", 200));
    assert_eq!(current_id(&text), Some(SECOND_ID));
    assert_eq!(loginusers(&text), Some(true));
    let text = users(block(FIRST_ID, "1", 200), block(SECOND_ID, "0", 100));
    assert_eq!(current_id(&text), Some(FIRST_ID));
    // Another user signed in later, two are marked, or none is: no pick.
    for (first, second) in [
        (("1", 100), ("0", 200)),
        (("1", 200), ("1", 200)),
        (("0", 100), ("0", 200)),
    ] {
        let text = users(
            block(FIRST_ID, first.0, first.1),
            block(SECOND_ID, second.0, second.1),
        );
        assert_eq!(current_id(&text), None, "{first:?} {second:?}");
    }
    // `MostRecent` wins where both are written.
    let text = users(
        user(&FIRST_ID.to_string(), "1", None),
        block(SECOND_ID, "1", 200),
    );
    assert_eq!(current_id(&text), Some(FIRST_ID));
}

#[test]
fn loginusers_current_id_refuses_a_key_that_is_not_an_individual_id() {
    let users = |body: String| format!("\"users\" {{ {body} }}");
    for key in [
        "name",
        "",
        "-1",
        "765611",
        // The base itself (account 0), and past the 32-bit account range.
        "76561197960265728",
        "76561202255233024",
        "99999999999999999999",
    ] {
        assert_eq!(current_id(&users(user(key, "1", None))), None, "{key:?}");
    }
}

#[test]
fn loginusers_current_id_fails_soft() {
    assert_eq!(current_id(""), None);
    assert_eq!(current_id("\"users\" { \"76561197960266839\" {"), None);
    assert_eq!(current_id("\"users\" \"x\""), None);
    assert_eq!(current_id("\"users\" { }"), None);
    assert_eq!(
        read_loginusers_current_id64(Path::new("/nonexistent/gamelib/loginusers.vdf")),
        None
    );
}
