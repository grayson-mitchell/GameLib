//! The depot job run (90.1-12): the Rust port of `depotRust/jobBuilder.ts` (`toRustHosts`,
//! `orderRefsForCollisions`, `toRustDepotRefs`, `buildDepotJob`).
//!
//! Secret hygiene (T-28-04, T-73-51): a job carries depot keys, so nothing here logs a job, a depot
//! ref or a host list.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::plan::{ContentServerHosts, DepotRefEntry};
use crate::progress::js_number;

/// A fresh job id shaped like `randomUUID()` (version 4). An identifier, not a secret: it only has to
/// be unique among the jobs of one process.
pub fn random_job_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let word = |salt: u64| {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
        h.write_u128(nanos);
        h.write_u64(salt);
        u128::from(h.finish())
    };
    let bits = (word(0) << 64) | word(1);
    let bits = (bits & !(0xf << 76)) | (0x4 << 76);
    let bits = (bits & !(0x3 << 62)) | (0x2 << 62);
    let hex = format!("{bits:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// `toRustHosts`: one `RustHostRef` per host, in directory order. `useTokenAuth` is the widened gate
/// (`usetokenauth === true || type === 'CDN'`); `httpsSupport` is carried as the directory gave it, so
/// a mandatory-TLS host stays https (T-90.1-30).
pub fn to_rust_hosts(h: &ContentServerHosts) -> Vec<Value> {
    h.hosts
        .iter()
        .map(|host| {
            let meta = h.meta(host);
            json!({
                "host": host,
                "vhost": null,
                "kind": meta.and_then(|m| m.kind.clone()),
                "httpsSupport": meta.and_then(|m| m.https_support.clone()),
                "useTokenAuth": meta.is_some_and(|m| m.usetokenauth || m.kind.as_deref() == Some("CDN")),
                "weightedLoad": h.weighted_load(host).map(js_number),
            })
        })
        .collect()
}

/// `orderRefsForCollisions`: owner groups in first-appearance order; inside each, the depots with an
/// appinfo rank by that rank (a stable sort on the number, never a string or map order, Headline 8),
/// then the unranked in input order.
pub fn order_refs_for_collisions(refs: &[DepotRefEntry]) -> Vec<DepotRefEntry> {
    let mut owners: Vec<&str> = Vec::new();
    for r in refs {
        if !owners.contains(&r.owner_app_id.as_str()) {
            owners.push(&r.owner_app_id);
        }
    }
    let mut out = Vec::with_capacity(refs.len());
    for owner in owners {
        let group: Vec<&DepotRefEntry> = refs.iter().filter(|r| r.owner_app_id == owner).collect();
        let mut ranked: Vec<&DepotRefEntry> = group
            .iter()
            .copied()
            .filter(|r| r.appinfo_rank.is_some())
            .collect();
        ranked.sort_by_key(|r| r.appinfo_rank);
        out.extend(ranked.into_iter().cloned());
        out.extend(
            group
                .into_iter()
                .filter(|r| r.appinfo_rank.is_none())
                .cloned(),
        );
    }
    out
}

/// `new Map(pairs).get(key)`: the last value given for `key`.
fn lookup<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .rev()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// `toRustDepotRefs`: the refs in collision order as `RustDepotRef`s, `fromManifest` the installed GID
/// when `old_gid_by_depot` names the depot. The values carry keys: never log them.
pub fn to_rust_depot_refs(
    refs: &[DepotRefEntry],
    old_gid_by_depot: Option<&[(String, String)]>,
) -> Vec<Value> {
    order_refs_for_collisions(refs)
        .into_iter()
        .map(|r| {
            json!({
                "depotId": r.depot_id,
                "manifestId": r.gid,
                "requestCode": null,
                "key": r.key_hex,
                "ownerAppId": r.owner_app_id,
                "fromManifest": old_gid_by_depot.and_then(|old| lookup(old, &r.depot_id)),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_id_is_shaped_like_a_v4_uuid_and_unique() {
        let a = random_job_id();
        let b = random_job_id();
        assert_ne!(a, b);
        let parts: Vec<&str> = a.split('-').collect();
        assert_eq!(
            parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
            [8, 4, 4, 4, 12]
        );
        assert!(parts[2].starts_with('4'));
        assert!(matches!(
            parts[3].chars().next(),
            Some('8' | '9' | 'a' | 'b')
        ));
    }
}
