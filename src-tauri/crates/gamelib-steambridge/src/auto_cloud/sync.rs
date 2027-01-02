//! Compares the two copies of a game's saves and copies what changed.
//!
//! One copy is in the folder Mac Steam syncs, the other where the bridged game reads and writes. The record of the
//! last sync tells which side changed since. **Nothing is ever deleted**: a file missing on one side after a sync was
//! removed there, so it is neither removed on the other side nor put back. A file is backed up before it is replaced.
//! When both sides changed the player decides ([`Choice`]); GameLib never does.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, FileTimes};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::rules::{matches_pattern, SaveFolder};
use crate::clone::fs::guarded_remove;

/// More files or bytes than this is not a save folder but a rule that names too much: nothing is copied.
const MAX_FILES: usize = 50_000;
const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_DEPTH: usize = 32;
/// How many ordinary backups a game keeps. The ones from a player's choice are kept for good.
const KEPT_BACKUPS: usize = 10;
/// Steam's own marker in a synced folder.
const STEAM_MARKER: &str = "steam_autocloud.vdf";
const TEMP_PREFIX: &str = ".gamelib-save-";

/// A save folder with both places resolved.
#[derive(Clone, Debug)]
pub struct Folder {
    pub rule: SaveFolder,
    pub steam: PathBuf,
    pub game: PathBuf,
}

/// One side's file as last seen.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Seen {
    size: u64,
    mtime_ns: u64,
}

/// A file at the last sync: its content, the same on both sides then, and how each side looked.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Synced {
    sha256: String,
    steam: Seen,
    game: Seen,
}

/// Whose saves a record is about. A reinstalled game starts with blank saves, and another account has its own: neither
/// may pass for a change to the saves of the record.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Owner {
    pub steam_id: String,
    /// The bottle and the install folder, as the file system knows them.
    pub install: String,
}

/// The record of a game's last sync.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Base {
    /// The Steam account and the install the saves were synced for.
    pub owner: Owner,
    pub files: BTreeMap<String, Synced>,
    /// Files on one side only that the player's choice left there, by their content then. They stay until they change.
    pub left: BTreeMap<String, String>,
}

impl Base {
    /// The stored record; an absent or unreadable one is a game that never synced, which asks before it replaces.
    pub fn read(path: &Path) -> Base {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let temp = path.with_extension("tmp");
        fs::write(&temp, serde_json::to_vec(self)?)?;
        fs::rename(temp, path)
    }
}

/// Which copy the player keeps when both changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The saves from Steam Cloud.
    Steam,
    /// The saves of the bridged game on this Mac.
    Game,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Same,
    ToGame,
    ToSteam,
    Clash,
    /// Missing on one side since the last sync, and unchanged on the other.
    Leave,
}

/// What one file needs, from its content on each side and at the last sync.
fn step(steam: Option<&str>, game: Option<&str>, base: Option<&str>) -> Step {
    match (steam, game) {
        (Some(s), Some(g)) if s == g => Step::Same,
        (Some(s), Some(g)) => match base {
            Some(b) if b == g => Step::ToGame,
            Some(b) if b == s => Step::ToSteam,
            _ => Step::Clash,
        },
        (Some(s), None) if base != Some(s) => Step::ToGame,
        (None, Some(g)) if base != Some(g) => Step::ToSteam,
        _ => Step::Leave,
    }
}

#[derive(Clone, Debug)]
struct Side {
    path: PathBuf,
    found: Option<(Seen, String)>,
}

impl Side {
    fn sha(&self) -> Option<&str> {
        self.found.as_ref().map(|(_, sha)| sha.as_str())
    }
}

#[derive(Clone, Debug)]
struct Entry {
    steam: Side,
    game: Side,
    step: Step,
}

/// The comparison of one game's two copies.
#[derive(Debug)]
pub struct Plan {
    entries: BTreeMap<String, Entry>,
    base: Base,
    /// The player has to choose before anything is copied.
    pub needs_choice: bool,
}

fn seen(meta: &fs::Metadata) -> io::Result<Seen> {
    let since = meta
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Ok(Seen {
        size: meta.len(),
        mtime_ns: u64::try_from(since.as_nanos()).unwrap_or(u64::MAX),
    })
}

