//! The per-bottle shared-redist ledger (`<bottle>/gamelib-shared-redists.json`, 95.1-06, SC1): the Rust twin of
//! `readLedger`, `writeLedger` and the `Ledger` type of `sharedRedistInstall.ts`.
//!
//! The ledger records, per bottle, which installscript entries ran at which manifest GID, which timed out or
//! keep failing, which the containment rules rejected, which still owe their HasRunKey mark, whether the bottle
//! may be on Wine's null display driver, and when the whole pass last settled. It is a versioned bottle file:
//! `steam_bridge/shared-redists`, version 1.
//!
//! Reading ([`read_ledger`]). The version gate runs first, in process (`gamelib_store::version_gate`, which
//! replaces the `store_version_gate` round trip the TypeScript made): a ledger a newer GameLib wrote answers
//! `None`, and the caller skips the whole pass. A file that cannot be decoded is copied aside with
//! `write_pre_migration_backup` (replacing `store_backup_file`) and the pass starts from an empty ledger; a
//! backup that cannot be written answers `None` too, so an unread ledger is never overwritten (T-95.1-11). A
//! missing file is an empty ledger.
//!
//! Decoding ([`decode_ledger`]) is the TypeScript reader's, member for member: `version` must be the number 1
//! and `done` and `timedOut` string records, or the file is unreadable; `failures` keeps its well-formed
//! entries; `rejected` and `markPending` are empty unless they are string records; `displayDriver` and
//! `settled` are absent unless well formed. Two deliberate differences, both toward not losing a file: a read
//! failure other than "not found" answers `None` (the TypeScript started empty and the next write replaced a
//! file it could not read), and a `settled` holding non-string list entries or members the TypeScript never
//! wrote reads as absent (the pass runs again) rather than being carried raw. No back-compat: a shape the
//! TypeScript never wrote is unreadable, not migrated.
//!
//! Encoding ([`encode_ledger`]) is `JSON.stringify({ ...ledger, version }, null, 2)`, member order included,
//! through the store crate's own `JSON.stringify` writer.
//!
//! Writing ([`write_ledger`]). The bottle folder must exist: a write never creates it, so a pass that outlives a
//! removal of its bottle cannot bring the folder back (95.1 IN-05; the TypeScript's `mkdir` is deliberately not
//! carried over). The real parent of the ledger path must resolve inside the bottle
//! (`parent_is_within_bottle`, or be the bottle directory itself, which is where the ledger lives), and the
//! bytes go through [`write_bytes_atomically`]: a same-directory exclusive temp, then a rename, so a crash
//! never tears the file and a directory link inside the bottle cannot redirect it (T-95.1-10). The caller holds
//! the per-bottle lock, so two writers never share the temp name. A ledger a newer build wrote is never
//! overwritten.
//!
//! Secret hygiene (T-28-04): a log line carries a reason word only, never a path or a ledger key.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::time::SystemTime;

use gamelib_store::backup::write_pre_migration_backup;
use gamelib_store::json::{parse, to_settings_bytes, Json, Num, Obj};
use gamelib_store::version_gate::{version_gate, GateState};

use crate::originals::{parent_is_within_bottle, write_bytes_atomically};

/// The ledger's file name, inside the bottle directory.
pub const LEDGER_FILE: &str = "gamelib-shared-redists.json";

/// The version chain the gate checks the ledger against.
pub const LEDGER_CHAIN: &str = "steam_bridge/shared-redists";

/// `BOTTLE_FILE_VERSION`: the `version` the ledger is stamped with.
pub const LEDGER_VERSION: u32 = 1;

/// A string-keyed map that keeps the order a JS object would: a key already present keeps its place and takes
/// the new value, a new key goes last, a removed key leaves the rest in order. Ledger keys always hold a `|`,
/// so none is an integer-like key (which JS would sort first).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderedMap<V> {
    entries: Vec<(String, V)>,
}

