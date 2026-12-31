use super::*;
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde_json::{json, Value};

use crate::ports::{test_support::NoCm, BridgePaths, BridgeStore};

const STEAM_ID: u64 = STEAM_ID64_BASE + 77;

struct Record(Value);

impl BridgeStore for Record {
    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        (app_id == "400").then(|| self.0.clone())
    }
    fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
        Ok(false)
    }
}

/// Answers with `answer`, or never.
struct Answers {
    answer: Option<Choice>,
    never: bool,
    asked: Arc<AtomicUsize>,
}

impl ClashPrompt for Answers {
    fn ask(&self, title: &str) -> Option<Choice> {
        assert_eq!(title, "Portal");
        self.asked.fetch_add(1, Ordering::SeqCst);
        if self.never {
            loop {
                std::thread::park();
            }
        }
        self.answer
    }
}

struct Rig {
    home: tempfile::TempDir,
    saves: ProdSaveSync,
    asked: Arc<AtomicUsize>,
    registry: crate::session::registry::Registry,
    shutdown: Shutdown,
    current: Arc<AtomicBool>,
}

fn folder(steam_path: &str, game_path: &str) -> Value {
    json!([{ "steamRoot": "appSupport", "steamPath": steam_path, "gameRoot": "localLow", "gamePath": game_path,
             "pattern": "*.sav" }])
}

impl Rig {
    fn new(folders: Value, answer: Option<Choice>, never: bool) -> Rig {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        let bottle = bottle_dir(root, "GameLibSteamBridge-400");
        let steamapps = bottle.join("drive_c/Program Files (x86)/Steam/steamapps");
        fs::create_dir_all(steamapps.join("common/Portal")).unwrap();
        fs::write(bottle.join("cxbottle.conf"), "").unwrap();
        fs::write(steamapps.join("appmanifest_400.acf"), "").unwrap();
        fs::create_dir_all(bottle.join("drive_c/users/crossover")).unwrap();
        fs::create_dir_all(bottle.join("drive_c/users/Public")).unwrap();
        let config = root.join("Library/Application Support/Steam/config");
        fs::create_dir_all(&config).unwrap();
        fs::write(
            config.join("loginusers.vdf"),
            format!("\"users\"\n{{\n\"{STEAM_ID}\"\n{{\n\"MostRecent\" \"1\"\n}}\n}}\n"),
        )
        .unwrap();

        let shutdown = Shutdown::new();
        let ctx = Arc::new(BridgeCtx {
            store: Arc::new(Record(json!({
                "launchTarget": { "executable": "hl2.exe", "installdir": "Portal" },
                "autoCloud": false,
                "saveFolders": folders
            }))),
            paths: BridgePaths {
                user_home: root.to_path_buf(),
                built_shim86: root.join("a"),
                built_shim64: root.join("b"),
            },
            scans: Arc::new(crate::prod::InProcessScans),
            cm: Arc::new(NoCm),
            shutdown: shutdown.clone(),
        });
        let asked = Arc::new(AtomicUsize::new(0));
        let mut saves = ProdSaveSync::new(
            shutdown.clone(),
            root.to_path_buf(),
            root.join("app"),
            Box::new(Answers {
                answer,
                never,
                asked: asked.clone(),
            }),
        );
        Arc::get_mut(&mut saves.inner).unwrap().bridge = Box::new(move || Some(ctx.clone()));
        Rig {
            home,
            saves,
            asked,
            registry: crate::session::registry::Registry::new(),
            shutdown,
            current: Arc::new(AtomicBool::new(true)),
        }
    }

    fn steam(&self, name: &str) -> PathBuf {
        let at = self
            .home
            .path()
            .join("Library/Application Support/com.game")
            .join(name);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        at
    }

    fn game(&self, name: &str) -> PathBuf {
        let at = bottle_dir(self.home.path(), "GameLibSteamBridge-400")
            .join("drive_c/users/crossover/AppData/LocalLow/S/G")
            .join(name);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        at
    }

    fn session(&self) -> Generation {
        self.registry
            .begin(
                &self.shutdown,
                "400",
                "GameLibSteamBridge-400",
                Default::default(),
            )
            .generation
    }

    fn before(
        &self,
        generation: Generation,
        cloud_ready: bool,
        game_running: bool,
    ) -> SaveSyncOutcome {
        let current = self.current.clone();
        block(self.saves.before_game(SaveSyncStart {
            app_id: "400".into(),
            title: "Portal".into(),
            generation,
            cloud_ready,
            game_running,
            still_current: Arc::new(move || current.load(Ordering::SeqCst)),
        }))
    }

    fn after(&self, generation: Generation) -> bool {
        block(self.saves.after_game("400", generation))
    }
}

fn block<T>(work: BoxFuture<T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(work)
}

fn text(path: PathBuf) -> Option<String> {
    fs::read_to_string(path).ok()
}

