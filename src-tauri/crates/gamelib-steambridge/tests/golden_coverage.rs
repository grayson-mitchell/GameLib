//! The coverage family (95-05) replayed through `gamelib_steambridge::coverage`: the shim coverage check
//! with both null-object fallbacks and the bare-accessor refusal, the unservable classification, runner
//! strings, the export-set version, the arch-scoped "now covered" test, the interface-version resolution,
//! and the tables themselves (the Rust ones are held equal to the TypeScript ones the goldens recorded).
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a
//! recorded step can never be skipped. A table dump (a list the oracle recorded in the TypeScript's own
//! declaration order) is compared as a sorted set; nothing else is. The order of an object's members is
//! read from the recording's own text, since `serde_json::Value` sorts them and the order of
//! `requiredInterfaceVersions` decides the order of a coverage answer.

mod common;

use std::collections::BTreeSet;

use common::{load_family, report, Case, Step};
use gamelib_steambridge::coverage::{
    bare_accessor_family, classify_unservable_interface_versions, evaluate_shim_coverage,
    evaluate_shim_coverage_with, export_set_version, extract_steam_api_names,
    family_of_interface_version, find_runner_unserved_exports, find_unservable_interface_versions,
    is_scan_verdict_now_covered, real_sets, resolve_required_interface_versions,
    select_interface_version_pool, shim_export_set_version, uses_runtime_interface_lookup,
    CoverageInput, CoverageSets, ExportSetInputs, BARE_ACCESSOR_FAMILY, CORE_STARTUP_FAMILIES,
    SHIM_X64_NULL_OBJECT_FALLBACK,
};
use gamelib_steambridge::shim_tables::{
    ServedMode, SHIM64_EXPORTS, SHIM64_SERVED, SHIM86_EXPORTS, SHIM86_NULL_OBJECT_VERSIONS,
    SHIM86_SERVED,
};
use gamelib_steambridge::verdict::ScanArch;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it.
const COVERAGE_FLOOR: usize = 25;

/// The x64 export set, by count and the sha256 of its sorted names joined by a newline.
const X64_EXPORT_COUNT: usize = 1157;

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap_or_else(|| panic!("not a list: {v}"))
        .iter()
        .map(|s| {
            s.as_str()
                .unwrap_or_else(|| panic!("not a string: {s}"))
                .to_string()
        })
        .collect()
}

fn strs_or_empty(v: &Value) -> Vec<String> {
    if v.is_null() {
        Vec::new()
    } else {
        strs(v)
    }
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

fn arch(v: &Value) -> ScanArch {
    match v.as_str() {
        Some("x86") => ScanArch::X86,
        Some("x64") => ScanArch::X64,
        other => panic!("not an arch: {other:?}"),
    }
}

fn required_json(pairs: &[(String, String)]) -> Value {
    Value::Object(
        pairs
            .iter()
            .map(|(k, v)| (k.clone(), json!(v)))
            .collect::<serde_json::Map<_, _>>(),
    )
}

fn coverage_json(c: gamelib_steambridge::coverage::Coverage) -> Value {
    json!({ "missingSymbols": c.missing_symbols, "stubbedInterfaces": c.stubbed_interfaces })
}

fn mode_word(mode: ServedMode) -> &'static str {
    match mode {
        ServedMode::Wire => "wire",
        ServedMode::Stub => "stub",
    }
}

/// A served table as `[version, family, mode]` rows, sorted.
fn served_json(rows: &[(&str, &str, ServedMode)]) -> Value {
    let mut out: Vec<Vec<&str>> = rows
        .iter()
        .map(|(v, f, m)| vec![*v, *f, mode_word(*m)])
        .collect();
    out.sort();
    json!(out)
}

/// A recorded list of `[version, family, mode]` rows, sorted.
fn sorted_rows(v: &Value) -> Value {
    let mut rows: Vec<Vec<String>> = v.as_array().expect("rows").iter().map(strs).collect();
    rows.sort();
    json!(rows)
}