impl<V> Default for OrderedMap<V> {
    fn default() -> Self {
        OrderedMap {
            entries: Vec::new(),
        }
    }
}

impl<V> OrderedMap<V> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&V> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.iter().any(|(k, _)| k == key)
    }

    /// `map[key] = value`: returns the replaced value, if any.
    pub fn insert(&mut self, key: impl Into<String>, value: V) -> Option<V> {
        let key = key.into();
        match self.entries.iter_mut().find(|(k, _)| *k == key) {
            Some((_, slot)) => Some(std::mem::replace(slot, value)),
            None => {
                self.entries.push((key, value));
                None
            }
        }
    }

    /// `delete map[key]`.
    pub fn remove(&mut self, key: &str) -> Option<V> {
        let at = self.entries.iter().position(|(k, _)| k == key)?;
        Some(self.entries.remove(at).1)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }
}

/// `FailureRecord`: consecutive failures of one entry at one manifest GID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailureRecord {
    /// The manifest GID the failures were counted against; a new GID starts from zero.
    pub gid: String,
    /// A positive integer.
    pub count: u64,
    /// ISO time of the last failure.
    pub at: String,
}

/// `displayDriver`: present while the bottle may be on Wine's null display driver (quick 261027-nd3). Written
/// before the switch, cleared only after a verified restore plus session end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayDriver {
    /// The Graphics value to put back, `None` when it was absent.
    pub prior: Option<String>,
    pub at: String,
}

/// `settled`: the pass that left nothing to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settled {
    pub opt_in: Vec<String>,
    pub depot_ids: Vec<String>,
    pub skipped: Vec<String>,
    /// Ledger keys policy-rejected at settle time (informational).
    pub rejected: Option<Vec<String>>,
    pub at: String,
}

/// `Ledger`, without `version`: every ledger this build reads or writes is [`LEDGER_VERSION`].
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Ledger {
    /// ledgerKey -> manifest GID of the depot that was run.
    pub done: OrderedMap<String>,
    /// ledgerKey -> ISO time the entry's last failure was a timeout (not done).
    pub timed_out: OrderedMap<String>,
    /// ledgerKey -> consecutive failures at one GID (not done).
    pub failures: OrderedMap<FailureRecord>,
    /// ledgerKey -> GID whose entry the containment rules rejected (not done).
    pub rejected: OrderedMap<String>,
    /// ledgerKey -> GID of a done entry whose HasRunKey mark could not be written (IN-01). The installer is
    /// not re-run; the mark is retried each launch and the ledger does not settle until it is written.
    pub mark_pending: OrderedMap<String>,
    pub display_driver: Option<DisplayDriver>,
    pub settled: Option<Settled>,
}

impl Ledger {
    /// `emptyLedger()`.
    pub fn empty() -> Ledger {
        Ledger::default()
    }
}

// ---------------------------------------------------------------------------------------------
// Decode
// ---------------------------------------------------------------------------------------------

/// `isStringRecord`: an object, never an array or null, every value a string.
fn string_record(v: &Json) -> Option<OrderedMap<String>> {
    let obj = v.as_object()?;
    let mut out = OrderedMap::new();
    for (k, val) in obj.iter() {
        out.insert(k.clone(), val.as_str()?.to_string());
    }
    Some(out)
}

/// A JS number that is an integer.
fn integer_of(v: &Json) -> Option<f64> {
    let f = v.as_f64()?;
    (f.is_finite() && f.fract() == 0.0).then_some(f)
}

/// `isFailureRecord`.
fn failure_record(v: &Json) -> Option<FailureRecord> {
    let obj = v.as_object()?;
    let gid = obj.get("gid")?.as_str()?.to_string();
    let count = integer_of(obj.get("count")?)?;
    let at = obj.get("at")?.as_str()?.to_string();
    if count <= 0.0 {
        return None;
    }
    Some(FailureRecord {
        gid,
        count: count as u64,
        at,
    })
}