/// Whether to give up: a Stop, a quit or a time limit.
pub type Cancelled<'a> = &'a dyn Fn() -> bool;

fn go_on(cancelled: Cancelled) -> io::Result<()> {
    if cancelled() {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

fn sha256(path: &Path, cancelled: Cancelled) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        go_on(cancelled)?;
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// `path`'s file, `None` when it is missing or not a plain file (a link is never followed). Content already known
/// for the same size and time is not read again.
fn look(
    path: &Path,
    known: Option<(&Seen, &str)>,
    cancelled: Cancelled,
) -> io::Result<Option<(Seen, String)>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let seen = seen(&meta)?;
    let sha = match known {
        Some((at, sha)) if *at == seen => sha.to_string(),
        _ => sha256(path, cancelled)?,
    };
    Ok(Some((seen, sha)))
}

fn fits(rule: &SaveFolder, name: &str) -> bool {
    if name.eq_ignore_ascii_case(STEAM_MARKER) || name.starts_with(TEMP_PREFIX) {
        return false;
    }
    if matches_pattern(&rule.pattern, name) {
        return true;
    }
    // `half-life-001.tga` goes with `half-life-001.sav`.
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    let own = rule.pattern.rsplit_once('.').map_or("", |(_, ext)| ext);
    rule.siblings.iter().any(|s| s.eq_ignore_ascii_case(ext))
        && matches_pattern(&rule.pattern, &format!("{stem}.{own}"))
}

/// The files of `root` a rule names, as paths relative to it. A temporary file an earlier copy left behind (GameLib was
/// killed) is removed, so Steam does not upload it.
fn walk(
    rule: &SaveFolder,
    root: &Path,
    limits: &mut (usize, u64),
    cancelled: Cancelled,
) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    let mut open = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((dir, prefix, depth)) = open.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if depth == 0 && e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for entry in entries {
            go_on(cancelled)?;
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                return Err(io::Error::other("a file name is not text"));
            };
            let meta = entry.metadata()?;
            if meta.is_dir() && rule.recursive {
                if depth >= MAX_DEPTH {
                    return Err(io::Error::other("the folder is too deep"));
                }
                open.push((entry.path(), format!("{prefix}{name}/"), depth + 1));
            } else if meta.is_file() && name.starts_with(TEMP_PREFIX) {
                let _ = fs::remove_file(entry.path());
            } else if meta.is_file() && fits(rule, &name) {
                limits.0 += 1;
                limits.1 += meta.len();
                if limits.0 > MAX_FILES || limits.1 > MAX_BYTES {
                    return Err(io::Error::other("too much to be a save folder"));
                }
                names.push(format!("{prefix}{name}"));
            }
        }
    }
    Ok(names)
}

/// The files a comparison already read, so the next one of the same launch reads only what changed since.
pub type AlreadyRead = HashMap<PathBuf, (Seen, String)>;

