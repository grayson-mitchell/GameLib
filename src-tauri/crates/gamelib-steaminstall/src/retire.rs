//! Depot retirement (90.1-09): the Rust port of `steam/depotRust/retire.ts` (WR-01).
//!
//! Which installed depots an update may delete. A depot is retired only when the new build's full
//! branch depot list (base and DLC apps, no ownership, OS or language filter) no longer names it.
//! Anything selected, skipped, still listed, or undecidable is kept, except a depot of an opt-in DLC the
//! user switched off (quick 261122-rgi, D-02), which goes even though it is still on the branch.
//!
//! Pure: no I/O and no log line.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// Why an installed depot is kept (`KeptReason`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeptReason {
    Selected,
    Skipped,
    StillOnBranch,
    ListIncomplete,
    DlcNotFetched,
}

/// A depot the update deletes, keyed under `owner_app_id`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetiredDepot {
    pub depot_id: String,
    pub gid: String,
    pub owner_app_id: String,
}

/// A depot the update keeps, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptDepot {
    pub depot_id: String,
    pub reason: KeptReason,
}

/// `RetireDecision`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetireDecision {
    pub retire: Vec<RetiredDepot>,
    pub kept: Vec<KeptDepot>,
}

/// A selected depot of the new plan; only its id matters here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefDepot {
    pub depot_id: String,
}

/// The slice of the plan result (`DepotRefsResult`) the decision reads.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetireRefs {
    #[serde(default)]
    pub depots: Vec<RefDepot>,
    /// Depot ids Steam refused with EResult 40.
    #[serde(default)]
    pub skipped_depots: Vec<String>,
    #[serde(default)]
    pub branch_depot_ids: Vec<String>,
    #[serde(default)]
    pub fetched_dlc_app_ids: Vec<String>,
    /// Anything but `true` keeps every unselected depot (`!== true`).
    #[serde(default)]
    pub branch_depot_list_complete: bool,
}

/// A switched-off opt-in DLC depot and the app it is keyed under.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisabledOptInDepot {
    pub depot_id: String,
    pub owner_app_id: String,
}

/// The arguments of `decideRetirement`. The two TypeScript `Map`s are `[key, value]` pairs in their
/// insertion order; a repeated key takes its last value, as `new Map(pairs)` does.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetireArgs {
    pub app_id: String,
    /// Installed depot id -> its manifest gid, in ACF order.
    pub old_gid_by_depot: Vec<(String, String)>,
    pub refs: RetireRefs,
    /// Installed depot id -> the ACF `dlcappid` it records.
    #[serde(default)]
    pub acf_dlc_owner: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled_opt_in_depots: Option<Vec<DisabledOptInDepot>>,
}

/// `new Map(pairs)`'s entries in first-insertion order, each with its last value.
fn map_entries(pairs: &[(String, String)]) -> Vec<(&str, &str)> {
    let mut order: Vec<&str> = Vec::new();
    let mut last: HashMap<&str, &str> = HashMap::new();
    for (key, value) in pairs {
        if last.insert(key, value).is_none() {
            order.push(key);
        }
    }
    order.into_iter().map(|key| (key, last[key])).collect()
}

/// `decideRetirement`: for each installed depot, in order, keep it or retire it.
pub fn decide_retirement(args: &RetireArgs) -> RetireDecision {
    let refs = &args.refs;
    // The owner is the listed one, not the ACF `dlcappid`: Steam keys such a depot under the base app
    // (261120-tbr).
    let disabled: HashMap<&str, &str> = args
        .disabled_opt_in_depots
        .iter()
        .flatten()
        .map(|d| (d.depot_id.as_str(), d.owner_app_id.as_str()))
        .collect();
    let selected: HashSet<&str> = refs.depots.iter().map(|d| d.depot_id.as_str()).collect();
    let skipped: HashSet<&str> = refs.skipped_depots.iter().map(String::as_str).collect();
    let on_branch: HashSet<&str> = refs.branch_depot_ids.iter().map(String::as_str).collect();
    let fetched: HashSet<&str> = refs
        .fetched_dlc_app_ids
        .iter()
        .map(String::as_str)
        .collect();
    let acf_dlc_owner: HashMap<&str, &str> = args
        .acf_dlc_owner
        .iter()
        .map(|(depot, dlc)| (depot.as_str(), dlc.as_str()))
        .collect();

    let mut out = RetireDecision::default();
    for (depot_id, gid) in map_entries(&args.old_gid_by_depot) {
        let decision: Result<&str, KeptReason> = if selected.contains(depot_id) {
            Err(KeptReason::Selected)
        } else if let Some(owner) = disabled.get(depot_id) {
            Ok(owner)
        } else if skipped.contains(depot_id) {
            Err(KeptReason::Skipped)
        } else if !refs.branch_depot_list_complete {
            Err(KeptReason::ListIncomplete)
        } else if on_branch.contains(depot_id) {
            Err(KeptReason::StillOnBranch)
        } else {
            match acf_dlc_owner.get(depot_id) {
                Some(dlc) if !fetched.contains(dlc) => Err(KeptReason::DlcNotFetched),
                Some(dlc) => Ok(dlc),
                None => Ok(args.app_id.as_str()),
            }
        };
        match decision {
            Ok(owner) => out.retire.push(RetiredDepot {
                depot_id: depot_id.to_string(),
                gid: gid.to_string(),
                owner_app_id: owner.to_string(),
            }),
            Err(reason) => out.kept.push(KeptDepot {
                depot_id: depot_id.to_string(),
                reason,
            }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_map_key_keeps_its_first_position_and_last_value() {
        let pairs = vec![
            ("2".to_string(), "a".to_string()),
            ("1".to_string(), "b".to_string()),
            ("2".to_string(), "c".to_string()),
        ];
        assert_eq!(map_entries(&pairs), [("2", "c"), ("1", "b")]);
    }
}
