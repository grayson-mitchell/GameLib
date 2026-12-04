//! D-03 / D-12 (90.2-05): every recorded case carries one word of the shared gate-tag vocabulary and an id
//! under its own family. Walks every family directory present under [`GOLDEN_ROOT`] (the 90.2 families are
//! recorded by plans that run beside this one, so the set is read from disk, never listed) and fails on a
//! tag outside the vocabulary, a case id not under its family's prefix ([`case_prefix`]), or a family
//! directory without a `MANIFEST.json`. Prints `gate tag <tag>: <n>` per tag, past libtest's capture.
//!
//! The vocabulary is the TypeScript oracle's `GATE_TAGS`, read from its source so the two cannot drift.
//! The 82 D-05 guards prove each check can fail.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::{golden_root, print_line, try_load_family_in};

/// The gate items whose tagged cases this crate must hold at least [`TAG_FLOOR`] of, counted across
/// every family directory (90.2-13), so a live 90.2 failure on either maps to a recorded case.
const GATE_ITEMS: [&str; 2] = ["refresh-during-install", "mac-steam-managed"];

/// The fewest tagged cases a gate item may have across the families.
const TAG_FLOOR: usize = 5;

/// The shared vocabulary, in the TypeScript oracle's order (the 90 and 90.1 seven words). `sign-in` and
/// `redeem-errors` are Phase 90's items, kept for parity; `none` is a case that localises no gate item.
const VOCABULARY: [&str; 7] = [
    "sign-in",
    "redeem-errors",
    "refresh-during-install",
    "update-badge",
    "crash-boot-reconcile",
    "mac-steam-managed",
    "none",
];

/// The oracle harness that declares `GATE_TAGS` for every Phase 90.2 recording.
const TS_HARNESS: &str = "../../../src/backend/testUtils/steamLaunchOracle/harness.ts";

/// The id prefix of a family's cases: `<family>--`, except the three families the oracle records under a
/// short prefix (90.2-02 `watch--`, 90.2-03 `dl--`, 90.2-18 `update--`).
fn case_prefix(family: &str) -> String {
    let short = match family {
        "launch_watch" => "watch",
        "direct_launch" => "dl",
        "update_route" => "update",
        other => other,
    };
    format!("{short}--")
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

/// Per-tag case counts across every family under `root`. A tag outside [`VOCABULARY`], or a case id not
/// under its family, is an error.
fn count_tags(root: &Path, families: &[String]) -> Result<BTreeMap<String, usize>, String> {
    let mut counts: BTreeMap<String, usize> =
        VOCABULARY.iter().map(|t| (t.to_string(), 0)).collect();
    for family in families {
        let (cases, _) = try_load_family_in(root, family)?;
        for case in &cases {
            let prefix = case_prefix(family);
            if !case.case.starts_with(&prefix) {
                return Err(format!(
                    "golden `{family}/{}`: the case id is not prefixed `{prefix}`",
                    case.case
                ));
            }
            match counts.get_mut(case.tag.as_str()) {
                Some(n) => *n += 1,
                None => {
                    return Err(format!(
                        "golden `{family}/{}`: tag `{}` is outside the shared vocabulary",
                        case.case, case.tag
                    ))
                }
            }
        }
    }
    Ok(counts)
}

/// The `items` under [`TAG_FLOOR`], with their counts.
fn under_floor(items: &[&str], counts: &BTreeMap<String, usize>) -> Vec<String> {
    items
        .iter()
        .filter_map(|tag| {
            let n = counts.get(*tag).copied().unwrap_or(0);
            (n < TAG_FLOOR).then(|| format!("{tag}: {n} < {TAG_FLOOR}"))
        })
        .collect()
}

/// The `GATE_TAGS` literal in the TypeScript oracle harness, in order.
fn ts_gate_tags() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(TS_HARNESS);
    let text = fs::read_to_string(&path).expect("the TypeScript oracle harness is readable");
    let start = text
        .find("export const GATE_TAGS = [")
        .expect("GATE_TAGS is declared in the harness");
    let body = &text[start..];
    let end = body
        .find("] as const")
        .expect("GATE_TAGS ends with `] as const`");
    body[..end]
        .split('\'')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

#[test]
fn every_recorded_case_carries_a_vocabulary_tag_and_an_id_under_its_family() {
    let root = golden_root();
    let families = family_dirs(&root).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        families.iter().any(|f| f == "route"),
        "the families on disk include route: {families:?}"
    );
    let counts = count_tags(&root, &families).unwrap_or_else(|e| panic!("{e}"));
    for (tag, n) in &counts {
        print_line(&format!("gate tag {tag}: {n}"));
    }
    let total: usize = counts.values().sum();
    assert!(total > 0, "the families hold cases");
    let short = under_floor(&GATE_ITEMS, &counts);
    assert!(
        short.is_empty(),
        "gate items under the tag floor: {short:?}"
    );
}

