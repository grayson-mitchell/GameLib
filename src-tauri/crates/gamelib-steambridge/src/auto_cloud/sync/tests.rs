use super::*;
use crate::auto_cloud::rules::{GameRoot, SteamRoot};
use std::time::Duration;

struct Rig {
    dir: tempfile::TempDir,
    rule: SaveFolder,
}

impl Rig {
    fn new() -> Rig {
        Rig {
            dir: tempfile::tempdir().unwrap(),
            rule: SaveFolder {
                steam_root: SteamRoot::Install,
                steam_path: "save".into(),
                game_root: GameRoot::Install,
                game_path: "save".into(),
                pattern: "*.sav".into(),
                siblings: vec!["tga".into()],
                recursive: true,
            },
        }
    }

    fn side(&self, side: &str) -> PathBuf {
        self.dir.path().join(side).join("save")
    }

    fn put(&self, side: &str, name: &str, content: &str) {
        let path = self.side(side).join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn get(&self, side: &str, name: &str) -> Option<String> {
        fs::read_to_string(self.side(side).join(name)).ok()
    }

    fn remove(&self, side: &str, name: &str) {
        fs::remove_file(self.side(side).join(name)).unwrap();
    }

    fn record(&self) -> PathBuf {
        self.dir.path().join("state").join("400.json")
    }

    fn backups(&self) -> Backups {
        Backups {
            root: self.dir.path().join("backups"),
        }
    }

    /// Every backed-up file's content.
    fn backed_up(&self) -> Vec<String> {
        let mut found = Vec::new();
        let mut open = vec![self.backups().root];
        while let Some(dir) = open.pop() {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                if entry.path().is_dir() {
                    open.push(entry.path());
                } else {
                    found.push(fs::read_to_string(entry.path()).unwrap());
                }
            }
        }
        found.sort();
        found
    }

    fn plan_for(&self, account: &str) -> io::Result<Plan> {
        let folder = Folder {
            rule: self.rule.clone(),
            steam: self.side("steam"),
            game: self.side("game"),
        };
        plan(&[folder], Base::read(&self.record()), account)
    }

    fn plan(&self) -> Plan {
        self.plan_for("1").unwrap()
    }

    fn apply(&self, choice: Option<Choice>, to_game: bool) -> Copied {
        self.plan()
            .apply(choice, to_game, &self.backups(), &self.record(), &|| false)
            .unwrap()
    }

    /// A game with one save, in step on both sides.
    fn synced() -> Rig {
        let rig = Rig::new();
        rig.put("steam", "a.sav", "one");
        assert!(!rig.plan().needs_choice);
        rig.apply(None, true);
        rig
    }
}

fn copied(to_game: usize, to_steam: usize) -> Copied {
    Copied { to_game, to_steam }
}

#[test]
fn a_first_sync_into_an_empty_bottle_brings_every_save_with_its_time() {
    let rig = Rig::new();
    rig.put("steam", "a.sav", "one");
    rig.put("steam", "a.tga", "picture");
    rig.put("steam", "slot/b.SAV", "two");
    rig.put("steam", "notes.txt", "not a save");
    rig.put("steam", STEAM_MARKER, "steam's own");
    let old = SystemTime::now() - Duration::from_secs(86_400);
    let file = File::options()
        .write(true)
        .open(rig.side("steam").join("a.sav"))
        .unwrap();
    file.set_times(FileTimes::new().set_modified(old)).unwrap();
    assert_eq!(rig.apply(None, true), copied(3, 0));
    assert_eq!(rig.get("game", "a.sav").as_deref(), Some("one"));
    assert_eq!(rig.get("game", "a.tga").as_deref(), Some("picture"));
    assert_eq!(rig.get("game", "slot/b.SAV").as_deref(), Some("two"));
    assert_eq!(rig.get("game", "notes.txt"), None);
    assert_eq!(rig.get("game", STEAM_MARKER), None);
    let time = |side| {
        fs::metadata(rig.side(side).join("a.sav"))
            .unwrap()
            .modified()
            .unwrap()
    };
    assert_eq!(time("game"), time("steam"));
}

#[test]
fn saves_made_in_the_game_go_out_after_play_and_nothing_comes_in() {
    let rig = Rig::synced();
    rig.put("game", "a.sav", "one, played");
    rig.put("game", "new.sav", "new");
    rig.put("steam", "late.sav", "from elsewhere");
    assert_eq!(rig.apply(None, false), copied(0, 2));
    assert_eq!(rig.get("steam", "a.sav").as_deref(), Some("one, played"));
    assert_eq!(rig.get("steam", "new.sav").as_deref(), Some("new"));
    assert_eq!(rig.get("game", "late.sav"), None);
    assert_eq!(rig.backed_up(), ["one"], "the replaced save is kept");
    // The next launch brings the late one in, without a question.
    assert!(!rig.plan().needs_choice);
    assert_eq!(rig.apply(None, true), copied(1, 0));
    assert_eq!(rig.apply(None, true), copied(0, 0));
}

#[test]
fn a_save_from_another_computer_replaces_the_unchanged_one() {
    let rig = Rig::synced();
    rig.put("steam", "a.sav", "newer");
    assert!(!rig.plan().needs_choice);
    assert_eq!(rig.apply(None, true), copied(1, 0));
    assert_eq!(rig.get("game", "a.sav").as_deref(), Some("newer"));
}