/// The export-set version over `inputs`, the real inputs varied the way the named recording varied them.
fn export_set_variant(name: &str) -> String {
    let real = real_sets();
    let mut x86: Vec<&str> = real.x86_exports.to_vec();
    let mut x64: Vec<&str> = real.x64_exports.to_vec();
    let mut x86_served: Vec<(&str, &str, ServedMode)> = real.x86_served.to_vec();
    let mut x64_served: Vec<(&str, &str, ServedMode)> = real.x64_served.to_vec();
    let mut flag = real.x64_null_object_fallback;
    let mut x86_null: Vec<&str> = real.x86_null_object_versions.to_vec();
    match name {
        "the real inputs" => {}
        "one symbol added to a copy of the x86 exports" => x86.push("SteamAPI_AddedForTest"),
        "one symbol added to a copy of the x64 exports" => x64.push("SteamAPI_AddedForTest"),
        "one served version added on x86" => {
            x86_served.push(("SteamUser099", "SteamUser", ServedMode::Wire))
        }
        "a served version changing mode" => {
            let row = x64_served
                .iter_mut()
                .find(|(v, _, _)| *v == "SteamNetworking005")
                .expect("SteamNetworking005 is served on x64");
            row.2 = ServedMode::Wire;
        }
        "the x64 null-object flag off" => flag = false,
        "no x86 null-object versions (the optional field absent)"
        | "an empty x86 null-object set equals the absent field" => x86_null.clear(),
        other => panic!("an export-set variant this replay does not know: {other}"),
    }
    export_set_version(&ExportSetInputs {
        x86_exports: &x86,
        x64_exports: &x64,
        x86_served: &x86_served,
        x64_served: &x64_served,
        x64_null_object_fallback: flag,
        x86_null_object_versions: &x86_null,
    })
}

/// The sets a recorded `evaluateShimCoverageWith` step ran over, named by the step.
fn with_sets(name: &str, flag: bool) -> CoverageSets<'static> {
    let mut sets = real_sets();
    sets.x64_null_object_fallback = flag;
    if name.contains("x64 null-object fallback flag") {
        sets
    } else if name == "x86 with an empty null-object version set"
        || name == "x86 with the null-object version set absent"
    {
        sets.x86_null_object_versions = &[];
        sets
    } else {
        panic!("an evaluateShimCoverageWith step this replay does not know: {name}")
    }
}

/// An object read as an ordered list of string pairs: serde_json's own `Value` sorts an object's members,
/// and the order of `requiredInterfaceVersions` decides the order of a coverage answer.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pairs(Vec<(String, String)>);

impl<'de> Deserialize<'de> for Pairs {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Pairs, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Pairs;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an object of strings")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Pairs, A::Error> {
                let mut out = Vec::new();
                while let Some((k, v)) = map.next_entry::<String, String>()? {
                    out.push((k, v));
                }
                Ok(Pairs(out))
            }
        }
        d.deserialize_map(V)
    }
}

