//! The life of a resume marker (`install.steamResumePending`) in `steam_library.json`.
//!
//! A persisted marker outlives the manifest that set it: boot only ever SETS the marker (the surface),
//! and a Refresh writes no resume key onto an entry it holds. So a marker whose install was removed in
//! Steam, or finished outside GameLib, stays true for ever unless boot also clears it. These tests run one
//! `ReconcileMode::Boot` over a scripted disk and read the marker from the FILE as well as from the owner:
//!
//! - an unbacked marker (no manifest in the scan, no breadcrumb keys, no live install) is cleared in
//!   memory and on disk, on a not-installed entry and on an installed one,
//! - a marker something backs is left alone (the scan lists it, the breadcrumb keys are there, a live
//!   install owns it), and a scan that was not answered clears nothing,
//! - an install that finished outside GameLib replaces the whole `install` object, as it always did,
//! - the marker's whole life on disk: surfaced, reloaded, cleared at boot when its install is gone,
//! - the real reader answers `None` for a library list it cannot read, and a list when it can.

mod common;

use std::sync::Arc;
use std::time::Duration as StdDuration;

use common::*;
use gamelib_steamfiles::acf::{write_app_manifest, AppManifestParams};
use gamelib_steamlib::groups::{AcfSource, ResumeOp};
use gamelib_steamlib::owner::{HostPlatform, Owner, OwnerHost};
use gamelib_steamlib::persist::COALESCE_TRAILING_MS;
use gamelib_steamlib::reconcile::{
    InstalledAcf, InstalledMap, ReconcileFs, ReconcileInput, ReconcileMode, ReconcileReply,
    SteampollFs,
};
use gamelib_steampoll::acf_state::{AcfState, PollRoots};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use tokio::runtime::Handle;
use tokio::time::advance;

const APP: &str = "1000";
const INSTALL_PATH: &str = "/fake/bottle/steamapps/common/G1000";

/// A scripted disk: the scan's answer, one installed map per source and the breadcrumb's answer.
struct Disk {
    /// `None`: the scan was not answered.
    scan: Option<Vec<String>>,
    native: InstalledMap,
    bottle: InstalledMap,
    breadcrumb_installed: bool,
}

impl Disk {
    fn scan(ids: &[&str]) -> Disk {
        Disk {
            scan: Some(ids.iter().map(|id| id.to_string()).collect()),
            native: InstalledMap::new(),
            bottle: InstalledMap::new(),
            breadcrumb_installed: false,
        }
    }

    fn unanswered() -> Disk {
        Disk {
            scan: None,
            ..Disk::scan(&[])
        }
    }

    fn with_native(mut self, app_id: &str) -> Disk {
        self.native.insert(app_id.to_string(), acf(app_id));
        self
    }

    fn with_bottle(mut self, app_id: &str) -> Disk {
        self.bottle.insert(app_id.to_string(), acf(app_id));
        self
    }
}

fn acf(app_id: &str) -> InstalledAcf {
    InstalledAcf {
        install_path: if app_id == APP {
            INSTALL_PATH.to_string()
        } else {
            format!("/fake/native/steamapps/common/G{app_id}")
        },
        size_on_disk: "1048576".to_string(),
        buildid: Some("100".to_string()),
    }
}

impl ReconcileFs for Disk {
    fn installed(&self, _: &PollRoots, source: AcfSource) -> Result<InstalledMap, String> {
        Ok(match source {
            AcfSource::Native => self.native.clone(),
            AcfSource::Bottle => self.bottle.clone(),
            AcfSource::Bridge => InstalledMap::new(),
        })
    }
    fn downloading(&self, _: &PollRoots) -> Option<Vec<String>> {
        self.scan.clone()
    }
    fn breadcrumb_installed(&self, _: &str, _: &str) -> bool {
        self.breadcrumb_installed
    }
    fn read_state(&self, _: &PollRoots, _: &str, _: AcfSource) -> AcfState {
        AcfState::Absent
    }
}

fn roots() -> PollRoots {
    PollRoots {
        steam_root: "/fake/Steam".to_string(),
        bottle_steamapps_root: Some("/fake/bottle/steamapps".to_string()),
        bridge_steamapps_root: None,
    }
}