#[test]
fn a_session_brings_the_saves_in_and_sends_the_games_own_out() {
    let rig = Rig::new(folder("com.game", "S/G"), None, false);
    fs::write(rig.steam("a.sav"), "cloud").unwrap();
    let first = rig.session();
    assert_eq!(rig.before(first, true, false), SaveSyncOutcome::Synced);
    assert_eq!(text(rig.game("a.sav")).as_deref(), Some("cloud"));

    // A second Play while the game runs copies nothing in, and takes over the copy after play.
    fs::write(rig.steam("a.sav"), "cloud 2").unwrap();
    let second = rig.session();
    assert_eq!(rig.before(second, true, true), SaveSyncOutcome::Synced);
    assert_eq!(text(rig.game("a.sav")).as_deref(), Some("cloud"));
    fs::write(rig.game("b.sav"), "played").unwrap();
    assert!(!rig.after(first), "a session that was replaced");
    assert!(rig.after(second));
    assert_eq!(text(rig.steam("b.sav")).as_deref(), Some("played"));
    assert!(!rig.after(second), "once");
    assert_eq!(rig.asked.load(Ordering::SeqCst), 0);
}

#[test]
fn without_steams_download_nothing_is_copied_either_way() {
    let rig = Rig::new(folder("com.game", "S/G"), None, false);
    fs::write(rig.steam("a.sav"), "cloud").unwrap();
    let session = rig.session();
    assert_eq!(rig.before(session, false, false), SaveSyncOutcome::Nothing);
    fs::write(rig.game("b.sav"), "played").unwrap();
    assert!(!rig.after(session));
    assert_eq!(text(rig.game("a.sav")), None);
    assert_eq!(text(rig.steam("b.sav")), None);
}

#[test]
fn a_player_who_declines_plays_without_syncing() {
    let rig = Rig::new(folder("com.game", "S/G"), None, false);
    fs::write(rig.steam("a.sav"), "cloud").unwrap();
    fs::write(rig.game("a.sav"), "game").unwrap();
    let session = rig.session();
    assert_eq!(rig.before(session, true, false), SaveSyncOutcome::Declined);
    assert_eq!(rig.asked.load(Ordering::SeqCst), 1);
    assert!(!rig.after(session));
    assert_eq!(text(rig.steam("a.sav")).as_deref(), Some("cloud"));
    assert_eq!(text(rig.game("a.sav")).as_deref(), Some("game"));
}

#[test]
fn the_players_choice_is_carried_out() {
    let rig = Rig::new(folder("com.game", "S/G"), Some(Choice::Steam), false);
    fs::write(rig.steam("a.sav"), "cloud").unwrap();
    fs::write(rig.game("a.sav"), "game").unwrap();
    assert_eq!(
        rig.before(rig.session(), true, false),
        SaveSyncOutcome::Synced
    );
    assert_eq!(text(rig.game("a.sav")).as_deref(), Some("cloud"));
}

#[test]
fn a_stop_ends_the_wait_for_an_answer() {
    let rig = Rig::new(folder("com.game", "S/G"), None, true);
    fs::write(rig.steam("a.sav"), "cloud").unwrap();
    fs::write(rig.game("a.sav"), "game").unwrap();
    let (asked, current) = (rig.asked.clone(), rig.current.clone());
    let stop = std::thread::spawn(move || {
        while asked.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        current.store(false, Ordering::SeqCst);
    });
    assert_eq!(
        rig.before(rig.session(), true, false),
        SaveSyncOutcome::Declined
    );
    stop.join().unwrap();
    // A Stop before the question ends it as well.
    assert_eq!(
        rig.before(rig.session(), true, false),
        SaveSyncOutcome::Declined
    );
    assert_eq!(rig.asked.load(Ordering::SeqCst), 1);
    assert_eq!(text(rig.game("a.sav")).as_deref(), Some("game"));
}

#[test]
fn the_account_placeholders_are_filled_and_an_unknown_one_copies_nothing() {
    let rig = Rig::new(
        folder("com.game/{64BitSteamID}", "S/G/{Steam3AccountID}"),
        None,
        false,
    );
    fs::write(rig.steam(&format!("{STEAM_ID}/a.sav")), "cloud").unwrap();
    assert_eq!(
        rig.before(rig.session(), true, false),
        SaveSyncOutcome::Synced
    );
    assert_eq!(text(rig.game("77/a.sav")).as_deref(), Some("cloud"));

    let rig = Rig::new(folder("com.game", "S/G/{Other}"), None, false);
    fs::write(rig.steam("a.sav"), "cloud").unwrap();
    assert_eq!(
        rig.before(rig.session(), true, false),
        SaveSyncOutcome::Nothing
    );
}

#[test]
fn the_games_folder_is_in_the_library_that_holds_its_mac_build() {
    let home = tempfile::tempdir().unwrap();
    let steam = home.path().join("Steam");
    let other = home.path().join("Other");
    let own = steam.join("steamapps");
    fs::create_dir_all(&own).unwrap();
    fs::create_dir_all(other.join("steamapps")).unwrap();
    assert_eq!(
        steam_install_dir(&steam, "400", "Portal"),
        own.join("common/Portal")
    );
    fs::write(
        own.join("libraryfolders.vdf"),
        format!(
            "\"libraryfolders\"\n{{\n\"1\"\n{{\n\"path\" \"{}\"\n}}\n}}\n",
            other.display()
        ),
    )
    .unwrap();
    fs::write(
        other.join("steamapps/appmanifest_400.acf"),
        "\"AppState\"\n{\n\"appid\" \"400\"\n\"installdir\" \"Portal\"\n\"StateFlags\" \"4\"\n}\n",
    )
    .unwrap();
    assert_eq!(
        steam_install_dir(&steam, "400", "Portal"),
        other.join("steamapps/common/Portal")
    );
}
