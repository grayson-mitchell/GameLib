//! D-03 / D-12 (90.1-27): every 90.2 gate item 90.1 localises has goldens to replay. Items 1-4 of the 90
//! D-12 gate (`refresh-during-install`, `update-badge`, `crash-boot-reconcile`, `mac-steam-managed`) each
//! need at least [`TAG_FLOOR`] tagged cases across the 90.1 families, so a live 90.2 failure maps to a
//! recorded case. Prints `gate tag <tag>: <n>` per tag, past libtest's capture.
//!
//! Also fails when a case carries a tag outside the shared vocabulary (the TypeScript oracle's
//! `GATE_TAGS`, read from its source so the two cannot drift), and when a family directory exists without
//! a `MANIFEST.json` (a family nothing would ever replay). The 82 D-05 guards prove each check can fail.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use common::{load_family_in, print_line, GOLDEN_ROOT};

/// The gate items 90.1 localises (90 D-12 items 1-4).
const GATE_ITEMS: [&str; 4] = [
    "refresh-during-install",
    "update-badge",
    "crash-boot-reconcile",
    "mac-steam-managed",
];

/// The fewest tagged cases a gate item may have across the families.
const TAG_FLOOR: usize = 5;

/// The shared vocabulary, in the TypeScript oracle's order. `sign-in` and `redeem-errors` are Phase 90's
/// items, kept for vocabulary parity; `none` is a case that localises no gate item.
const VOCABULARY: [&str; 7] = [
    "sign-in",
    "redeem-errors",
    "refresh-during-install",
    "update-badge",
    "crash-boot-reconcile",
    "mac-steam-managed",
    "none",
];

/// The families, measured at 90.1-27 (sixteen) and 96.3-10 (`uninstall_bottle`). A family added later must be named here too.
const FAMILIES: [&str; 17] = [
    "bridge_job",
    "errors",
    "helper",
    "install_flow",
    "install_job",
    "install_location",
    "plan_build",
    "plan_select",
    "progress",
    "redist",
    "resume_cancel",
    "uninstall",
    "uninstall_bottle",
    "update_detect",
    "update_estimate",
    "update_native",
    "validate",
];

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

/// Per-tag case counts across every family under `root`. A tag outside [`VOCABULARY`] is an error.
fn count_tags(root: &Path, families: &[String]) -> Result<BTreeMap<String, usize>, String> {
    let mut counts: BTreeMap<String, usize> =
        VOCABULARY.iter().map(|t| (t.to_string(), 0)).collect();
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

/// The gate items under [`TAG_FLOOR`], with their counts.
fn under_floor(counts: &BTreeMap<String, usize>) -> Vec<String> {
    GATE_ITEMS
        .iter()
        .filter_map(|tag| {
            let n = counts.get(*tag).copied().unwrap_or(0);
            (n < TAG_FLOOR).then(|| format!("{tag}: {n} < {TAG_FLOOR}"))
        })
        .collect()
}

/// The `GATE_TAGS` literal in the TypeScript oracle harness, in order.
fn ts_gate_tags() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../src/backend/testUtils/steamInstallOracle/harness.ts");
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
fn every_gate_item_has_at_least_five_tagged_cases_across_the_90_1_families() {
    let root = golden_root();
    let families = family_dirs(&root).unwrap_or_else(|e| panic!("{e}"));
    let expected: Vec<String> = FAMILIES.iter().map(|f| f.to_string()).collect();
    assert_eq!(
        families, expected,
        "the golden family directories on disk are the seventeen families"
    );
    let counts = count_tags(&root, &families).unwrap_or_else(|e| panic!("{e}"));
    for (tag, n) in &counts {
        print_line(&format!("gate tag {tag}: {n}"));
    }
    let total: usize = counts.values().sum();
    assert!(total > 0, "the families hold cases");
    let short = under_floor(&counts);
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
fn a_tag_outside_the_vocabulary_fails() {
    let root = tempfile::tempdir().expect("temp root");
    write_family(root.path(), "fam", &["none", "refresh-during-instal"]);
    let families = family_dirs(root.path()).expect("one family");
    let err = count_tags(root.path(), &families).expect_err("an unknown tag");
    assert!(err.contains("`refresh-during-instal`"), "{err}");
}

#[test]
fn a_gate_item_under_the_floor_fails_and_five_passes() {
    let root = tempfile::tempdir().expect("temp root");
    write_family(root.path(), "fam_a", &["mac-steam-managed"; 4]);
    write_family(
        root.path(),
        "fam_b",
        &[
            "refresh-during-install",
            "refresh-during-install",
            "refresh-during-install",
            "refresh-during-install",
            "refresh-during-install",
            "update-badge",
            "update-badge",
            "update-badge",
            "update-badge",
            "update-badge",
            "crash-boot-reconcile",
            "crash-boot-reconcile",
            "crash-boot-reconcile",
            "crash-boot-reconcile",
            "crash-boot-reconcile",
        ],
    );
    let families = family_dirs(root.path()).expect("two families");
    let counts = count_tags(root.path(), &families).expect("known tags");
    assert_eq!(
        under_floor(&counts),
        vec!["mac-steam-managed: 4 < 5".to_string()]
    );
    // One more mac-steam-managed case, in another family, clears the floor: counts sum across families.
    write_family(root.path(), "fam_c", &["mac-steam-managed"]);
    let families = family_dirs(root.path()).expect("three families");
    let counts = count_tags(root.path(), &families).expect("known tags");
    assert!(under_floor(&counts).is_empty());
}

#[test]
fn an_empty_root_has_no_families_and_every_gate_item_is_under_the_floor() {
    let root = tempfile::tempdir().expect("temp root");
    let families = family_dirs(root.path()).expect("no families");
    assert!(families.is_empty());
    let counts = count_tags(root.path(), &families).expect("no cases");
    assert_eq!(under_floor(&counts).len(), GATE_ITEMS.len());
}