/// `readFailures`: an absent or malformed bucket reads as empty, a malformed entry is dropped.
fn failures_of(v: Option<&Json>) -> OrderedMap<FailureRecord> {
    let mut out = OrderedMap::new();
    if let Some(obj) = v.and_then(Json::as_object) {
        for (k, f) in obj.iter() {
            if let Some(rec) = failure_record(f) {
                out.insert(k.clone(), rec);
            }
        }
    }
    out
}

fn string_list(v: &Json) -> Option<Vec<String>> {
    v.as_array()?
        .iter()
        .map(|s| s.as_str().map(str::to_string))
        .collect()
}

fn display_driver_of(v: Option<&Json>) -> Option<DisplayDriver> {
    let obj = v?.as_object()?;
    let prior = match obj.get("prior")? {
        Json::Null => None,
        Json::Str(s) => Some(s.clone()),
        _ => return None,
    };
    let at = obj.get("at")?.as_str()?.to_string();
    Some(DisplayDriver { prior, at })
}

fn settled_of(v: Option<&Json>) -> Option<Settled> {
    let obj = v?.as_object()?;
    Some(Settled {
        opt_in: string_list(obj.get("optIn")?)?,
        depot_ids: string_list(obj.get("depotIds")?)?,
        skipped: string_list(obj.get("skipped")?)?,
        rejected: obj.get("rejected").and_then(string_list),
        at: obj.get("at")?.as_str()?.to_string(),
    })
}

/// `ledgerVersionOf`: a non-negative integer `version` is itself (clamped to `u32`), anything else is 0.
fn version_of(doc: &Json) -> u32 {
    let Some(obj) = doc.as_object() else {
        return 0;
    };
    match obj.get("version").and_then(integer_of) {
        Some(f) if f >= 0.0 => f.min(f64::from(u32::MAX)) as u32,
        _ => 0,
    }
}

/// The ledger the TypeScript reader built from `bytes`, `None` where it fell through to "unreadable".
pub fn decode_ledger(bytes: &[u8]) -> Option<Ledger> {
    let text = String::from_utf8_lossy(bytes);
    let doc = parse(text.as_bytes()).ok()?;
    let obj = doc.as_object()?;
    if obj.get("version").and_then(Json::as_f64) != Some(f64::from(LEDGER_VERSION)) {
        return None;
    }
    Some(Ledger {
        done: string_record(obj.get("done")?)?,
        timed_out: string_record(obj.get("timedOut")?)?,
        failures: failures_of(obj.get("failures")),
        rejected: obj
            .get("rejected")
            .and_then(string_record)
            .unwrap_or_default(),
        mark_pending: obj
            .get("markPending")
            .and_then(string_record)
            .unwrap_or_default(),
        display_driver: display_driver_of(obj.get("displayDriver")),
        settled: settled_of(obj.get("settled")),
    })
}

// ---------------------------------------------------------------------------------------------
// Encode
// ---------------------------------------------------------------------------------------------

fn string_map_json(map: &OrderedMap<String>) -> Json {
    let mut obj = Obj::new();
    for (k, v) in map.iter() {
        obj.insert_js(k.clone(), Json::Str(v.clone()));
    }
    Json::Obj(obj)
}

fn string_list_json(list: &[String]) -> Json {
    Json::Arr(list.iter().map(|s| Json::Str(s.clone())).collect())
}