/// Compares both copies. `owner` is the signed-in account and the present install; a record of another one is not used,
/// and its saves are never sent on without asking.
pub fn plan(
    folders: &[Folder],
    base: Base,
    owner: &Owner,
    read: &mut AlreadyRead,
    cancelled: Cancelled,
) -> io::Result<Plan> {
    // The Mac's file system ignores case, so a name is known by its lower-case form.
    let mut pairs: HashMap<String, (PathBuf, PathBuf)> = HashMap::new();
    let (mut steam_limits, mut game_limits) = ((0, 0), (0, 0));
    for folder in folders {
        let mut names = walk(&folder.rule, &folder.steam, &mut steam_limits, cancelled)?;
        names.extend(walk(
            &folder.rule,
            &folder.game,
            &mut game_limits,
            cancelled,
        )?);
        for name in names {
            let key = format!(
                "{:?}/{}/{name}",
                folder.rule.steam_root, folder.rule.steam_path
            )
            .to_lowercase();
            pairs
                .entry(key)
                .or_insert_with(|| (folder.steam.join(&name), folder.game.join(&name)));
        }
    }

    let other_account = !base.owner.steam_id.is_empty() && base.owner.steam_id != owner.steam_id;
    let mut entries = BTreeMap::new();
    for (key, (steam, game)) in pairs {
        let known = base.files.get(&key);
        let mut find = |path: &PathBuf, synced: Option<(&Seen, &str)>| {
            let known = read
                .get(path)
                .map(|(at, sha)| (at, sha.as_str()))
                .or(synced);
            let found = look(path, known, cancelled)?;
            if let Some(found) = &found {
                read.insert(path.clone(), found.clone());
            }
            io::Result::Ok(found)
        };
        let steam_found = find(&steam, known.map(|k| (&k.steam, k.sha256.as_str())))?;
        let game_found = find(&game, known.map(|k| (&k.game, k.sha256.as_str())))?;
        entries.insert(
            key,
            Entry {
                steam: Side {
                    path: steam,
                    found: steam_found,
                },
                game: Side {
                    path: game,
                    found: game_found,
                },
                step: Step::Leave,
            },
        );
    }

    // An empty side is a new install or a lost folder, not a player who removed every save.
    let any_steam = entries.values().any(|e| e.steam.found.is_some());
    let any_game = entries.values().any(|e| e.game.found.is_some());
    let known = !base.files.is_empty() || !base.left.is_empty();
    let first = !known || base.owner != *owner || !any_steam || !any_game;
    let base = Base {
        owner: owner.clone(),
        ..if first { Base::default() } else { base }
    };
    let mut clash = false;
    let mut only_game = false;
    for (key, entry) in &mut entries {
        let known = base
            .files
            .get(key)
            .map(|k| k.sha256.as_str())
            .or_else(|| base.left.get(key).map(String::as_str));
        entry.step = step(entry.steam.sha(), entry.game.sha(), known);
        clash |= entry.step == Step::Clash;
        only_game |= entry.step == Step::ToSteam;
    }
    // At a first sync two sets of saves may not belong together even when no name is in both.
    let needs_choice = clash || (first && only_game && (any_steam || other_account));
    Ok(Plan {
        entries,
        base,
        needs_choice,
    })
}

/// Copies `from` beside `to`, with its time, and answers the temporary file. Fails when the source changed meanwhile.
fn stage(from: &Side, to: &Path, index: usize, cancelled: Cancelled) -> io::Result<PathBuf> {
    let (at, sha) = from.found.as_ref().ok_or(io::ErrorKind::NotFound)?;
    let parent = to.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!("{TEMP_PREFIX}{}-{index}", std::process::id()));
    let copied = (|| {
        fs::copy(&from.path, &temp)?;
        let modified = fs::metadata(&from.path)?.modified()?;
        File::options()
            .write(true)
            .open(&temp)?
            .set_times(FileTimes::new().set_modified(modified))?;
        if sha256(&temp, cancelled)? != *sha || seen(&fs::metadata(&from.path)?)? != *at {
            return Err(io::Error::other("a save changed while it was copied"));
        }
        Ok(())
    })();
    if let Err(e) = copied {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    Ok(temp)
}

/// Where replaced files go.
pub struct Backups {
    /// The game's own backup folder.
    pub root: PathBuf,
}

impl Backups {
    /// A new folder for one sync. The name of one from a player's choice ends in `-choice`.
    fn folder(&self, chosen: bool) -> PathBuf {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        self.root
            .join(format!("{ms:013}{}", if chosen { "-choice" } else { "" }))
    }

    /// Removes the oldest ordinary backups. Only folders this module named are counted.
    fn prune(&self) {
        let Ok(entries) = fs::read_dir(&self.root) else {
            return;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.len() == 13 && n.bytes().all(|b| b.is_ascii_digit()))
            .collect();
        names.sort();
        let extra = names.len().saturating_sub(KEPT_BACKUPS);
        let Some(root) = self.root.to_str() else {
            return;
        };
        for name in &names[..extra] {
            if let Some(backup) = self.root.join(name).to_str() {
                // One that stays is tried again after the next sync.
                guarded_remove(root, backup);
            }
        }
    }
}

/// How many files went each way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Copied {
    pub to_game: usize,
    pub to_steam: usize,
}

