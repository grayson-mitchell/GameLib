//! The revision and the snapshot: every op that changes the library moves `rev` under the owner lock, and
//! `steamlib_snapshot` answers the whole state at one `rev`.

mod common;

use std::thread;

use common::*;
use gamelib_steamlib::groups::{AcfSource, InstallFields};
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::refresh::RefreshInput;
use gamelib_steamlib::session::BridgeFailedOp;
use serde_json::json;
use tokio::runtime::Handle;

fn fields(path: &str) -> InstallFields {
    InstallFields {
        install_path: path.to_string(),
        size_on_disk: "1024".to_string(),
        buildid: Some("100".to_string()),
        source: AcfSource::Native,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_snapshot_answers_the_rev_the_games_and_what_rides_with_them() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1"), game("2")], None);
    let owner = fx.open(Handle::current());
    owner.apply_refresh(RefreshInput {
        entries: vec![game("1"), game("2")],
        synced_at_ms: PINNED_NOW_MS,
    });
    owner.bridge_failed("2", BridgeFailedOp::Mark);
    let snap = owner.snapshot();
    assert_eq!(snap.rev, owner.rev());
    assert_eq!(snap.games.len(), 2);
    assert_eq!(snap.synced_at, Some(PINNED_NOW_MS));
    assert_eq!(snap.bridge_failed, ["2"]);
    let wire = snap.to_value();
    assert_eq!(wire["rev"], json!(snap.rev));
    assert_eq!(wire["games"].as_array().unwrap().len(), 2);
    assert_eq!(wire["syncedAt"], json!(PINNED_NOW_MS));
    assert_eq!(wire["bridgeFailed"], json!(["2"]));
    assert_eq!(wire["updates"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn eight_threads_get_strictly_increasing_revs_and_none_is_lost_or_shared() {
    const THREADS: usize = 8;
    const OPS: usize = 200;
    let ids: Vec<String> = (1..=THREADS).map(|n| n.to_string()).collect();
    let fx = Fixture::new(HostPlatform::Mac);
    let library: Vec<_> = ids.iter().map(|id| game(id)).collect();
    fx.seed(&library, None);
    let owner = fx.open(Handle::current());
    let start = owner.rev();

    let mut workers = Vec::new();
    for (t, id) in ids.iter().cloned().enumerate() {
        let owner = owner.clone();
        workers.push(thread::spawn(move || {
            let mut revs = Vec::with_capacity(OPS);
            for n in 0..OPS {
                let reply =
                    owner.install_set(&id, &fields(&format!("/g/{t}/{n}")), PersistClass::Skip);
                revs.push(reply.rev);
            }
            revs
        }));
    }
    let per_thread: Vec<Vec<u64>> = workers.into_iter().map(|w| w.join().unwrap()).collect();

    // Each thread saw its own revs strictly increase, and together they are every rev exactly once.
    for revs in &per_thread {
        assert!(revs.windows(2).all(|w| w[0] < w[1]), "a thread's revs rose");
    }
    let mut all: Vec<u64> = per_thread.into_iter().flatten().collect();
    all.sort_unstable();
    assert_eq!(
        all,
        (start + 1..=start + (THREADS * OPS) as u64).collect::<Vec<_>>()
    );
}