#[test]
fn the_vocabulary_is_the_typescript_oracles_gate_tags() {
    let ts = ts_gate_tags();
    let rust: Vec<String> = VOCABULARY.iter().map(|t| t.to_string()).collect();
    assert_eq!(ts, rust);
    for item in GATE_ITEMS {
        assert!(VOCABULARY.contains(&item));
    }
}

// ---- The guards prove each check can fail (82 D-05) ----

fn write_family(root: &Path, family: &str, cases: &[(&str, &str)]) {
    let dir = root.join(family);
    fs::create_dir_all(&dir).expect("family dir");
    for (id, tag) in cases {
        let case = serde_json::json!({
            "family": family, "case": id, "tag": tag, "platform": "darwin",
            "seed": { "config": {}, "library": null, "stores": {}, "files": {}, "metadata": {}, "bridge": {} },
            "steps": [],
        });
        fs::write(dir.join(format!("{id}.json")), case.to_string()).expect("case");
    }
    fs::write(
        dir.join("MANIFEST.json"),
        serde_json::json!({ "count": cases.len(), "floor": cases.len() }).to_string(),
    )
    .expect("manifest");
}

#[test]
fn a_family_directory_without_a_manifest_fails() {
    let root = tempfile::tempdir().expect("temp root");
    write_family(root.path(), "fam_a", &[("fam_a--one", "none")]);
    fs::create_dir_all(root.path().join("fam_b")).expect("bare dir");
    let err = family_dirs(root.path()).expect_err("a bare family directory");
    assert!(err.contains("`fam_b` has no MANIFEST.json"), "{err}");
}

#[test]
fn a_tag_outside_the_vocabulary_fails() {
    let root = tempfile::tempdir().expect("temp root");
    write_family(
        root.path(),
        "fam",
        &[("fam--a", "none"), ("fam--b", "mac-steam-manage")],
    );
    let families = family_dirs(root.path()).expect("one family");
    let err = count_tags(root.path(), &families).expect_err("an unknown tag");
    assert!(err.contains("`mac-steam-manage`"), "{err}");
}

#[test]
fn a_case_id_outside_its_family_fails() {
    let root = tempfile::tempdir().expect("temp root");
    write_family(
        root.path(),
        "fam",
        &[("fam--a", "none"), ("other--b", "none")],
    );
    let families = family_dirs(root.path()).expect("one family");
    let err = count_tags(root.path(), &families).expect_err("a foreign id");
    assert!(err.contains("not prefixed `fam--`"), "{err}");

    // The short prefixes are per family: a `dl--` case outside direct_launch is still foreign.
    assert_eq!(case_prefix("direct_launch"), "dl--");
    assert_eq!(case_prefix("launch_watch"), "watch--");
    assert_eq!(case_prefix("update_route"), "update--");
    let root = tempfile::tempdir().expect("temp root");
    write_family(root.path(), "route", &[("dl--a", "none")]);
    let err = count_tags(root.path(), &["route".to_string()]).expect_err("a dl id in route");
    assert!(err.contains("not prefixed `route--`"), "{err}");
    // An `update--` case outside update_route is foreign too.
    write_family(root.path(), "stop", &[("update--a", "none")]);
    let err = count_tags(root.path(), &["stop".to_string()]).expect_err("an update id in stop");
    assert!(err.contains("not prefixed `stop--`"), "{err}");
}

#[test]
fn a_gate_item_under_the_floor_fails_and_five_across_families_pass() {
    let items = ["refresh-during-install", "mac-steam-managed"];
    let root = tempfile::tempdir().expect("temp root");
    let four: Vec<(String, &str)> = (0..4)
        .map(|i| (format!("fam_a--m{i}"), "mac-steam-managed"))
        .chain((0..5).map(|i| (format!("fam_a--r{i}"), "refresh-during-install")))
        .collect();
    let four: Vec<(&str, &str)> = four.iter().map(|(id, t)| (id.as_str(), *t)).collect();
    write_family(root.path(), "fam_a", &four);
    let families = family_dirs(root.path()).expect("one family");
    let counts = count_tags(root.path(), &families).expect("known tags");
    assert_eq!(
        under_floor(&items, &counts),
        vec!["mac-steam-managed: 4 < 5".to_string()]
    );
    // One more mac-steam-managed case, in another family, clears the floor: counts sum across families.
    write_family(root.path(), "fam_b", &[("fam_b--m", "mac-steam-managed")]);
    let families = family_dirs(root.path()).expect("two families");
    let counts = count_tags(root.path(), &families).expect("known tags");
    assert!(under_floor(&items, &counts).is_empty());
}

#[test]
fn an_empty_root_has_no_families_and_every_item_is_under_the_floor() {
    let root = tempfile::tempdir().expect("temp root");
    let families = family_dirs(root.path()).expect("no families");
    assert!(families.is_empty());
    let counts = count_tags(root.path(), &families).expect("no cases");
    let items = ["refresh-during-install", "mac-steam-managed"];
    assert_eq!(under_floor(&items, &counts).len(), items.len());
}
