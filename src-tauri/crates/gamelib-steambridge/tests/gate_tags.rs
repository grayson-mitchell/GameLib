//! 95-07: every golden family has a manifest, the family list names every family directory, and every case
//! carries a tag the TypeScript oracle knows. Prints `gate tag <tag>: <n>` per tag, past libtest's capture.
//!
//! This test keeps the tags honest, so a live failure can be mapped to a recorded case: a family directory
//! nothing would replay (no `MANIFEST.json`), a family this file does not name, and a tag outside the shared
//! vocabulary each fail. The vocabulary is read from the `GATE_TAGS` literal in the oracle's own source
//! (`steamBridgeOracle/harness.ts`), so the two cannot drift.
//!
//! The per-tag floor lives here since 95.3-12 ([`TAG_FLOOR`]): the live gate's items map to a tag each (verify
//! clean and repaired, a verified reinstall, a stop mid-run, a CEG title, a fresh install), and a tag with too
//! few recorded cases is a gate item with nothing to map to. The floor is checked over the real families'
//! census, the one printed below, never a list typed in a test. The 82 D-05 guards prove each check can fail:
//! planted census maps missing a required tag, and holding one `verify-clean-repaired` case, each fail.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use common::{load_family_in, print_line, GOLDEN_ROOT};

/// The Phase 95 families, as of 95-07, plus the shared-redist `redist_pure` and `redist_run` families (95.1-01)
/// and the per-game bridge bottle removal family `bottle_remove` (95.1-05), plus the bridge install flow
/// `install_flow` (95.2-01), plus the bridge update flow `update_flow` (95.3-01), plus the bridge verify flow
/// `verify_flow` and the bridge uninstall flow `uninstall_flow` (95.3-04), plus the native helper's wire codec
/// `helper_protocol` (96-01), plus the helper spawn, line handling, relay and registry `helper_spawn` (96-03), plus the helper readiness machine `helper_ready` (96-05), plus the other-session guard and "Play here" kick `other_session` (96-09), plus the per-game bridge bottle lifecycle `bottle_lifecycle` (96-11), plus the bridged Play's launch body `launch_flow` (96-20), plus the bridged session's process monitor and headless watch `session_monitor` (96-23), plus the bottled-Steam launch `bottled_launch` (96.3-01), plus the bottled-Steam process monitor with its waiting-for-Steam state `bottled_monitor` (96.3-05), plus the bottle facts the TS twin keeps `bottled_facts` (96.3-05), plus the bottled-Steam setup `bottled_provision` (96.3-07), plus the bridge launch head `launch_head` (97-01), plus the bridge known fixes `known_fixes` (97-02), plus the head notices `notices` (97-02), plus the direct-launch bridge arm `direct_bridge_verdict` (97-02), plus the ntdll patch vectors `drm_ntdll` (97.1-01), plus the DRM trace grammar `drm_trace` (97.1-02), plus the pure DRM vectors `drm_pure` (97.1-03), plus the clone core `clone` (97.1-04, 97.1-05), plus the Valve client `drm_valve` (97.1-06), plus the lsteamclient component `drm_component` (97.1-07), plus the DRM bottle stage `drm_stage` and restore `drm_restore` (97.1-08), plus the DRM setup `drm_setup` (97.1-09), plus the DRM launch `drm_launch` (97.1-10), plus the overlay's pure vectors `overlay_pure` (97.2-01), plus the overlay's file effects `overlay_files` (97.2-02), plus the overlay attach watch `overlay_watch` (97.2-03), plus the overlay's TCP preparation `overlay_prepare` (97.2-04), plus the bridge session reactions `session_reactions` (97.2-07).
/// A family added later must be named here too.
const FAMILIES: [&str; 44] = [
    "bottle_lifecycle",
    "bottle_remove",
    "bottled_facts",
    "bottled_launch",
    "bottled_monitor",
    "bottled_provision",
    "clone",
    "coverage",
    "direct_bridge_verdict",
    "drm_component",
    "drm_launch",
    "drm_ntdll",
    "drm_pure",
    "drm_restore",
    "drm_setup",
    "drm_stage",
    "drm_trace",
    "drm_valve",
    "helper_protocol",
    "helper_ready",
    "helper_spawn",
    "install_flow",
    "known_fixes",
    "launch_exe",
    "launch_flow",
    "launch_head",
    "notices",
    "originals",
    "other_session",
    "overlay_files",
    "overlay_prepare",
    "overlay_pure",
    "overlay_watch",
    "place",
    "redist_pure",
    "redist_run",
    "remove_all_copies",
    "session_monitor",
    "session_reactions",
    "uninstall_flow",
    "update_flow",
    "verdict",
    "verify_flow",
    "walk",
];