/// The result of a step: its `required` member in order when it has one, anything else ignored.
#[derive(Deserialize)]
#[serde(untagged)]
enum OrderedResult {
    Object {
        #[serde(default)]
        required: Option<Pairs>,
    },
    Other(serde::de::IgnoredAny),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OrderedInput {
    #[serde(default)]
    required_interface_versions: Option<Pairs>,
}

#[derive(Deserialize)]
struct OrderedStep {
    input: OrderedInput,
    result: OrderedResult,
}

#[derive(Deserialize)]
struct OrderedCase {
    steps: Vec<OrderedStep>,
}

/// What the recording's own text says about member order, per step.
struct StepOrder {
    input_required: Option<Vec<(String, String)>>,
    result_required: Option<Vec<(String, String)>>,
}

fn step_orders(case: &Case) -> Vec<StepOrder> {
    let parsed: OrderedCase = serde_json::from_str(&case.text).expect("the case text parses");
    parsed
        .steps
        .into_iter()
        .map(|s| StepOrder {
            input_required: s.input.required_interface_versions.map(|p| p.0),
            result_required: match s.result {
                OrderedResult::Object { required } => required.map(|p| p.0),
                OrderedResult::Other(_) => None,
            },
        })
        .collect()
}

/// Replays one step: what the Rust answers, in the recording's JSON shape and (for a table dump) order.
fn answer(step: &Step, order: &StepOrder) -> Value {
    let input = step.input();
    let ordered_required = || {
        order
            .input_required
            .clone()
            .expect("the recorded required interface versions")
    };
    match step.op() {
        "evaluateShimCoverage" | "evaluateShimCoverageWith" => {
            let symbols = strs(&input["symbols"]);
            let req = ordered_required();
            let problems = strs(&input["versionProblems"]);
            let cov = CoverageInput {
                arch: arch(&input["arch"]),
                symbols: &symbols,
                required_interface_versions: &req,
                version_problems: &problems,
            };
            if step.op() == "evaluateShimCoverage" {
                coverage_json(evaluate_shim_coverage(&cov))
            } else {
                // The x86 steps do not carry the flag: the oracle ran them with the real one (true).
                let flag = input
                    .get("x64NullObjectFallback")
                    .map_or(SHIM_X64_NULL_OBJECT_FALLBACK, |f| {
                        f.as_bool().expect("the recorded flag")
                    });
                let sets = with_sets(input["name"].as_str().unwrap_or_default(), flag);
                coverage_json(evaluate_shim_coverage_with(&sets, &cov))
            }
        }
        "isScanVerdictNowCovered" => json!(is_scan_verdict_now_covered(
            arch(&input["arch"]),
            &strs(&input["missingSymbols"])
        )),
        "SHIM_X64_NULL_OBJECT_FALLBACK" => json!(SHIM_X64_NULL_OBJECT_FALLBACK),
        "SHIM_EXPORT_SET_VERSION" => json!(shim_export_set_version()),
        "computeExportSetVersion" => json!(export_set_variant(
            input["name"].as_str().unwrap_or_default()
        )),
        "extractSteamApiNames" => {
            // The recording spells the image as Latin-1 text: one byte per character.
            let image: Vec<u8> = input["latin1"]
                .as_str()
                .expect("latin1 text")
                .chars()
                .map(|c| u8::try_from(u32::from(c)).expect("a Latin-1 character"))
                .collect();
            json!(extract_steam_api_names(&image)
                .into_iter()
                .collect::<Vec<_>>())
        }
        "findRunnerUnservedExports" => {
            let names: BTreeSet<String> = strs(&input["runnerNames"]).into_iter().collect();
            let original: Option<BTreeSet<String>> = (!input["originalExports"].is_null())
                .then(|| strs(&input["originalExports"]).into_iter().collect());
            json!(find_runner_unserved_exports(
                arch(&input["arch"]),
                &names,
                original.as_ref()
            ))
        }
        "familyOfInterfaceVersion" => {
            json!(family_of_interface_version(
                input["version"].as_str().expect("a version")
            ))
        }
        "usesRuntimeInterfaceLookup" => {
            json!(uses_runtime_interface_lookup(&strs(&input["symbols"])))
        }
        "selectInterfaceVersionPool" => {
            let managed =
                (!input["managedVersions"].is_null()).then(|| strs(&input["managedVersions"]));
            let pool = select_interface_version_pool(
                managed.as_deref(),
                &strs(&input["dllVersions"]),
                &strs(&input["exeVersions"]),
            );
            json!({ "dllVersions": pool.dll_versions, "exeVersions": pool.exe_versions })
        }
        "resolveRequiredInterfaceVersions" => {
            let out = resolve_required_interface_versions(
                &strs(&input["importedSymbols"]),
                &strs_or_empty(&input["dllVersions"]),
                &strs_or_empty(&input["exeVersions"]),
            );
            json!({ "required": required_json(&out.required), "problems": out.problems })
        }
        "findUnservableInterfaceVersions" => json!(find_unservable_interface_versions(
            arch(&input["arch"]),
            &strs(&input["symbols"]),
            &ordered_required(),
        )),
        "classifyUnservableInterfaceVersions" => {
            let out = classify_unservable_interface_versions(
                arch(&input["arch"]),
                &strs(&input["symbols"]),
                &ordered_required(),
            );
            json!({ "blocking": out.blocking, "nonCore": out.non_core })
        }
        // ---- the tables themselves ----
        "BARE_ACCESSOR_FAMILY" => {
            let mut rows: Vec<Vec<&str>> = BARE_ACCESSOR_FAMILY
                .iter()
                .map(|(k, v)| vec![*k, *v])
                .collect();
            rows.sort();
            json!(rows)
        }
        "CORE_STARTUP_FAMILIES" => json!(sorted(
            CORE_STARTUP_FAMILIES
                .iter()
                .map(|s| s.to_string())
                .collect()
        )),
        "shimServedInterfaceVersions" => served_json(SHIM86_SERVED),
        "shim64ServedInterfaceVersions" => served_json(SHIM64_SERVED),
        "SHIM86_NULL_OBJECT_VERSIONS" => json!(sorted(
            SHIM86_NULL_OBJECT_VERSIONS
                .iter()
                .map(|s| s.to_string())
                .collect()
        )),
        "SHIM_EXPORTED_SYMBOLS" => json!(sorted(
            SHIM86_EXPORTS.iter().map(|s| s.to_string()).collect()
        )),
        "SHIM64_EXPORTED_SYMBOLS" => {
            let mut names: Vec<&str> = SHIM64_EXPORTS.to_vec();
            names.sort_unstable();
            let digest = Sha256::digest(names.join("\n").as_bytes());
            let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            json!({ "count": names.len(), "sha256": hex })
        }
        other => panic!("a coverage op this replay does not know: {other}"),
    }
}

/// What the recording holds for a step, normalised the way [`answer`] is (a table dump sorted).
fn recorded(step: &Step) -> Value {
    match step.op() {
        "BARE_ACCESSOR_FAMILY" => {
            let mut rows: Vec<Vec<String>> = step
                .result()
                .as_array()
                .expect("rows")
                .iter()
                .map(strs)
                .collect();
            rows.sort();
            json!(rows)
        }
        "CORE_STARTUP_FAMILIES" | "SHIM86_NULL_OBJECT_VERSIONS" | "SHIM_EXPORTED_SYMBOLS" => {
            json!(sorted(strs(step.result())))
        }
        "shimServedInterfaceVersions" | "shim64ServedInterfaceVersions" => {
            sorted_rows(step.result())
        }
        _ => step.result().clone(),
    }
}

fn replay(case: &Case) -> Vec<String> {
    let mut problems = Vec::new();
    let steps = case.steps();
    let orders = step_orders(case);
    assert_eq!(orders.len(), steps.len(), "{}: the steps", case.id);
    if steps.is_empty() {
        problems.push(format!("{}: no steps", case.id));
    }
    for (i, step) in steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.id, step.op());
        // The coverage family is pure: nothing is called, sent, opened or written.
        if !(step.rust().is_empty()
            && step.emits().is_empty()
            && step.bus().is_empty()
            && step.opens().is_empty()
            && step.spawns().is_empty()
            && step.files_created().is_empty()
            && step.files_removed().is_empty())
        {
            problems.push(format!("{at}: a pure step records an effect"));
        }
        let got = answer(step, &orders[i]);
        if step.op() == "resolveRequiredInterfaceVersions" {
            // The `required` object's member order is the order the families were met.
            let out = resolve_required_interface_versions(
                &strs(&step.input()["importedSymbols"]),
                &strs_or_empty(&step.input()["dllVersions"]),
                &strs_or_empty(&step.input()["exeVersions"]),
            );
            if orders[i].result_required.as_ref() != Some(&out.required) {
                problems.push(format!(
                    "{at}: required recorded in the order {:?}, the Rust answered {:?}",
                    orders[i].result_required, out.required
                ));
            }
        }
        let want = recorded(step);
        if got != want {
            let limit = |v: &Value| {
                let text = v.to_string();
                if text.len() > 600 {
                    format!("{}...", &text[..600])
                } else {
                    text
                }
            };
            problems.push(format!(
                "{at}: recorded {}, the Rust answered {}",
                limit(&want),
                limit(&got)
            ));
        }
    }
    problems
}