/// A stored Steam entry with the given `is_installed` and `install` object (as JSON text).
fn stored(app_id: &str, is_installed: bool, install: &str) -> Json {
    parse_text(&format!(
        r#"{{"runner":"steam","app_name":"{app_id}","title":"Test Game {app_id}","art_cover":"","art_square":"","is_installed":{is_installed},"install":{install},"canRunOffline":false}}"#
    ))
}

fn not_installed_with_marker() -> Json {
    stored(APP, false, r#"{"steamResumePending":true}"#)
}

fn installed_with_marker() -> Json {
    stored(
        APP,
        true,
        &format!(
            r#"{{"install_path":"{INSTALL_PATH}","version":"100","steamResumePending":true}}"#
        ),
    )
}

fn install_of(entry: &Json) -> Json {
    entry.get("install").cloned().expect("an install object")
}

/// `install.steamResumePending` of the entry the owner holds.
fn marker_in_memory(owner: &Owner, app_id: &str) -> Option<Json> {
    let entry = owner.get(app_id).expect("the entry is held");
    install_of(&entry).get("steamResumePending").cloned()
}

/// `install.steamResumePending` of the entry in `steam_library.json`, read from the file.
fn marker_on_disk(fx: &Fixture, app_id: &str) -> Option<Json> {
    let text = fx.file_text("steam_library").expect("steam_library.json");
    let file = parse_text(&text);
    let games = file.get("games").and_then(Json::as_array).expect("games");
    let entry = games
        .iter()
        .find(|g| g.get("app_name").and_then(Json::as_str) == Some(app_id))
        .expect("the entry is in the file");
    install_of(entry).get("steamResumePending").cloned()
}

fn on_disk_entry(fx: &Fixture, app_id: &str) -> Json {
    let file = parse_text(&fx.file_text("steam_library").expect("steam_library.json"));
    file.get("games")
        .and_then(Json::as_array)
        .expect("games")
        .iter()
        .find(|g| g.get("app_name").and_then(Json::as_str) == Some(app_id))
        .cloned()
        .expect("the entry is in the file")
}

fn pushes(timeline: &Timeline) -> usize {
    timeline
        .take()
        .iter()
        .filter(|(channel, _)| channel == "pushGameToLibrary")
        .count()
}

struct Booted {
    fx: Fixture,
    owner: Owner,
    timeline: Arc<Timeline>,
    reply: ReconcileReply,
}

/// Seeds `library`, opens an owner, runs one boot over `disk` and flushes.
async fn boot(library: &[Json], disk: Disk, in_flight: &[&str]) -> Booted {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(library, Some(PINNED_NOW_MS));
    let timeline = Timeline::new(HostPlatform::Mac);
    let owner = fx.open_with_host(Handle::current(), timeline.clone());
    let mut input = ReconcileInput::new(roots(), ReconcileMode::Boot);
    input.in_flight = in_flight.iter().map(|id| id.to_string()).collect();
    let reply = owner.reconcile_with(Arc::new(disk), input).await;
    assert!(owner.flush(StdDuration::from_secs(10)), "flush");
    Booted {
        fx,
        owner,
        timeline,
        reply,
    }
}

fn notified(timeline: &Timeline) -> bool {
    timeline
        .take()
        .iter()
        .any(|(channel, _)| channel == "notification:show")
}

// ---------------------------------------------------------------------------------------------
// The rule: a marker nothing backs is cleared
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn an_unbacked_marker_on_a_not_installed_entry_is_cleared_in_memory_and_on_disk() {
    let b = boot(&[not_installed_with_marker()], Disk::scan(&[]), &[]).await;

    assert_eq!(
        marker_in_memory(&b.owner, APP),
        Some(Json::Bool(false)),
        "the marker is cleared in memory"
    );
    assert_eq!(
        marker_on_disk(&b.fx, APP),
        Some(Json::Bool(false)),
        "and on disk"
    );
    assert!(b.reply.surfaced.is_empty(), "it is not announced");
    let events = b.timeline.take();
    assert!(
        !events.iter().any(|(c, _)| c == "notification:show"),
        "no notification goes out"
    );
    assert_eq!(
        events
            .iter()
            .filter(|(c, _)| c == "pushGameToLibrary")
            .count(),
        1,
        "the cleared entry is pushed once"
    );
    assert!(b.reply.complete && !b.reply.skipped);
}

#[tokio::test]
async fn a_second_boot_over_the_cleared_marker_changes_nothing() {
    let b = boot(&[not_installed_with_marker()], Disk::scan(&[]), &[]).await;
    b.timeline.take();
    let rev = b.owner.rev();

    let again = b
        .owner
        .reconcile_with(
            Arc::new(Disk::scan(&[])),
            ReconcileInput::new(roots(), ReconcileMode::Boot),
        )
        .await;

    assert_eq!(b.owner.rev(), rev, "no rev moved");
    assert_eq!(again.rev, rev);
    assert_eq!(pushes(&b.timeline), 0, "nothing is pushed");
}

#[tokio::test]
async fn an_unbacked_marker_on_an_installed_entry_is_cleared_and_nothing_else_moves() {
    let before = installed_with_marker();
    let disk = Disk::scan(&[]).with_bottle(APP);
    let b = boot(std::slice::from_ref(&before), disk, &[]).await;

    assert_eq!(marker_in_memory(&b.owner, APP), Some(Json::Bool(false)));
    assert_eq!(marker_on_disk(&b.fx, APP), Some(Json::Bool(false)));
    let held = b.owner.get(APP).expect("held");
    assert_eq!(
        held.get("is_installed"),
        Some(&Json::Bool(true)),
        "it is still installed"
    );
    let install = install_of(&held);
    let was = install_of(&before);
    for key in ["install_path", "version"] {
        assert_eq!(install.get(key), was.get(key), "{key} is unchanged");
    }
    assert!(b.reply.surfaced.is_empty());
}

// ---------------------------------------------------------------------------------------------
// Controls: what a marker has behind it is kept
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn a_marker_the_scan_still_lists_is_surfaced_and_kept() {
    let b = boot(&[not_installed_with_marker()], Disk::scan(&[APP]), &[]).await;

    assert_eq!(b.reply.surfaced, [APP]);
    assert_eq!(marker_in_memory(&b.owner, APP), Some(Json::Bool(true)));
    assert!(notified(&b.timeline), "it is announced");
}

fn breadcrumb_entry() -> Json {
    stored(
        APP,
        false,
        r#"{"steamResumePending":true,"steamResumeTargetSteamappsDir":"/fake/native/steamapps","steamResumeInstalldir":"G1000","steamResumeInstalledAtStart":false}"#,
    )
}

#[tokio::test]
async fn a_marker_with_the_breadcrumb_behind_it_is_surfaced_and_keeps_all_four_keys() {
    let before = breadcrumb_entry();
    let b = boot(std::slice::from_ref(&before), Disk::scan(&[]), &[]).await;

    assert_eq!(b.reply.surfaced, [APP]);
    let install = install_of(&b.owner.get(APP).expect("held"));
    assert_eq!(install, install_of(&before), "all four keys, as they were");
    assert_eq!(
        install_of(&on_disk_entry(&b.fx, APP)),
        install_of(&before),
        "and on disk"
    );
}

#[tokio::test]
async fn a_half_written_breadcrumb_is_left_as_it_is() {
    // Only one of the two directory keys: no breadcrumb as the library counts it, and not an unbacked
    // marker either.
    let before = stored(
        APP,
        false,
        r#"{"steamResumePending":true,"steamResumeInstalldir":"G1000"}"#,
    );
    let b = boot(std::slice::from_ref(&before), Disk::scan(&[]), &[]).await;

    assert_eq!(
        install_of(&b.owner.get(APP).expect("held")),
        install_of(&before)
    );
    assert!(b.reply.surfaced.is_empty());
}

#[tokio::test]
async fn a_marker_a_live_install_owns_is_left_as_it_is() {
    let b = boot(&[not_installed_with_marker()], Disk::scan(&[]), &[APP]).await;

    assert_eq!(marker_in_memory(&b.owner, APP), Some(Json::Bool(true)));
    assert!(b.reply.surfaced.is_empty());
    assert_eq!(pushes(&b.timeline), 0, "nothing is pushed");
}

#[tokio::test]
async fn a_scan_that_was_not_answered_clears_nothing() {
    let b = boot(&[not_installed_with_marker()], Disk::unanswered(), &[]).await;

    assert_eq!(marker_in_memory(&b.owner, APP), Some(Json::Bool(true)));
    assert!(b.reply.surfaced.is_empty());
    assert_eq!(pushes(&b.timeline), 0, "nothing is pushed");
}

#[tokio::test]
async fn an_install_that_finished_outside_replaces_the_whole_install_object() {
    let disk = Disk::scan(&[]).with_native(APP);
    let b = boot(&[not_installed_with_marker()], disk, &[]).await;

    let held = b.owner.get(APP).expect("held");
    assert_eq!(held.get("is_installed"), Some(&Json::Bool(true)));
    let install = install_of(&held);
    assert!(
        install.get("steamResumePending").is_none(),
        "the manifest's facts only, no resume key: {install:?}"
    );
    assert_eq!(
        install.get("install_path").and_then(Json::as_str),
        Some(acf(APP).install_path.as_str())
    );
    assert_eq!(install_of(&on_disk_entry(&b.fx, APP)), install);
}

// ---------------------------------------------------------------------------------------------
// The real reader
// ---------------------------------------------------------------------------------------------

/// A steam root in a fake profile whose `libraryfolders.vdf` is `kind`.
enum List {
    /// A directory where the file should be: reading it is an I/O failure.
    Unreadable,
    Missing,
    /// A list naming `<HOME>/steam-lib`, which holds one manifest with these StateFlags.
    Holding(u32),
}

fn real_roots(home: &std::path::Path, list: &List) -> PollRoots {
    let steamapps = home.join("Steam").join("steamapps");
    std::fs::create_dir_all(&steamapps).expect("steamapps");
    let vdf = steamapps.join("libraryfolders.vdf");
    match list {
        List::Unreadable => std::fs::create_dir_all(&vdf).expect("a directory in its place"),
        List::Missing => {}
        List::Holding(state_flags) => {
            let lib = home.join("steam-lib");
            let escaped = lib.display().to_string().replace('\\', "\\\\");
            std::fs::write(
                &vdf,
                format!("\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\" \"{escaped}\"\n}}\n}}\n"),
            )
            .expect("libraryfolders.vdf");
            let dir = lib.join("steamapps");
            std::fs::create_dir_all(&dir).expect("library steamapps");
            write_app_manifest(
                &dir,
                &AppManifestParams {
                    app_id: APP.to_string(),
                    installdir: "G1000".to_string(),
                    name: "Test Game 1000".to_string(),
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
    }
    PollRoots {
        steam_root: home.join("Steam").display().to_string(),
        bottle_steamapps_root: None,
        bridge_steamapps_root: None,
    }
}

#[test]
fn the_real_reader_answers_none_for_a_library_list_it_cannot_read() {
    let fx = Fixture::new(HostPlatform::Mac);
    let roots = real_roots(fx.home.root(), &List::Unreadable);
    assert_eq!(SteampollFs.downloading(&roots), None);
}

#[test]
fn the_real_reader_answers_an_empty_list_when_there_is_no_library_list() {
    let fx = Fixture::new(HostPlatform::Mac);
    let roots = real_roots(fx.home.root(), &List::Missing);
    assert_eq!(SteampollFs.downloading(&roots), Some(Vec::new()));
}

#[test]
fn the_real_reader_lists_an_incomplete_manifest_and_not_a_complete_one() {
    let fx = Fixture::new(HostPlatform::Mac);
    let roots = real_roots(fx.home.root(), &List::Holding(2));
    assert_eq!(SteampollFs.downloading(&roots), Some(vec![APP.to_string()]));

    let fx = Fixture::new(HostPlatform::Mac);
    let roots = real_roots(fx.home.root(), &List::Holding(4));
    assert_eq!(SteampollFs.downloading(&roots), Some(Vec::new()));
}

// ---------------------------------------------------------------------------------------------
// The marker's life on disk
// ---------------------------------------------------------------------------------------------

/// Lets the coalescer run what the last op made ready, closes the window and lets it write.
async fn window_closes() {
    for _ in 0..4 {
        tokio::task::yield_now().await;
    }
    advance(StdDuration::from_millis(COALESCE_TRAILING_MS + 1)).await;
    for _ in 0..4 {
        tokio::task::yield_now().await;
    }
}

/// A restart or a window reload: a new store host and a new owner over the same profile, which read the
/// file and nothing else.
fn restart(fx: &Fixture) -> Owner {
    let clock: Arc<dyn gamelib_core::clock::Clock> = fx.clock.clone();
    let host: Arc<dyn OwnerHost> = Timeline::new(HostPlatform::Mac);
    Owner::open(
        Arc::new(StoreHost::new()),
        &fx.user_data,
        clock,
        host,
        Handle::current(),
    )
    .expect("open owner over the same profile")
}

#[tokio::test(start_paused = true)]
async fn a_surfaced_marker_is_in_the_file_and_is_cleared_there_when_its_install_is_gone() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[stored(APP, false, "{}")], Some(PINNED_NOW_MS));
    let owner = fx.open(Handle::current());

    // The boot surfaces the interrupted install: the renderer is told, and so is the file.
    let reply = owner
        .reconcile_with(
            Arc::new(Disk::scan(&[APP])),
            ReconcileInput::new(roots(), ReconcileMode::Boot),
        )
        .await;
    assert_eq!(reply.surfaced, [APP]);
    window_closes().await;
    assert_eq!(
        marker_on_disk(&fx, APP),
        Some(Json::Bool(true)),
        "the surfaced marker is in the file once the window closed"
    );
    drop(owner);

    // A restart, or a window reload, reads what the renderer was told.
    let reopened = restart(&fx);
    assert_eq!(marker_in_memory(&reopened, APP), Some(Json::Bool(true)));

    // The partial install is removed in Steam: the next boot finds no manifest and clears the marker, on
    // disk too, so it does not say "Resume Install" for ever.
    let again = reopened
        .reconcile_with(
            Arc::new(Disk::scan(&[])),
            ReconcileInput::new(roots(), ReconcileMode::Boot),
        )
        .await;
    assert!(again.surfaced.is_empty());
    window_closes().await;
    assert_eq!(marker_in_memory(&reopened, APP), Some(Json::Bool(false)));
    assert_eq!(
        marker_on_disk(&fx, APP),
        Some(Json::Bool(false)),
        "and the file says so"
    );
}

#[tokio::test(start_paused = true)]
async fn the_resume_click_clear_is_in_the_file_after_the_window() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[breadcrumb_entry()], Some(PINNED_NOW_MS));
    let owner = fx.open(Handle::current());
    assert_eq!(marker_in_memory(&owner, APP), Some(Json::Bool(true)));

    owner.resume(APP, ResumeOp::ClearPending);
    window_closes().await;
    assert_eq!(
        marker_on_disk(&fx, APP),
        Some(Json::Bool(false)),
        "the clear the renderer was pushed is in the file"
    );
    drop(owner);

    let reopened = restart(&fx);
    assert_eq!(
        marker_in_memory(&reopened, APP),
        Some(Json::Bool(false)),
        "a reload serves what the click left"
    );
}

#[tokio::test]
async fn a_boot_that_surfaces_three_apps_makes_one_library_write() {
    let counts = Arc::new(Counts::default());
    let fx = Fixture::with_host(counting_host(&counts), HostPlatform::Mac);
    let library: Vec<Json> = ["1000", "2000", "3000"]
        .iter()
        .map(|id| stored(id, false, "{}"))
        .collect();
    fx.seed(&library, Some(PINNED_NOW_MS));
    let owner = fx.open(Handle::current());
    counts.reset();

    let reply = owner
        .reconcile_with(
            Arc::new(Disk::scan(&["1000", "2000", "3000"])),
            ReconcileInput::new(roots(), ReconcileMode::Boot),
        )
        .await;
    assert_eq!(reply.surfaced.len(), 3);
    assert!(owner.flush(StdDuration::from_secs(10)), "flush");
    assert_eq!(
        counts.of("steam_library"),
        1,
        "one write for the whole pass"
    );
    for id in ["1000", "2000", "3000"] {
        assert_eq!(marker_on_disk(&fx, id), Some(Json::Bool(true)), "{id}");
    }
}