/// The fewest cases each live-gate tag must hold across all the families (95.3-12). Each tag is the recorded
/// case a live gate item maps back to:
/// - `verify-clean-repaired` (2): the verify gate item has a clean run and a repaired run, one case each;
/// - `verified-reinstall` (4): a title the bridge already verified, reinstalled and still verified (the place
///   cases plus the install, update and verify flows that keep it so);
/// - `stop-mid-install` (1): a stop part way through a run;
/// - `ceg-dead-end` (1): a CEG title, whose install ends in the dead end;
/// - `fresh-install` (1): a first install of a title.
///
/// Each of the eight 96 tags is a 96.4 live-gate item (96-26, D-08), floored at the count the 96 families hold
/// when 96 closed: `helper-steam-wait` (7, the Steam wait), `two-games-at-once` (4, two games at once),
/// `launch-verified-relaunch` (3, a verified title relaunched), `stop-mid-session` (6, Stop mid-session),
/// `deadline-fired` (5, the launch deadline), `bottle-reuse` (1, bottle reuse),
/// `bottle-remove-sibling-untouched` (7, a sibling bottle untouched) and `builtin-engine-selection` (10, the
/// built-in engine's selection, 87 56b-1).
///
/// Each of the three bottled tags is a 96.4 bottled live item (ROADMAP 96.4 SC3, 96.3 OD-C), floored at the count
/// the bottled families hold when 96.3 closed: `bottled-relaunch` (2, the bottled launch cases a relaunch maps to),
/// `bottled-setup-reuse` (2, the Setup short-circuit and the payload a second setup reuses) and `bottled-stop` (3,
/// Stop per OD-B). A floor of 0 would mean a recorder lost its tag; that is a defect to fix, not a floor to lower.
///
/// `bridge-known-fix` (4) is the 97.3 live gate's known-fix item (97-02): a title that ships a bundled fix, applied
/// by the bridge (Mining Mechs' graphics backend, HOARD's shim feature line, the 3205720 backend and the 284100
/// registry and GStreamer overlay).
///
/// `drm-mode-launch` (1) is the 97.3 live gate's DRM-mode Play item (97.1-10): a SteamStub title launched in the
/// steamclient layer, from the head's DRM arm to the launch op's input.
///
/// `overlay-launch` (61) is the 97.3 live gate's overlay item (97.2-04, 97.2-05, 97.2-06, D-05): a bridged title launched with the
/// Steam overlay on, from the head's overlay seam to the launch op's input (the TCP clone, the fallback engine, the shim that is
/// missing, the DRM clone).
///
/// `overlay-exit-notice` (27) is the 97.3 live gate's abnormal-exit item (97.2-07, D-05): a bridged title launched with the
/// Steam overlay on whose game exits inside 30 seconds, from the session event to the in-app notice and the OS notification
/// (the stop and the wrapper's settle in either order, the 3 second grace, a refused push).
///
/// Raising a number is deliberate: a count measured today is a floor only once it is written here.
const TAG_FLOOR: [(&str, usize); 20] = [
    ("verify-clean-repaired", 2),
    ("verified-reinstall", 4),
    ("stop-mid-install", 1),
    ("ceg-dead-end", 1),
    ("fresh-install", 1),
    ("helper-steam-wait", 7),
    ("two-games-at-once", 4),
    ("launch-verified-relaunch", 3),
    ("stop-mid-session", 6),
    ("deadline-fired", 5),
    ("bottle-reuse", 1),
    ("bottle-remove-sibling-untouched", 7),
    ("builtin-engine-selection", 10),
    ("bottled-relaunch", 2),
    ("bottled-setup-reuse", 2),
    ("bottled-stop", 3),
    ("bridge-known-fix", 4),
    ("drm-mode-launch", 1),
    ("overlay-launch", 61),
    ("overlay-exit-notice", 27),
];

