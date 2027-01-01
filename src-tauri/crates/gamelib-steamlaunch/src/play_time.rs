//! The play time shown for a Steam game, read again after the game ends (quick 261230-tdo).
//!
//! The library entry's `extra.steamPlaytimeMinutes` and `extra.steamLastPlayed` come from a Refresh. The Steam client keeps
//! both for its user in `localconfig.vdf` too, so after a game they are read from there: a file read, no Steam logon. The file is
//! the one of GameLib's own account; when Steam runs another account nothing in it changes.
//!
//! **When.** [`GameEnds`] hears every status frame, so an end counts whichever route the game was started by. Steam writes the
//! file some time after the game ends (how long is not measured), and may write `LastPlayed` before `Playtime`, so
//! [`read_after_end`] looks a fixed number of times over ten minutes and does not stop at the first change. A look at a file
//! that did not change reads its size and time only: the file can be tens of MiB.
//!
//! **Shutdown.** The looks run on the caller's thread and end when the clock says GameLib is quitting.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use gamelib_steamfiles::readers::{localconfig_path_for, read_localconfig_playtime, LocalPlaytime};
use serde_json::Value;

use crate::launch_miss::steam_root;
use crate::ports::{Clock, LaunchCtx};
use crate::stop::GAME_STATUS_UPDATE;

/// The waits before each look: 5, 15, 30, 60, 120, 300 and 600 s after the end.
pub const LOOKS: [Duration; 7] = [
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(15),
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(180),
    Duration::from_secs(300),
];

#[derive(Default)]
struct Seen {
    playing: HashSet<u32>,
    /// How often each game has ended: the looks of an earlier end stop at a later one.
    ends: HashMap<u32, u64>,
}

/// The Steam games that are running, by the status frames sent for them.
#[derive(Default)]
pub struct GameEnds(Mutex<Seen>);

/// One end of a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameEnd {
    pub app_id: u32,
    nth: u64,
}

impl GameEnds {
    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Notes one frame to the renderer; the end of a game when it is one. A `done` with no `playing` before it is not: an
    /// install, an update and a launch that came to nothing send one too.
    pub fn note(&self, channel: &str, args: &[Value]) -> Option<GameEnd> {
        if channel != GAME_STATUS_UPDATE {
            return None;
        }
        let frame = args.first()?;
        let text = |key: &str| frame.get(key).and_then(Value::as_str);
        if text("runner") != Some("steam") {
            return None;
        }
        let app_id: u32 = text("appName")?.parse().ok()?;
        let mut seen = self.seen();
        match text("status")? {
            "playing" => {
                seen.playing.insert(app_id);
                None
            }
            "done" if seen.playing.remove(&app_id) => {
                let nth = seen.ends.entry(app_id).or_default();
                *nth += 1;
                Some(GameEnd { app_id, nth: *nth })
            }
            _ => None,
        }
    }

    /// Whether the game is shown as playing: the last of its `playing` and `done` frames was `playing`.
    pub fn is_playing(&self, app_id: &str) -> bool {
        app_id
            .parse()
            .is_ok_and(|id: u32| self.seen().playing.contains(&id))
    }

    /// Whether the game has not ended again since `end`.
    pub fn is_latest(&self, end: GameEnd) -> bool {
        self.seen().ends.get(&end.app_id) == Some(&end.nth)
    }
}

/// The `localconfig.vdf` of GameLib's own account `own_id` under the Steam root of the settings.
pub fn local_config(ctx: &LaunchCtx, own_id: Option<u64>) -> Option<PathBuf> {
    localconfig_path_for(Path::new(&steam_root(ctx)?), own_id?)
}