impl Plan {
    /// Makes `choice` win everywhere: over a clash, and over a change only the other copy has.
    fn follow(&mut self, choice: Choice) {
        for (key, entry) in &mut self.entries {
            let (chosen, other, wins) = match choice {
                Choice::Steam => (&entry.steam, &entry.game, Step::ToGame),
                Choice::Game => (&entry.game, &entry.steam, Step::ToSteam),
            };
            if matches!(entry.step, Step::Same | Step::Leave) || entry.step == wins {
                continue;
            }
            if chosen.found.is_some() {
                entry.step = wins;
            } else if let Some((_, sha)) = &other.found {
                self.base.left.insert(key.clone(), sha.clone());
                entry.step = Step::Leave;
            }
        }
    }

    /// Copies what changed and writes the record at `record`. With a `choice` the chosen copy wins for every file that
    /// differs, and a file only the other copy has stays where it is: nothing of that copy goes across. Without one a
    /// clash is left alone. `to_game` false is the sync after play: only the game's changes go out.
    ///
    /// Every copy is staged first, so a failure while copying changes nothing. `cancelled` is asked between files,
    /// before the first is replaced.
    pub fn apply(
        mut self,
        choice: Option<Choice>,
        to_game: bool,
        backups: &Backups,
        record: &Path,
        cancelled: Cancelled,
    ) -> io::Result<Copied> {
        if let Some(choice) = choice {
            self.follow(choice);
        }
        let backup = backups.folder(choice.is_some());
        let mut staged: Vec<(String, bool, PathBuf)> = Vec::new();
        let result = (|| {
            for (index, (key, entry)) in self.entries.iter().enumerate() {
                let into_game = match entry.step {
                    Step::ToGame if to_game => true,
                    Step::ToSteam => false,
                    _ => continue,
                };
                go_on(cancelled)?;
                let (from, to) = if into_game {
                    (&entry.steam, &entry.game)
                } else {
                    (&entry.game, &entry.steam)
                };
                staged.push((
                    key.clone(),
                    into_game,
                    stage(from, &to.path, index, cancelled)?,
                ));
                if to.found.is_some() {
                    let side = if into_game { "game" } else { "steam" };
                    let kept = backup.join(side).join(key);
                    fs::create_dir_all(kept.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
                    fs::copy(&to.path, kept)?;
                }
            }
            // A game or Steam that wrote meanwhile keeps what it wrote.
            for (key, into_game, _) in &staged {
                let entry = &self.entries[key];
                let to = if *into_game {
                    &entry.game
                } else {
                    &entry.steam
                };
                let now = match fs::symlink_metadata(&to.path) {
                    Ok(meta) => Some(seen(&meta)?),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                    Err(e) => return Err(e),
                };
                if now.as_ref() != to.found.as_ref().map(|(at, _)| at) {
                    return Err(io::Error::other("a save changed before it was replaced"));
                }
            }
            go_on(cancelled)
        })();
        if let Err(e) = result {
            for (_, _, temp) in &staged {
                let _ = fs::remove_file(temp);
            }
            return Err(e);
        }

        let mut copied = Copied::default();
        let mut failed = None;
        for (key, into_game, temp) in staged {
            let Some(entry) = self.entries.get_mut(&key) else {
                continue;
            };
            let (from, to) = if into_game {
                (&entry.steam, &mut entry.game)
            } else {
                (&entry.game, &mut entry.steam)
            };
            let put = fs::rename(&temp, &to.path).and_then(|()| seen(&fs::metadata(&to.path)?));
            match put {
                Ok(at) => {
                    to.found = from.found.as_ref().map(|(_, sha)| (at, sha.clone()));
                    entry.step = Step::Same;
                    if into_game {
                        copied.to_game += 1;
                    } else {
                        copied.to_steam += 1;
                    }
                }
                Err(e) => {
                    let _ = fs::remove_file(&temp);
                    failed = Some(e);
                }
            }
        }

        // What did not go through keeps its old entry, so the next sync sees it as it was.
        for (key, entry) in &self.entries {
            if let (Step::Same, Some((steam, sha)), Some((game, _))) =
                (entry.step, &entry.steam.found, &entry.game.found)
            {
                self.base.left.remove(key);
                self.base.files.insert(
                    key.clone(),
                    Synced {
                        sha256: sha.clone(),
                        steam: steam.clone(),
                        game: game.clone(),
                    },
                );
            }
        }
        self.base.write(record)?;
        backups.prune();
        match failed {
            Some(e) => Err(e),
            None => Ok(copied),
        }
    }
}

#[cfg(test)]
mod tests;