/// One problem per floored tag the census holds too few cases of. A tag the census does not list counts as
/// none, so a census built without it fails the same way. The census is `count_tags`' over the real families,
/// never a list typed in a test.
fn tag_floor_problems(census: &BTreeMap<String, usize>) -> Vec<String> {
    TAG_FLOOR
        .iter()
        .filter_map(|(tag, min)| {
            let held = census.get(*tag).copied().unwrap_or(0);
            (held < *min).then(|| {
                let plural = if held == 1 { "case" } else { "cases" };
                format!("gate tag `{tag}` holds {held} {plural}, the floor is {min}")
            })
        })
        .collect()
}

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_ROOT)
}

/// Every family directory under `root`, sorted. A directory without a `MANIFEST.json` is an error.
fn family_dirs(root: &Path) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(root).map_err(|e| format!("cannot list {}: {e}", root.display()))? {
        let entry = entry.map_err(|e| format!("cannot list {}: {e}", root.display()))?;
        if !entry.path().is_dir() {
            continue;
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "a family directory name is not UTF-8".to_string())?;
        if !entry.path().join("MANIFEST.json").is_file() {
            return Err(format!("golden family `{name}` has no MANIFEST.json"));
        }
        names.push(name);
    }
    names.sort();
    Ok(names)
}

/// `Ok` when the directories on disk are exactly the families named; otherwise the ones each side lacks.
fn check_families(on_disk: &[String], named: &[&str]) -> Result<(), String> {
    let missing_from_list: Vec<&String> = on_disk
        .iter()
        .filter(|dir| !named.contains(&dir.as_str()))
        .collect();
    let missing_on_disk: Vec<&&str> = named
        .iter()
        .filter(|family| !on_disk.iter().any(|dir| dir == **family))
        .collect();
    if missing_from_list.is_empty() && missing_on_disk.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "FAMILIES does not match the golden directories: on disk but not named {missing_from_list:?}, named but not on disk {missing_on_disk:?}"
        ))
    }
}

/// The tags of the `GATE_TAGS` literal in the oracle harness text, in order. An absent or unterminated
/// literal, or an empty one, is an error: a vocabulary that parsed to nothing would admit nothing and the
/// check would fail for the wrong reason.
fn parse_gate_tags(text: &str) -> Result<Vec<String>, String> {
    let start = text
        .find("export const GATE_TAGS = [")
        .ok_or_else(|| "GATE_TAGS is not declared in the harness".to_string())?;
    let body = &text[start..];
    let end = body
        .find("] as const")
        .ok_or_else(|| "GATE_TAGS does not end with `] as const`".to_string())?;
    let tags: Vec<String> = body[..end]
        .split('\'')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect();
    if tags.is_empty() {
        return Err("GATE_TAGS parsed empty".to_string());
    }
    Ok(tags)
}

/// The `GATE_TAGS` of the TypeScript oracle harness.
fn vocabulary() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../src/backend/testUtils/steamBridgeOracle/harness.ts");
    let text = fs::read_to_string(&path).expect("the TypeScript oracle harness is readable");
    parse_gate_tags(&text).unwrap_or_else(|e| panic!("{e}"))
}

/// Per-tag case counts across `families` under `root`. A tag outside `vocabulary` is an error.
fn count_tags(
    root: &Path,
    families: &[String],
    vocabulary: &[String],
) -> Result<BTreeMap<String, usize>, String> {
    let mut counts: BTreeMap<String, usize> = vocabulary.iter().map(|t| (t.clone(), 0)).collect();
    for family in families {
        let (cases, _) = load_family_in(root, family)?;
        for case in &cases {
            let tag = case.tag();
            match counts.get_mut(tag) {
                Some(n) => *n += 1,
                None => {
                    return Err(format!(
                        "golden `{family}/{}`: tag `{tag}` is outside the shared vocabulary",
                        case.id
                    ))
                }
            }
        }
    }
    Ok(counts)
}

#[test]
fn every_family_directory_is_named_has_a_manifest_and_carries_known_tags() {
    let root = golden_root();
    let families = family_dirs(&root).unwrap_or_else(|e| panic!("{e}"));
    check_families(&families, &FAMILIES).unwrap_or_else(|e| panic!("{e}"));
    let counts = count_tags(&root, &families, &vocabulary()).unwrap_or_else(|e| panic!("{e}"));
    for (tag, n) in &counts {
        print_line(&format!("gate tag {tag}: {n}"));
    }
    let total: usize = counts.values().sum();
    assert!(total > 0, "the families hold cases");
}