/// Looks at `file` after each of [`LOOKS`] and hands `apply` what it says of `app_id`, each time the file changed, for as long
/// as `wanted`. Blocks.
pub fn read_after_end(
    clock: &dyn Clock,
    file: &Path,
    app_id: u32,
    wanted: &dyn Fn() -> bool,
    apply: &dyn Fn(LocalPlaytime),
) {
    let mut read = None;
    for wait in LOOKS {
        if !clock.sleep(wait) || !wanted() {
            return;
        }
        // Taken before the read: a write during it is a change at the next look.
        let now = std::fs::metadata(file)
            .ok()
            .map(|file| (file.len(), file.modified().ok()));
        if now.is_none() || now == read {
            continue;
        }
        read = now;
        if let Some(found) = read_localconfig_playtime(file).get(&app_id) {
            apply(*found);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use serde_json::json;

    use super::*;

    fn frame(app: &str, runner: &str, status: &str) -> Vec<Value> {
        vec![json!({ "appName": app, "runner": runner, "status": status })]
    }

    #[test]
    fn a_game_ends_when_it_was_playing_and_only_once() {
        let ends = GameEnds::default();
        let note = |app, runner, status| {
            ends.note(GAME_STATUS_UPDATE, &frame(app, runner, status))
                .map(|end| end.app_id)
        };
        // An install's `done`, a launch that came to nothing, another store.
        assert_eq!(note("70", "steam", "done"), None);
        assert_eq!(note("70", "steam", "launching"), None);
        assert_eq!(note("70", "steam", "done"), None);
        assert_eq!(note("70", "gog", "playing"), None);
        assert_eq!(note("70", "steam", "playing"), None);
        assert_eq!(note("80", "steam", "done"), None);
        assert_eq!(note("70", "steam", "done"), Some(70));
        assert_eq!(note("70", "steam", "done"), None);
        assert_eq!(
            ends.note("progressUpdate", &frame("70", "steam", "playing")),
            None
        );
    }

    #[test]
    fn a_game_is_playing_until_its_done_whatever_else_is_sent() {
        let ends = GameEnds::default();
        let note = |status| {
            ends.note(GAME_STATUS_UPDATE, &frame("70", "steam", status));
        };
        assert!(!ends.is_playing("70"));
        note("playing");
        note("uninstalling");
        assert!(ends.is_playing("70"));
        assert!(!ends.is_playing("7") && !ends.is_playing("x"));
        note("done");
        assert!(!ends.is_playing("70"));
    }

    #[test]
    fn a_later_end_takes_over_the_looks_of_an_earlier_one() {
        let ends = GameEnds::default();
        let play = || {
            ends.note(GAME_STATUS_UPDATE, &frame("70", "steam", "playing"));
            ends.note(GAME_STATUS_UPDATE, &frame("70", "steam", "done"))
                .unwrap()
        };
        let first = play();
        assert!(ends.is_latest(first));
        let second = play();
        assert!(!ends.is_latest(first) && ends.is_latest(second));
    }

    /// Steam, writing `writes[n]` during the nth wait; the clock ends with the last of them when `quits`.
    struct Steam {
        file: PathBuf,
        writes: Vec<Option<(i64, i64)>>,
        waits: AtomicUsize,
        quits: bool,
    }

    impl Clock for Steam {
        fn now_ms(&self) -> u64 {
            0
        }
        fn sleep(&self, _duration: Duration) -> bool {
            let n = self.waits.fetch_add(1, Ordering::SeqCst);
            if let Some(Some((minutes, last))) = self.writes.get(n) {
                let text = format!(
                    "\"UserLocalConfigStore\"{{\"Software\"{{\"Valve\"{{\"Steam\"{{\"apps\"{{\"70\"{{\"Playtime\" \"{minutes}\" \"LastPlayed\" \"{last}\"}}}}}}}}}}}}"
                );
                std::fs::write(&self.file, text).unwrap();
            }
            !self.quits || n < self.writes.len()
        }
    }

    fn found(writes: Vec<Option<(i64, i64)>>, quits: bool) -> (Vec<(i64, i64)>, usize) {
        let dir = tempfile::tempdir().unwrap();
        let steam = Steam {
            file: dir.path().join("localconfig.vdf"),
            writes,
            waits: AtomicUsize::new(0),
            quits,
        };
        let applied = Mutex::new(Vec::new());
        read_after_end(&steam, &steam.file, 70, &|| true, &|time| {
            applied
                .lock()
                .unwrap()
                .push((time.playtime_minutes.unwrap(), time.last_played.unwrap()));
        });
        let applied = applied.into_inner().unwrap();
        (applied, steam.waits.load(Ordering::SeqCst))
    }

    #[test]
    fn a_play_time_steam_writes_late_is_still_read() {
        // LastPlayed first, Playtime two looks later; nothing is read twice.
        let writes = vec![None, Some((9, 100)), None, Some((123, 100))];
        assert_eq!(
            found(writes, false),
            (vec![(9, 100), (123, 100)], LOOKS.len())
        );
    }

    #[test]
    fn a_missing_file_and_a_quit_end_quietly() {
        assert_eq!(found(Vec::new(), false), (Vec::new(), LOOKS.len()));
        assert_eq!(found(vec![Some((9, 100))], true), (vec![(9, 100)], 2));
    }
}
