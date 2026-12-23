//! The focus pass over real manifests in a temporary library: what it reports of Steam's uninstalling flag.
//!
//! Every root is under a `FakeHome`. Whether Steam writes that flag to a manifest on disk is not proven; these tests
//! write it themselves.

mod common;

use std::path::{Path, PathBuf};

use common::{game, Fixture};
use gamelib_steamfiles::acf::{write_app_manifest, AppManifestParams};
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::reconcile::{ReconcileInput, ReconcileMode, ReconcileReply};
use gamelib_steampoll::acf_state::PollRoots;
use gamelib_store::json::Json;
use tokio::runtime::Handle;

const APP: &str = "440";

/// Fully installed, and fully installed while being removed (2 + 4 + 32 + 2048, as Steam's log showed it).
const INSTALLED: u32 = 4;
const UNINSTALLING: u32 = 2086;

/// A native library under the fake home.
struct Library {
    roots: PollRoots,
    steamapps: PathBuf,
}

impl Library {
    fn new(home: &Path) -> Library {
        let root = home.join("Steam");
        std::fs::create_dir_all(root.join("steamapps")).expect("steamapps");
        let library = home.join("steam-lib");
        let escaped = library.display().to_string().replace('\\', "\\\\");
        std::fs::write(
            root.join("steamapps").join("libraryfolders.vdf"),
            format!("\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\" \"{escaped}\"\n}}\n}}\n"),
        )
        .expect("libraryfolders.vdf");
        let steamapps = library.join("steamapps");
        std::fs::create_dir_all(&steamapps).expect("library steamapps");
        Library {
            roots: PollRoots {
                steam_root: root.display().to_string(),
                bottle_steamapps_root: None,
                bridge_steamapps_root: None,
            },
            steamapps,
        }
    }

    fn write(&self, app_id: &str, state_flags: u32) {
        write_app_manifest(
            &self.steamapps,
            &AppManifestParams {
                app_id: app_id.to_string(),
                installdir: format!("G{app_id}"),
                name: format!("Test Game {app_id}"),
                size_on_disk: "0".to_string(),
                buildid: None,
                last_owner: None,
                state_flags: Some(state_flags.to_string()),
                bytes: None,
                beta_key: None,
                installed_depots: Vec::new(),
            },
            1_700_000_000,
        )
        .expect("manifest");
    }

    fn remove(&self, app_id: &str) {
        std::fs::remove_file(self.steamapps.join(format!("appmanifest_{app_id}.acf")))
            .expect("remove the manifest");
    }
}

async fn focus(owner: &Owner, roots: &PollRoots) -> ReconcileReply {
    owner
        .reconcile(ReconcileInput::new(roots.clone(), ReconcileMode::Focus))
        .await
}

fn installed(owner: &Owner) -> bool {
    owner.get(APP).and_then(|e| e.get("is_installed").cloned()) == Some(Json::Bool(true))
}

/// A library that holds [`APP`] alone, installed by a first pass over its manifest.
async fn installed_game() -> (Fixture, Library, Owner) {
    let fx = Fixture::new(HostPlatform::Mac);
    let library = Library::new(fx.home.root());
    library.write(APP, INSTALLED);
    let owner = fx.open(Handle::current());
    owner.replace_entries(vec![game(APP)], PersistClass::Skip);
    focus(&owner, &library.roots).await;
    assert!(installed(&owner));
    (fx, library, owner)
}

#[tokio::test]
async fn a_flagged_manifest_is_reported_and_changes_nothing() {
    let (_fx, library, owner) = installed_game().await;
    library.write(APP, UNINSTALLING);
    let before = owner.rev();

    let reply = focus(&owner, &library.roots).await;

    assert_eq!(reply.uninstalling, [APP]);
    assert!(reply.upserts.is_empty());
    assert!(installed(&owner));
    assert_eq!(owner.rev(), before);
}

#[tokio::test]
async fn an_unflagged_manifest_is_not_reported() {
    let (_fx, library, owner) = installed_game().await;

    let reply = focus(&owner, &library.roots).await;

    assert!(reply.uninstalling.is_empty());
}

#[tokio::test]
async fn a_flag_on_an_app_the_library_does_not_hold_is_not_named() {
    let (_fx, library, owner) = installed_game().await;
    library.write("999", UNINSTALLING);

    let reply = focus(&owner, &library.roots).await;

    assert!(reply.uninstalling.is_empty());
}

#[tokio::test]
async fn a_flag_without_fully_installed_is_reported_too() {
    let (_fx, library, owner) = installed_game().await;
    library.write(APP, 2048);

    let reply = focus(&owner, &library.roots).await;

    assert_eq!(reply.uninstalling, [APP]);
    assert!(!installed(&owner));
}

#[tokio::test]
async fn a_removed_manifest_flips_the_entry_and_reports_no_flag() {
    let (_fx, library, owner) = installed_game().await;
    library.write(APP, UNINSTALLING);
    focus(&owner, &library.roots).await;
    library.remove(APP);

    let reply = focus(&owner, &library.roots).await;

    assert_eq!(reply.upserts.len(), 1);
    assert!(reply.uninstalling.is_empty());
    assert!(!installed(&owner));
}