#[test]
fn the_real_tag_census_meets_every_floor() {
    let root = golden_root();
    let families = family_dirs(&root).unwrap_or_else(|e| panic!("{e}"));
    let vocabulary = vocabulary();
    for (tag, _) in TAG_FLOOR {
        assert!(
            vocabulary.iter().any(|t| t == tag),
            "the floor names `{tag}`, which is not in the vocabulary {vocabulary:?}"
        );
    }
    let census = count_tags(&root, &families, &vocabulary).unwrap_or_else(|e| panic!("{e}"));
    let problems = tag_floor_problems(&census);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_vocabulary_is_the_typescript_oracles_gate_tags() {
    let tags = vocabulary();
    assert!(tags.iter().any(|t| t == "none"), "{tags:?}");
    for tag in [
        "verified-reinstall",
        "fresh-install",
        "verify-clean-repaired",
        "stop-mid-install",
        "ceg-dead-end",
    ] {
        assert!(tags.iter().any(|t| t == tag), "{tag} is not in {tags:?}");
    }
}

/// The closed gate-tag vocabulary: every tag a recorded case may carry, `none` last.
const GATE_TAGS: &[&str] = &[];

#[test]
fn the_vocabulary_is_closed_and_every_tag_has_a_case() {
    let tags = vocabulary();
    assert_eq!(
        tags, GATE_TAGS,
        "the vocabulary is the GATE_TAGS literal, in order"
    );
    let mut unique = tags.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), tags.len(), "a tag is listed twice: {tags:?}");
    let root = golden_root();
    let families = family_dirs(&root).unwrap_or_else(|e| panic!("{e}"));
    let census = count_tags(&root, &families, &tags).unwrap_or_else(|e| panic!("{e}"));
    for tag in GATE_TAGS {
        assert!(census[*tag] > 0, "gate tag `{tag}` has no recorded case");
    }
}

// ---- The guards prove each check can fail (82 D-05) ----

fn write_family(root: &Path, family: &str, tags: &[&str]) {
    let dir = root.join(family);
    fs::create_dir_all(&dir).expect("family dir");
    for (i, tag) in tags.iter().enumerate() {
        let id = format!("{family}--case-{i}");
        let case = serde_json::json!({
            "family": family, "case": id, "tag": tag, "platform": "darwin",
            "seed": { "config": null, "library": null, "stores": {}, "files": {} },
            "steps": [],
        });
        fs::write(dir.join(format!("{id}.json")), case.to_string()).expect("case");
    }
    fs::write(
        dir.join("MANIFEST.json"),
        serde_json::json!({ "count": tags.len(), "floor": tags.len() }).to_string(),
    )
    .expect("manifest");
}

#[test]
fn a_family_directory_without_a_manifest_fails() {
    let root = tempfile::tempdir().expect("temp root");
    write_family(root.path(), "fam_a", &["none"]);
    fs::create_dir_all(root.path().join("fam_b")).expect("bare dir");
    let err = family_dirs(root.path()).expect_err("a bare family directory");
    assert!(err.contains("`fam_b` has no MANIFEST.json"), "{err}");
}

#[test]
fn a_family_list_that_does_not_name_every_directory_fails() {
    let root = tempfile::tempdir().expect("temp root");
    write_family(root.path(), "fam_a", &["none"]);
    write_family(root.path(), "fam_b", &["none"]);
    let on_disk = family_dirs(root.path()).expect("two families");
    check_families(&on_disk, &["fam_a", "fam_b"]).expect("exactly the directories");
    let err = check_families(&on_disk, &["fam_a"]).expect_err("fam_b is not named");
    assert!(err.contains("on disk but not named [\"fam_b\"]"), "{err}");
    let err = check_families(&on_disk, &["fam_a", "fam_b", "fam_c"]).expect_err("fam_c is absent");
    assert!(err.contains("named but not on disk [\"fam_c\"]"), "{err}");
}