/// The sync after play was missed (a quit): the launch after it sends the save out, and does not overwrite it.
#[test]
fn a_missed_sync_is_made_up_at_the_next_launch() {
    let rig = Rig::synced();
    rig.put("game", "a.sav", "played");
    assert!(!rig.plan().needs_choice);
    assert_eq!(rig.apply(None, true), copied(0, 1));
    assert_eq!(rig.get("steam", "a.sav").as_deref(), Some("played"));
}

#[test]
fn a_clash_waits_for_the_player_and_keeps_the_other_copy() {
    for (choice, winner, loser) in [
        (Choice::Steam, "steam's", "game's"),
        (Choice::Game, "game's", "steam's"),
    ] {
        let rig = Rig::synced();
        rig.put("steam", "a.sav", "steam's");
        rig.put("game", "a.sav", "game's");
        assert!(rig.plan().needs_choice);
        rig.apply(None, true);
        assert_eq!(rig.get("steam", "a.sav").as_deref(), Some("steam's"));
        assert_eq!(rig.get("game", "a.sav").as_deref(), Some("game's"));
        assert!(rig.plan().needs_choice, "still open");
        rig.apply(Some(choice), true);
        for side in ["steam", "game"] {
            assert_eq!(rig.get(side, "a.sav").as_deref(), Some(winner));
        }
        assert_eq!(rig.backed_up(), [loser]);
        assert!(!rig.plan().needs_choice);
    }
}

#[test]
fn a_first_sync_with_saves_on_both_sides_asks_unless_they_are_the_same() {
    let rig = Rig::new();
    rig.put("steam", "a.sav", "one");
    rig.put("game", "a.sav", "one");
    assert!(!rig.plan().needs_choice);
    // No name in both, and still two sets of saves.
    rig.put("game", "b.sav", "other");
    assert!(rig.plan().needs_choice);
    // Nothing in the cloud yet: this Mac's saves go out, as Steam itself would send them.
    let rig = Rig::new();
    rig.put("game", "b.sav", "other");
    assert!(!rig.plan().needs_choice);
    assert_eq!(rig.apply(None, true), copied(0, 1));
}

#[test]
fn a_deleted_save_is_not_deleted_elsewhere_and_does_not_come_back() {
    for (side, other) in [("game", "steam"), ("steam", "game")] {
        let rig = Rig::synced();
        for name in ["b.sav", "c.sav"] {
            rig.put("steam", name, name);
        }
        rig.apply(None, true);
        rig.remove(side, "b.sav");
        assert!(!rig.plan().needs_choice);
        assert_eq!(rig.apply(None, true), copied(0, 0));
        assert_eq!(rig.get(side, "b.sav"), None);
        assert_eq!(rig.get(other, "b.sav").as_deref(), Some("b.sav"));
    }
}

/// A reinstall empties the bottle: that is not a player who deleted every save.
#[test]
fn an_empty_bottle_gets_every_save_again() {
    let rig = Rig::synced();
    rig.remove("game", "a.sav");
    assert!(!rig.plan().needs_choice);
    assert_eq!(rig.apply(None, true), copied(1, 0));
}

#[test]
fn another_account_never_gets_these_saves_without_a_question() {
    let rig = Rig::synced();
    rig.put("game", "b.sav", "played");
    assert!(!rig.plan().needs_choice);
    assert!(rig.plan_for("2").unwrap().needs_choice);
    rig.remove("steam", "a.sav");
    assert!(rig.plan_for("2").unwrap().needs_choice);
}

#[test]
fn a_cancelled_or_failed_copy_changes_nothing_and_leaves_no_temporary_file() {
    let rig = Rig::synced();
    rig.put("steam", "a.sav", "newer");
    rig.put("steam", "b.sav", "two");
    let asked = std::cell::Cell::new(0);
    let second = || {
        asked.set(asked.get() + 1);
        asked.get() > 1
    };
    let done = rig
        .plan()
        .apply(None, true, &rig.backups(), &rig.record(), &second);
    assert!(done.is_err());
    // A save that changed after it was compared.
    let plan = rig.plan();
    rig.put("steam", "b.sav", "changed since");
    assert!(plan
        .apply(None, true, &rig.backups(), &rig.record(), &|| false)
        .is_err());
    assert_eq!(rig.get("game", "a.sav").as_deref(), Some("one"));
    assert_eq!(fs::read_dir(rig.side("game")).unwrap().count(), 1);
}

#[test]
fn links_are_not_followed_and_a_rule_that_names_too_much_is_refused() {
    let rig = Rig::new();
    rig.put("steam", "a.sav", "one");
    let outside = rig.dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("x.sav"), "outside").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, rig.side("steam").join("link")).unwrap();
        std::os::unix::fs::symlink(outside.join("x.sav"), rig.side("steam").join("l.sav")).unwrap();
    }
    assert_eq!(rig.apply(None, true), copied(1, 0));
    let mut full = (MAX_FILES, 0);
    assert!(walk(&rig.rule, &rig.side("steam"), &mut full).is_err());
}

#[test]
fn old_backups_go_and_the_ones_from_a_choice_stay() {
    let rig = Rig::new();
    let root = rig.backups().root;
    for n in 0..KEPT_BACKUPS + 2 {
        fs::create_dir_all(root.join(format!("{n:013}"))).unwrap();
    }
    fs::create_dir_all(root.join("0000000000000-choice")).unwrap();
    fs::create_dir_all(root.join("mine")).unwrap();
    rig.backups().prune();
    assert_eq!(fs::read_dir(&root).unwrap().count(), KEPT_BACKUPS + 2);
    assert!(!root.join("0000000000001").exists());
    assert!(root.join("0000000000002").exists());
    assert!(root.join("0000000000000-choice").exists());
}