/// `JSON.stringify({ ...ledger, version }, null, 2)`: `version`, `done`, `timedOut`, `failures`, `rejected`,
/// `markPending`, then `displayDriver` and `settled` when present, each member in the order the TypeScript
/// builds it. No trailing newline.
pub fn encode_ledger(ledger: &Ledger) -> Vec<u8> {
    let mut failures = Obj::new();
    for (k, f) in ledger.failures.iter() {
        let mut rec = Obj::new();
        rec.insert_js("gid", Json::Str(f.gid.clone()));
        rec.insert_js("count", Json::Num(Num::U(f.count)));
        rec.insert_js("at", Json::Str(f.at.clone()));
        failures.insert_js(k.clone(), Json::Obj(rec));
    }
    let mut root = Obj::new();
    root.insert_js("version", Json::Num(Num::U(u64::from(LEDGER_VERSION))));
    root.insert_js("done", string_map_json(&ledger.done));
    root.insert_js("timedOut", string_map_json(&ledger.timed_out));
    root.insert_js("failures", Json::Obj(failures));
    root.insert_js("rejected", string_map_json(&ledger.rejected));
    root.insert_js("markPending", string_map_json(&ledger.mark_pending));
    if let Some(dd) = &ledger.display_driver {
        let mut obj = Obj::new();
        obj.insert_js("prior", dd.prior.clone().map_or(Json::Null, Json::Str));
        obj.insert_js("at", Json::Str(dd.at.clone()));
        root.insert_js("displayDriver", Json::Obj(obj));
    }
    if let Some(s) = &ledger.settled {
        let mut obj = Obj::new();
        obj.insert_js("optIn", string_list_json(&s.opt_in));
        obj.insert_js("depotIds", string_list_json(&s.depot_ids));
        obj.insert_js("skipped", string_list_json(&s.skipped));
        if let Some(r) = &s.rejected {
            obj.insert_js("rejected", string_list_json(r));
        }
        obj.insert_js("at", Json::Str(s.at.clone()));
        root.insert_js("settled", Json::Obj(obj));
    }
    to_settings_bytes(&Json::Obj(root))
}

// ---------------------------------------------------------------------------------------------
// Read
// ---------------------------------------------------------------------------------------------

/// Copies the unreadable ledger aside (`<name>.v<from>.<stamp>.bak.json`). A file that is gone has nothing to
/// back up. `Err` when the copy could not be made, so a caller that must not discard the only copy can tell.
fn back_up_unreadable(path: &Path, from_version: u32) -> Result<(), ()> {
    match fs::read(path) {
        Ok(bytes) => write_pre_migration_backup(path, from_version, &bytes, SystemTime::now())
            .map(|_| ())
            .map_err(|_| ()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(()),
    }
}

/// What [`read_ledger_noted`] found beside the ledger itself, so a caller that knows the app can log the
/// app-scoped line the TypeScript reader logged (95.1-07). Reason words only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadNote {
    /// A readable ledger, or none on disk.
    Clean,
    /// A newer GameLib wrote the file: the pass is skipped and the file untouched.
    Newer,
    /// The file could not be read at all: the pass is skipped and the file untouched.
    ReadFailed,
    /// The file is unreadable and its backup could not be made: the pass is skipped, the file untouched.
    BackupFailed,
    /// The file was unreadable and was copied aside: the pass starts from an empty ledger.
    UnreadableBackedUp,
}

/// Reads the bottle's ledger. `None` means the ledger must not be touched this launch and the caller skips
/// the whole pass, writing nothing: a newer build's file, a file that cannot be read at all, or an unreadable
/// file whose backup could not be made. A missing file is an empty ledger, as is an unreadable one that was
/// backed up first.
pub fn read_ledger(bottle_dir: &Path) -> Option<Ledger> {
    read_ledger_noted(bottle_dir).0
}