#[test]
fn every_coverage_case_replays_through_the_rust_coverage_module() {
    let (cases, manifest) = load_family("coverage").expect("the coverage family loads");
    assert!(
        manifest.floor >= COVERAGE_FLOOR && cases.len() >= COVERAGE_FLOOR,
        "the coverage family is {} cases, floor {}; this test carries its own floor {COVERAGE_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut problems = Vec::new();
    for case in &cases {
        problems.extend(replay(case));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    report("coverage", cases.len(), COVERAGE_FLOOR);
}

#[test]
fn the_export_set_version_equals_the_recorded_typescript_value() {
    // The sha256 composition is the TypeScript's: the real inputs hash to the value the oracle recorded.
    let (cases, _) = load_family("coverage").expect("the coverage family loads");
    let case = cases
        .iter()
        .find(|c| c.id == "coverage--export-set-version")
        .expect("the export-set version case");
    let steps = case.steps();
    let first = steps.first().expect("a step");
    assert_eq!(first.op(), "SHIM_EXPORT_SET_VERSION");
    let want = first.result().as_str().expect("a hash");
    assert_eq!(want.len(), 12);
    assert_eq!(shim_export_set_version(), want);
    assert_eq!(export_set_variant("the real inputs"), want);
    // Every variant differs from the real one except the two that are the same input.
    let variants = [
        "one symbol added to a copy of the x86 exports",
        "one symbol added to a copy of the x64 exports",
        "one served version added on x86",
        "a served version changing mode",
        "the x64 null-object flag off",
        "no x86 null-object versions (the optional field absent)",
    ];
    let mut seen = BTreeSet::from([want.to_string()]);
    for name in variants {
        assert!(
            seen.insert(export_set_variant(name)),
            "{name} hashed like another input"
        );
    }
    assert_eq!(
        export_set_variant("an empty x86 null-object set equals the absent field"),
        export_set_variant("no x86 null-object versions (the optional field absent)")
    );
}

#[test]
fn the_x64_export_set_has_the_recorded_size() {
    assert_eq!(SHIM64_EXPORTS.len(), X64_EXPORT_COUNT);
}

#[test]
fn a_bare_accessor_resolves_to_its_family_and_nothing_else_does() {
    assert_eq!(
        bare_accessor_family("SteamMatchmaking"),
        Some("SteamMatchMaking")
    );
    assert_eq!(bare_accessor_family("SteamUser"), Some("SteamUser"));
    assert_eq!(bare_accessor_family("steamuser"), None);
    assert_eq!(bare_accessor_family("toString"), None);
    assert_eq!(bare_accessor_family(""), None);
}

#[test]
fn a_replay_that_disagrees_with_the_recording_fails() {
    // The guard that proves the comparison can fail: a recorded step whose answer is wrong is reported.
    let case = planted(
        "usesRuntimeInterfaceLookup",
        r#"{"symbols":["SteamClient"]}"#,
        "false",
    );
    let problems = replay(&case);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("recorded false, the Rust answered true"),
        "{problems:?}"
    );
}

#[test]
fn the_order_of_the_required_versions_decides_the_order_of_the_answer() {
    // Two unserved versions: the answer lists them in the order the input object held them, which the
    // member-sorting `Value` would lose. Reversed input, reversed answer.
    let run = |first: &str, second: &str, answer: [&str; 2]| {
        let input = format!(
            r#"{{"name":"order","arch":"x86","symbols":[],
                "requiredInterfaceVersions":{{"{first}":"{first}099","{second}":"{second}099"}},
                "versionProblems":[]}}"#
        );
        let result = json!({ "missingSymbols": answer, "stubbedInterfaces": [] }).to_string();
        replay(&planted("evaluateShimCoverage", &input, &result))
    };
    assert!(run(
        "SteamUser",
        "SteamFriends",
        ["SteamUser099", "SteamFriends099"]
    )
    .is_empty());
    assert!(run(
        "SteamFriends",
        "SteamUser",
        ["SteamFriends099", "SteamUser099"]
    )
    .is_empty());
    assert_eq!(
        run(
            "SteamUser",
            "SteamFriends",
            ["SteamFriends099", "SteamUser099"]
        )
        .len(),
        1
    );
}

/// A one-step case written the way the oracle writes one, for the guards. Built from text so `input` keeps
/// its member order (a `Value` would sort it), which the order test needs.
fn planted(op: &str, input: &str, result: &str) -> Case {
    let text = format!(
        r#"{{"family":"coverage","case":"planted","tag":"none","platform":"darwin",
        "seed":{{"config":null,"library":null,"stores":{{}},"files":{{}}}},
        "steps":[{{"op":"{op}","input":{input},"result":{result},
        "rust":[],"emits":[],"bus":[],"opens":[],"spawns":[],
        "files":{{"created":[],"removed":[]}},"atMs":0}}]}}"#
    );
    Case {
        id: "planted".to_string(),
        value: serde_json::from_str(&text).expect("a planted case is JSON"),
        text,
    }
}

#[test]
#[should_panic(expected = "a coverage op this replay does not know")]
fn an_op_the_replay_does_not_know_fails_rather_than_skips() {
    let _ = replay(&planted("someNewOracleOp", "{}", "null"));
}