#[test]
fn a_tag_outside_the_vocabulary_fails() {
    let root = tempfile::tempdir().expect("temp root");
    write_family(root.path(), "fam", &["none", "ceg-dead-en"]);
    let families = family_dirs(root.path()).expect("one family");
    let err = count_tags(root.path(), &families, &vocabulary()).expect_err("an unknown tag");
    assert!(err.contains("`ceg-dead-en`"), "{err}");
}

#[test]
fn tags_are_counted_per_tag_across_families() {
    let root = tempfile::tempdir().expect("temp root");
    write_family(root.path(), "fam_a", &["none", "ceg-dead-end"]);
    write_family(root.path(), "fam_b", &["ceg-dead-end", "fresh-install"]);
    let families = family_dirs(root.path()).expect("two families");
    let counts = count_tags(root.path(), &families, &vocabulary()).expect("known tags");
    assert_eq!(counts["ceg-dead-end"], 2);
    assert_eq!(counts["none"], 1);
    assert_eq!(counts["fresh-install"], 1);
    assert_eq!(counts["stop-mid-install"], 0);
}

#[test]
fn a_vocabulary_that_is_absent_unterminated_or_empty_fails() {
    assert!(parse_gate_tags("nothing here")
        .expect_err("absent")
        .contains("not declared"));
    assert!(parse_gate_tags("export const GATE_TAGS = ['a', 'b'")
        .expect_err("unterminated")
        .contains("does not end"));
    assert!(parse_gate_tags("export const GATE_TAGS = [\n] as const")
        .expect_err("empty")
        .contains("parsed empty"));
    assert_eq!(
        parse_gate_tags("export const GATE_TAGS = [\n  'a',\n  'none'\n] as const")
            .expect("two tags"),
        vec!["a".to_string(), "none".to_string()]
    );
}

#[test]
fn an_empty_root_has_no_families_and_a_family_list_that_names_some_fails() {
    let root = tempfile::tempdir().expect("temp root");
    let families = family_dirs(root.path()).expect("no families");
    assert!(families.is_empty());
    assert!(check_families(&families, &FAMILIES).is_err());
}

/// A census as `count_tags` would build it, with `counts` overriding the given tags and every other floored tag
/// at its floor.
fn census_at_floor_with(counts: &[(&str, Option<usize>)]) -> BTreeMap<String, usize> {
    let mut census: BTreeMap<String, usize> = TAG_FLOOR
        .iter()
        .map(|(tag, min)| (tag.to_string(), *min))
        .collect();
    census.insert("none".to_string(), 390);
    for (tag, count) in counts {
        match count {
            Some(n) => census.insert(tag.to_string(), *n),
            None => census.remove(*tag),
        };
    }
    census
}

#[test]
fn a_census_at_the_floor_has_no_problem() {
    assert_eq!(
        tag_floor_problems(&census_at_floor_with(&[])),
        Vec::<String>::new()
    );
}

#[test]
fn a_census_missing_a_required_tag_fails_naming_it() {
    let problems = tag_floor_problems(&census_at_floor_with(&[("ceg-dead-end", None)]));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("`ceg-dead-end`"), "{problems:?}");
    let zero = tag_floor_problems(&census_at_floor_with(&[("ceg-dead-end", Some(0))]));
    assert_eq!(zero.len(), 1, "{zero:?}");
    assert!(zero[0].contains("`ceg-dead-end`"), "{zero:?}");
}

#[test]
fn a_census_missing_a_96_tag_fails_naming_it() {
    let problems = tag_floor_problems(&census_at_floor_with(&[("deadline-fired", None)]));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("`deadline-fired`"), "{problems:?}");
    let short = tag_floor_problems(&census_at_floor_with(&[("two-games-at-once", Some(1))]));
    assert_eq!(short.len(), 1, "{short:?}");
    assert!(
        short[0].contains("`two-games-at-once`") && short[0].contains("floor is 4"),
        "{short:?}"
    );
}

#[test]
fn a_census_with_one_verify_clean_repaired_case_fails_naming_the_tag_and_the_count() {
    let problems = tag_floor_problems(&census_at_floor_with(&[("verify-clean-repaired", Some(1))]));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("`verify-clean-repaired`") && problems[0].contains("1 case"),
        "{problems:?}"
    );
    assert!(problems[0].contains("floor is 2"), "{problems:?}");
}