/// [`read_ledger`] and what it found: the note a caller logs against its app id.
pub fn read_ledger_noted(bottle_dir: &Path) -> (Option<Ledger>, ReadNote) {
    let path = bottle_dir.join(LEDGER_FILE);
    if version_gate(&path, LEDGER_CHAIN).state == GateState::Newer {
        log::warn!("steam shared redist ledger: newer_version, pass skipped");
        return (None, ReadNote::Newer);
    }
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return (Some(Ledger::empty()), ReadNote::Clean)
        }
        Err(_) => {
            log::warn!("steam shared redist ledger: read_failed, pass skipped");
            return (None, ReadNote::ReadFailed);
        }
    };
    if let Some(ledger) = decode_ledger(&bytes) {
        return (Some(ledger), ReadNote::Clean);
    }
    let from_version = parse(String::from_utf8_lossy(&bytes).as_bytes())
        .map(|doc| version_of(&doc))
        .unwrap_or(0);
    if back_up_unreadable(&path, from_version).is_err() {
        log::warn!("steam shared redist ledger: backup_failed, pass skipped");
        return (None, ReadNote::BackupFailed);
    }
    log::warn!("steam shared redist ledger: unreadable, starting empty after a backup");
    (Some(Ledger::empty()), ReadNote::UnreadableBackedUp)
}

// ---------------------------------------------------------------------------------------------
// Write
// ---------------------------------------------------------------------------------------------

/// Why a ledger write was refused or failed. Nothing is written outside the bottle in any case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedgerWriteError {
    /// The ledger on disk is from a newer GameLib and is never overwritten.
    Newer,
    /// The bottle folder is not there (removed, or a dangling link). It is never created for a write.
    BottleGone,
    /// The real parent of the ledger path is not inside the bottle (a directory link, or a missing parent).
    OutsideBottle,
    /// The temp write or the rename failed.
    Io(io::ErrorKind),
}

impl LedgerWriteError {
    /// A fixed word naming the failure, safe to log.
    pub fn reason(&self) -> &'static str {
        match self {
            LedgerWriteError::Newer => "newer_version",
            LedgerWriteError::BottleGone => "bottle_gone",
            LedgerWriteError::OutsideBottle => "outside_bottle",
            LedgerWriteError::Io(_) => "io",
        }
    }
}

impl fmt::Display for LedgerWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.reason())
    }
}

impl std::error::Error for LedgerWriteError {}

/// Does the real parent of `path` sit inside `bottle_dir`: strictly inside (`parent_is_within_bottle`), or the
/// bottle directory itself, which is where the ledger lives? A parent that resolves anywhere else, or does not
/// resolve, is refused.
fn parent_resolves_in_bottle(bottle_dir: &Path, path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    if let (Ok(real_parent), Ok(real_bottle)) =
        (fs::canonicalize(parent), fs::canonicalize(bottle_dir))
    {
        if real_parent == real_bottle {
            return true;
        }
    }
    parent_is_within_bottle(bottle_dir, path)
}

/// Writes `ledger` to `path`, a file whose real parent must resolve inside `bottle_dir`. [`write_ledger`] is
/// this with the ledger's own path; the path is a parameter so the containment rule can be held to a parent
/// that is a directory link.
pub fn write_ledger_at(
    bottle_dir: &Path,
    path: &Path,
    ledger: &Ledger,
) -> Result<(), LedgerWriteError> {
    if !parent_resolves_in_bottle(bottle_dir, path) {
        log::warn!("steam shared redist ledger: write refused, outside_bottle");
        return Err(LedgerWriteError::OutsideBottle);
    }
    if version_gate(path, LEDGER_CHAIN).state == GateState::Newer {
        log::warn!("steam shared redist ledger: write refused, newer_version");
        return Err(LedgerWriteError::Newer);
    }
    write_bytes_atomically(path, &encode_ledger(ledger)).map_err(|e| LedgerWriteError::Io(e.kind()))
}

/// `writeLedger`: writes the ledger into an existing bottle directory atomically. A missing bottle is refused
/// [`LedgerWriteError::BottleGone`] and is not created.
pub fn write_ledger(bottle_dir: &Path, ledger: &Ledger) -> Result<(), LedgerWriteError> {
    if !bottle_dir.is_dir() {
        log::warn!("steam shared redist ledger: write refused, bottle_gone");
        return Err(LedgerWriteError::BottleGone);
    }
    write_ledger_at(bottle_dir, &bottle_dir.join(LEDGER_FILE), ledger)
}
