//! The focus pass over real manifests in a temporary library: what it reports of Steam's uninstalling flag, and what
//! it leaves alone when something else wrote an entry while it read the disk.
//!
//! Every root is under a `FakeHome`. Whether Steam writes that flag to a manifest on disk is not proven; these tests
//! write it themselves.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{game, map_strings, Fixture};
use gamelib_steamfiles::acf::{write_app_manifest, AppManifestParams};
use gamelib_steamlib::groups::AcfSource;
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::reconcile::{
    InstalledAcf, InstalledMap, ReconcileFs, ReconcileInput, ReconcileMode, ReconcileReply,
};
use gamelib_steampoll::acf_state::{AcfState, PollRoots};
use gamelib_steampoll::events::StateEvent;
use gamelib_steampoll::host::StateSink;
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

// ---------------------------------------------------------------------------------------------
// Beside the follow-ups
// ---------------------------------------------------------------------------------------------

/// The follow-ups can clear a title before the hand-over's uninstall poll does. The poll's event still applies and
/// still answers the title, which its notice names.
#[tokio::test]
async fn the_uninstall_polls_event_still_applies_to_a_title_a_focus_pass_cleared() {
    let (_fx, library, owner) = installed_game().await;
    library.remove(APP);
    focus(&owner, &library.roots).await;
    assert!(!installed(&owner));

    let outcome = owner
        .apply(StateEvent::Uninstalled {
            app_id: APP.to_string(),
            source: "native".to_string(),
            survivor: None,
        })
        .await;

    assert_eq!(outcome.title, "Test Game 440");
    assert!(!installed(&owner));
}

/// The recorded timeline: a pass during the removal reads a fully installed manifest, the same pass after Steam has
/// deleted it does not.
#[tokio::test]
async fn the_same_pass_changes_one_entry_once_the_manifest_is_gone() {
    let (_fx, library, owner) = installed_game().await;

    let during = focus(&owner, &library.roots).await;

    assert!(during.upserts.is_empty());
    assert!(installed(&owner));

    library.remove(APP);
    let after = focus(&owner, &library.roots).await;

    assert_eq!(after.upserts.len(), 1);
    assert!(!installed(&owner));
}

// ---------------------------------------------------------------------------------------------
// A pass something else overtook
// ---------------------------------------------------------------------------------------------

type Write = Box<dyn Fn(&ScriptedRead) + Send + Sync>;

/// A read of the native root that writes through the owner while it runs, then answers what it was told to: the disk
/// as it was before that write. Every manifest looked at on its own is absent.
struct ScriptedRead {
    owner: Owner,
    roots: PollRoots,
    answer: InstalledMap,
    meanwhile: Write,
}

impl ReconcileFs for ScriptedRead {
    fn installed(&self, _roots: &PollRoots, _source: AcfSource) -> Result<InstalledMap, String> {
        (self.meanwhile)(self);
        Ok(self.answer.clone())
    }
    fn downloading(&self, _roots: &PollRoots) -> Option<Vec<String>> {
        Some(Vec::new())
    }
    fn breadcrumb_installed(&self, _steamapps_dir: &str, _app_id: &str) -> bool {
        false
    }
    fn read_state(&self, _roots: &PollRoots, _app_id: &str, _source: AcfSource) -> AcfState {
        AcfState::Absent
    }
}

async fn focus_reading(
    owner: &Owner,
    roots: &PollRoots,
    answer: InstalledMap,
    meanwhile: Write,
) -> ReconcileReply {
    let fs = ScriptedRead {
        owner: owner.clone(),
        roots: roots.clone(),
        answer,
        meanwhile,
    };
    owner
        .reconcile_with(
            Arc::new(fs),
            ReconcileInput::new(roots.clone(), ReconcileMode::Focus),
        )
        .await
}

fn install_path(owner: &Owner) -> Option<String> {
    let entry = owner.get(APP)?;
    let path = entry.get("install")?.get("install_path")?.as_str()?;
    Some(path.to_string())
}

/// A reading that finds [`APP`] installed at `path`.
fn reading(path: &str) -> InstalledMap {
    InstalledMap::from([(
        APP.to_string(),
        InstalledAcf {
            install_path: path.to_string(),
            size_on_disk: "0".to_string(),
            buildid: None,
        },
    )])
}

/// Replaces the string `from`, wherever [`APP`]'s entry holds it, as another writer of the library would.
fn rewrite(owner: &Owner, from: &str, to: &str) {
    let entry = owner.get(APP).expect("the entry");
    let changed = map_strings(&entry, &|s| {
        if s == from {
            to.to_string()
        } else {
            s.to_string()
        }
    });
    owner.replace_entries(vec![changed], PersistClass::Skip);
}

#[tokio::test]
async fn a_pass_does_not_undo_what_the_uninstall_poll_wrote_while_it_read() {
    let (_fx, library, owner) = installed_game().await;
    let old = install_path(&owner).expect("an install path");

    let reply = focus_reading(
        &owner,
        &library.roots,
        reading(&old),
        Box::new(|read| {
            read.owner
                .uninstall_observe_with(read, APP, AcfSource::Native, &read.roots, false);
        }),
    )
    .await;

    assert!(!installed(&owner));
    assert!(reply.upserts.is_empty());
}

#[tokio::test]
async fn a_pass_does_not_undo_a_new_install_path_written_while_it_read() {
    let (_fx, library, owner) = installed_game().await;
    let old = install_path(&owner).expect("an install path");
    let (from, to) = (old.clone(), "/moved/G440".to_string());

    let reply = focus_reading(
        &owner,
        &library.roots,
        reading(&old),
        Box::new(move |read| rewrite(&read.owner, &from, &to)),
    )
    .await;

    assert_eq!(install_path(&owner).as_deref(), Some("/moved/G440"));
    assert!(reply.upserts.is_empty());

    // The next pass began after that write, so its reading counts.
    let reply = focus_reading(
        &owner,
        &library.roots,
        InstalledMap::new(),
        Box::new(|_| {}),
    )
    .await;

    assert!(!installed(&owner));
    assert_eq!(reply.upserts.len(), 1);
}

#[tokio::test]
async fn a_changed_title_does_not_hold_a_correction_back() {
    let (_fx, library, owner) = installed_game().await;

    let reply = focus_reading(
        &owner,
        &library.roots,
        InstalledMap::new(),
        Box::new(|read| rewrite(&read.owner, "Test Game 440", "Renamed")),
    )
    .await;

    assert!(!installed(&owner));
    assert_eq!(reply.upserts.len(), 1);
}
