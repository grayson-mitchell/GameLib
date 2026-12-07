//! An owner for a library file that is not a readable store (89-13, T-89-38): `Owner::open` refuses it
//! with `InvalidData` and leaves its bytes alone; `Owner::open_read_only` serves an empty library from
//! memory, takes ops, and never writes, so the file is the same bytes after a flush.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::*;
use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_steamlib::groups::{AcfSource, InstallFields};
use gamelib_steamlib::owner::{HostPlatform, Owner, OwnerHost};
use gamelib_steamlib::persist::PersistClass;
use tokio::runtime::Handle;

const CORRUPT: &[u8] = b"[\"not\", \"an object\"]";

fn write_corrupt(fx: &Fixture) -> std::path::PathBuf {
    let dir = fx.user_data.join("store_cache");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("steam_library.json");
    std::fs::write(&path, CORRUPT).unwrap();
    path
}

fn open_read_only(fx: &Fixture, shutdown: Shutdown) -> Owner {
    let clock: Arc<dyn Clock> = fx.clock.clone();
    let owner_host: Arc<dyn OwnerHost> = fx.recording.clone();
    Owner::open_read_only(clock, owner_host, Handle::current(), shutdown).expect("read-only owner")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_library_file_that_is_not_an_object_is_refused_and_left_alone() {
    let fx = Fixture::new(HostPlatform::Mac);
    let path = write_corrupt(&fx);
    let clock: Arc<dyn Clock> = fx.clock.clone();
    let owner_host: Arc<dyn OwnerHost> = fx.recording.clone();
    let err = Owner::open_with_shutdown(
        fx.host.clone(),
        &fx.user_data,
        clock,
        owner_host,
        Handle::current(),
        Shutdown::new(),
    )
    .err()
    .expect("a corrupt library must not open as a normal owner");
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(std::fs::read(&path).unwrap(), CORRUPT);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_only_owner_serves_memory_and_never_writes_the_file() {
    let fx = Fixture::new(HostPlatform::Mac);
    let path = write_corrupt(&fx);
    let owner = open_read_only(&fx, Shutdown::new());
    assert!(owner.is_empty());
    assert_eq!(owner.rev(), 0);

    // A write the owner would normally persist: the entry exists in memory afterwards, the file does not move.
    let reply = owner.replace_entries(vec![game("1000")], PersistClass::Immediate);
    assert!(reply.rev > 0);
    assert!(owner.get("1000").is_some());
    owner.install_set(
        "1000",
        &InstallFields {
            install_path: "/fake/steam/steamapps/common/G".into(),
            size_on_disk: "1".into(),
            buildid: Some("1".into()),
            source: AcfSource::Native,
        },
        PersistClass::Coalesced,
    );
    assert!(owner.flush(Duration::from_secs(10)), "nothing to wait for");
    assert!(
        !owner.is_dirty(),
        "the flush lands, as a write that is declined"
    );
    assert_eq!(owner.persist_writes(), 0, "no write ever happens");
    assert_eq!(std::fs::read(&path).unwrap(), CORRUPT);
    // The corrupt file's own directory holds only it (and any side copy a normal open would have made).
    let siblings: Vec<String> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(siblings, vec!["steam_library.json".to_string()]);
}
