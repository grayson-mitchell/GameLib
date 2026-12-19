//! The Steam arm (98.2-19, D-982-01): `gameMaintenance.moveInstall` and `moveRegisteredSteamGame`, over ports.
//!
//! A move asks the running Mac Steam to CanMoveApp then MoveApp. Steam moves the files, the manifest and the workshop
//! content itself; GameLib copies, writes and deletes nothing. A folder Steam does not list is first registered as a
//! library by the same request. A finished move reconciles install state and then checks that the recorded install path
//! is inside the target library.
//!
//! The destination is not trusted. Every folder check here only reads the disk, and runs before Steam is asked: the folder
//! must exist, be a directory, be writable, be short enough for Steam, neither be, hold nor sit in the current install,
//! not nest with a library, and hold no copy of the game.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use super::{MoveEnd, MoveLevel, MoveLine, MovePorts, MoveRequest};
use crate::files::is_writable;

/// The longest picked folder (bytes) Steam's AddLibraryFolder takes whole; the helper request checks it again.
const STEAM_LIBRARY_PATH_MAX_BYTES: usize = 254;

// EAppState bits that mean Steam still reports a problem with the files.
const STATE_FILES_MISSING: i64 = 0x20;
const STATE_FILES_CORRUPT: i64 = 0x80;

/// What `steaminstall_helper_request` is asked for a move.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveAppRequest {
    kind: &'static str,
    app_id: String,
    library_path: String,
    /// Hold until Steam's move and the check it runs after have settled.
    wait: bool,
    /// Register `library_path` as a library before moving into it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    add_library: bool,
}

/// How a MoveApp request ended.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveAnswer {
    /// The request's raw reply, or that the call failed.
    pub reply: Result<Value, String>,
    /// Whether the move was cancelled, so a request with no outcome is an abort and not a failure.
    pub cancelled: bool,
}

/// Everything only the Steam arm reads and does outside this module, for the one game being moved.
pub trait SteamMovePorts {
    /// GameLib moves Steam games on macOS only.
    fn is_mac(&self) -> bool;
    /// Whether the game is installed in its own bridge bottle.
    fn bridge_install(&self) -> bool;
    /// Whether a native Steam library holds the game's manifest; `false` when that cannot be read.
    fn acf_listed(&self) -> bool;
    /// The app id Steam is running, `0` for none or when that cannot be read.
    fn running_app_id(&self) -> u64;
    /// `steaminstall_library_targets`: the raw reply, or that the call failed.
    fn library_targets(&self) -> Result<Value, String>;
    /// The game's recorded install folder as the library holds it now.
    fn install_path(&self) -> Option<String>;
    /// Prepares the cancellation of the request about to be made. `Err` refuses the move before Steam is asked.
    fn begin_request(&self) -> Result<(), String>;
    /// `steaminstall_helper_request`. It blocks until Steam's move settles; a cancel while it runs sends
    /// `steaminstall_cancel`, which ends the wait. A move Steam already started goes on.
    fn request_move(&self, request: &MoveAppRequest) -> MoveAnswer;
    /// One install-state reconcile, which rewrites a changed install folder. It logs its own refusal.
    fn reconcile(&self);
}

/// One registered Steam library.
struct Library {
    path: String,
    steamapps_dir: String,
}

/// The library list as the arm reads it: a malformed list, one bad entry included, is no libraries.
fn parse_libraries(reply: &Value) -> Vec<Library> {
    let one = |raw: &Value| {
        raw.get("isPrimary")?.as_bool()?;
        Some(Library {
            path: raw.get("path")?.as_str()?.to_string(),
            steamapps_dir: raw.get("steamappsDir")?.as_str()?.to_string(),
        })
    };
    reply
        .as_array()
        .and_then(|list| list.iter().map(one).collect::<Option<Vec<_>>>())
        .unwrap_or_default()
}

/// What a MoveApp request answered (`parseMoveAppOutcome`).
enum Outcome {
    Ok {
        tracked: bool,
        finished: bool,
        install_state: Option<i64>,
        reason: Option<String>,
        added_library: bool,
    },
    NotSettled {
        reason: String,
        added_library: bool,
    },
    Refused {
        reason: String,
    },
    Error {
        stage: String,
        code: i64,
        added_library: bool,
    },
    Unavailable {
        reason: String,
    },
}

impl Outcome {
    /// A malformed reply or a failed call is `unavailable`: no move is claimed.
    fn parse(reply: &Result<Value, String>) -> Self {
        reply
            .as_ref()
            .ok()
            .and_then(Self::read)
            .unwrap_or_else(|| Outcome::Unavailable {
                reason: "unreadable-reply".to_string(),
            })
    }

    fn read(reply: &Value) -> Option<Self> {
        let map = reply.as_object()?;
        let word = |name: &str| map.get(name).and_then(Value::as_str).map(str::to_string);
        let flag = |name: &str| map.get(name).and_then(Value::as_bool);
        let number = |name: &str| {
            let value = map.get(name)?;
            value
                .as_i64()
                .or_else(|| value.as_f64().map(|number| number as i64))
        };
        // A number or an explicit `null`; an absent field is malformed.
        let number_or_null = |name: &str| match map.get(name)? {
            Value::Null => Some(None),
            _ => number(name).map(Some),
        };
        let added_library = match map.get("addedLibrary") {
            None => false,
            Some(value) => value.as_bool()?,
        };
        Some(match word("kind")?.as_str() {
            "ok" => {
                number_or_null("folderIndex")?;
                if map.get("reason").is_some_and(|reason| !reason.is_string()) {
                    return None;
                }
                Outcome::Ok {
                    tracked: flag("tracked")?,
                    finished: flag("finished")?,
                    install_state: number_or_null("installState")?,
                    reason: word("reason"),
                    added_library,
                }
            }
            "not-settled" => {
                number_or_null("installState")?;
                number_or_null("folderIndex")?;
                flag("nudged")?;
                Outcome::NotSettled {
                    reason: word("reason")?,
                    added_library,
                }
            }
            "refused" => Outcome::Refused {
                reason: word("reason")?,
            },
            "error" => Outcome::Error {
                stage: word("stage")?,
                code: number("code")?,
                added_library,
            },
            "unavailable" => Outcome::Unavailable {
                reason: word("reason")?,
            },
            _ => return None,
        })
    }
}

/// `path` made absolute with its `.` and `..` segments resolved, without reading the disk.
fn lexical(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The real path of `path`, or its lexical form when it does not resolve.
fn canonical(path: impl AsRef<Path>) -> PathBuf {
    std::fs::canonicalize(path.as_ref()).unwrap_or_else(|_| lexical(path.as_ref()))
}

/// Whether `candidate` is strictly inside `root`, compared segment by segment.
fn is_inside(root: &Path, candidate: &Path) -> bool {
    lexical(candidate)
        .strip_prefix(lexical(root))
        .is_ok_and(|rest| !rest.as_os_str().is_empty())
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn not_existing(path: &str) -> String {
    format!(
        "{path} isn't an existing folder. Pick a folder that exists (create it first if needed)."
    )
}

fn too_long() -> String {
    format!(
        "That folder's path is too long for Steam (over {STEAM_LIBRARY_PATH_MAX_BYTES} bytes). Pick a folder with a shorter path."
    )
}

/// The path of an existing copy of the game inside `steamapps_dir`, if there is one.
fn existing_copy(
    steamapps_dir: &Path,
    app_id: &str,
    install_path: Option<&str>,
) -> Option<PathBuf> {
    let folder = install_path.map(|install| {
        steamapps_dir
            .join("common")
            .join(Path::new(install).file_name().unwrap_or_default())
    });
    let manifest = steamapps_dir.join(format!("appmanifest_{app_id}.acf"));
    folder
        .into_iter()
        .chain([manifest])
        .find(|candidate| candidate.exists())
}

/// The checks before a folder Steam does not list is offered to AddLibraryFolder: its real path, or the refusal.
fn new_folder(
    path: &str,
    current: Option<&str>,
    libraries: &[Library],
    title: &str,
) -> Result<String, String> {
    let picked = std::fs::canonicalize(path)
        .ok()
        .filter(|picked| picked.is_dir())
        .ok_or_else(|| not_existing(path))?;
    // A real path that is not text could only be handed on altered, naming another folder.
    let text = picked.to_str().ok_or_else(|| not_existing(path))?;
    if !is_writable(text) {
        return Err(format!(
            "GameLib can't write to {text}. Pick a folder you can write to."
        ));
    }
    if text.len() > STEAM_LIBRARY_PATH_MAX_BYTES {
        return Err(too_long());
    }
    if let Some(current) = current {
        let current = canonical(current);
        if picked == current || is_inside(&current, &picked) {
            return Err(format!(
                "That folder is where {title} is installed now. Pick a folder outside it."
            ));
        }
        if is_inside(&picked, &current) {
            return Err(format!(
                "That folder contains {title}'s current install. Pick a different folder."
            ));
        }
    }
    for library in libraries {
        let root = canonical(&library.path);
        let library = &library.path;
        if is_inside(&root, &picked) {
            return Err(format!(
                "That folder is inside the Steam library {library}. Pick {library} itself to move {title} there, or a folder outside it."
            ));
        }
        if is_inside(&picked, &root) {
            return Err(format!(
                "That folder contains the Steam library {library}, and Steam can't nest one library inside another. Pick a different folder."
            ));
        }
    }
    Ok(text.to_string())
}

fn refused(error: String) -> MoveEnd {
    MoveEnd::Failed(Some(error))
}

/// One Steam move: the bridge and manifest checks, then the MoveApp flow.
pub(super) fn move_registered<P: MovePorts>(request: &MoveRequest, ports: &P) -> MoveEnd {
    if ports.bridge_install() {
        return refused("Move isn't available for bridge games yet".to_string());
    }
    let title = ports.title();
    if !ports.acf_listed() {
        return refused(format!(
            "Steam doesn't list {title} as installed in one of its libraries, so GameLib can't ask Steam to move it."
        ));
    }
    if !ports.is_mac() {
        return refused(
            "GameLib can move Steam games on macOS only. In Steam, use Properties → Installed Files → Move install folder."
                .to_string(),
        );
    }
    let app_id = request.app_name.as_str();
    let running = ports.running_app_id();
    if running != 0 && running.to_string() == app_id {
        return refused(format!("Quit {title} before moving it."));
    }

    let Ok(reply) = ports.library_targets() else {
        return refused(
            "GameLib couldn't read Steam's library list, so it can't check that folder. Make sure Steam is installed, then try again."
                .to_string(),
        );
    };
    let libraries = parse_libraries(&reply);
    let wanted = canonical(&request.path);
    // The library root, its steamapps and its steamapps/common all name the library.
    let target = libraries
        .iter()
        .find(|library| canonical(&library.path) == wanted)
        .or_else(|| {
            libraries
                .iter()
                .find(|library| canonical(&library.steamapps_dir) == wanted)
        })
        .or_else(|| {
            libraries.iter().find(|library| {
                canonical(Path::new(&library.steamapps_dir).join("common")) == wanted
            })
        });

    let already_there = || refused(format!("{title} is already in that Steam library."));
    let current = ports.install_path().filter(|path| !path.is_empty());
    // The library root handed to Steam, and whether it must be registered first.
    let (library_root, steamapps_dir, add_library) = match target {
        Some(target) => {
            if current.as_deref().is_some_and(|current| {
                is_inside(&canonical(&target.steamapps_dir), &canonical(current))
            }) {
                return already_there();
            }
            (
                target.path.clone(),
                PathBuf::from(&target.steamapps_dir),
                false,
            )
        }
        None => match new_folder(&request.path, current.as_deref(), &libraries, &title) {
            Ok(picked) => {
                let steamapps = Path::new(&picked).join("steamapps");
                (picked, steamapps, true)
            }
            Err(refusal) => return refused(refusal),
        },
    };

    if let Some(copy) = existing_copy(&steamapps_dir, app_id, current.as_deref()) {
        return refused(format!(
            "{library_root} already holds a copy of {title} ({}). Move or delete it first, or pick another folder.",
            shown(&copy)
        ));
    }

    if let Err(error) = ports.begin_request() {
        ports.log(&MoveLine {
            level: MoveLevel::Warning,
            message: format!("SteamGame.moveInstall failed for appId {app_id}: {error}"),
        });
        return refused(error);
    }
    let answer = ports.request_move(&MoveAppRequest {
        kind: "move",
        app_id: app_id.to_string(),
        library_path: library_root.clone(),
        wait: true,
        add_library,
    });

    match Outcome::parse(&answer.reply) {
        Outcome::Ok {
            tracked: true,
            finished: true,
            install_state,
            added_library,
            ..
        } => {
            ports.reconcile();
            if install_state
                .is_some_and(|state| state & (STATE_FILES_MISSING | STATE_FILES_CORRUPT) != 0)
            {
                return refused(format!(
                    "Steam moved {title} but reports files missing or corrupt. Run Verify."
                ));
            }
            let moved = ports.install_path().is_some_and(|path| {
                !path.is_empty() && is_inside(&canonical(&steamapps_dir), &canonical(path))
            });
            if !moved {
                return refused(format!(
                    "Steam moved {title}, but GameLib couldn't read its new location. Refresh the Steam library to pick it up."
                ));
            }
            let state = install_state.map_or_else(|| "null".to_string(), |state| state.to_string());
            ports.log(&MoveLine {
                level: MoveLevel::Info,
                message: if added_library {
                    format!("SteamGame: Steam added {library_root} as a library and moved appId {app_id} into it (installState {state})")
                } else {
                    format!("SteamGame: Steam moved appId {app_id} into {library_root} (installState {state})")
                },
            });
            MoveEnd::Done
        }
        Outcome::NotSettled {
            reason,
            added_library,
        } => {
            // The files moved, so the install folder must follow although Steam's check has not settled.
            ports.reconcile();
            let prefix = if added_library {
                format!("Steam added {library_root} as a library. ")
            } else {
                String::new()
            };
            refused(format!(
                "{prefix}Steam moved {title} into {library_root}, but its file check hasn't finished ({reason}). Run Verify on {title}, or let Steam finish it in Downloads."
            ))
        }
        Outcome::Ok { reason, .. } => {
            ports.reconcile();
            let reason = reason.unwrap_or_else(|| "untracked".to_string());
            refused(format!(
                "Steam didn't confirm the move of {title} finished ({reason}). Check Steam → Settings → Storage, then Refresh the Steam library."
            ))
        }
        Outcome::Refused { reason } => match reason.as_str() {
            "already-in-folder" => already_there(),
            "not-installed" => refused(format!("Steam doesn't have {title} installed.")),
            "inside-library" => refused(
                "That folder is inside one of Steam's libraries. Pick the library folder itself, or a folder outside it."
                    .to_string(),
            ),
            "contains-library" => refused(
                "That folder contains one of Steam's libraries, and Steam can't nest one library inside another. Pick a different folder."
                    .to_string(),
            ),
            "library-not-directory" => refused(not_existing(&request.path)),
            "path-too-long" => refused(too_long()),
            "add-library-refused" => refused(format!(
                "Steam wouldn't add {library_root} as a library, so {title} wasn't moved."
            )),
            "add-library-unverified" => refused(format!(
                "Steam may have added {library_root} as a library, but GameLib couldn't confirm it, so {title} wasn't moved. Check Steam → Settings → Storage."
            )),
            _ => refused(format!("Steam refused to move {title} ({reason}).")),
        },
        Outcome::Error {
            stage,
            code,
            added_library,
        } => refused(if added_library {
            format!("Steam added {library_root} as a library but refused to move {title} ({stage} error {code}).")
        } else {
            format!("Steam refused to move {title} ({stage} error {code}).")
        }),
        Outcome::Unavailable { .. } if answer.cancelled => MoveEnd::Aborted,
        Outcome::Unavailable { reason } => refused(match reason.as_str() {
            "library-not-registered" => {
                "Steam doesn't list that folder as one of its libraries.".to_string()
            }
            "method-unverified:AddLibraryFolder" => format!(
                "This Steam version doesn't let GameLib add {library_root} as a library. Add it in Steam → Settings → Storage, then move {title} there."
            ),
            _ => format!(
                "GameLib couldn't reach Steam to move {title} ({reason}). Make sure Steam is running and signed in, or use Properties → Installed Files → Move install folder in Steam."
            ),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_move_reply_is_read_only_when_every_field_of_its_kind_is_there() {
        let read = |reply: Value| Outcome::read(&reply).is_some();
        let ok = json!({
            "kind": "ok", "tracked": true, "finished": true, "installState": null, "folderIndex": 1
        });
        assert!(read(ok.clone()));
        for field in ["tracked", "finished", "installState", "folderIndex"] {
            let mut without = ok.clone();
            without.as_object_mut().unwrap().remove(field);
            assert!(!read(without), "{field}");
        }
        for (field, value) in [("addedLibrary", Value::Null), ("reason", json!(1))] {
            let mut with = ok.clone();
            with[field] = value;
            assert!(!read(with), "{field}");
        }
        assert!(!read(json!({ "kind": "error", "stage": "move" })));
        assert!(!read(json!({ "kind": "moved" })));
    }

    #[test]
    fn a_library_list_with_one_bad_entry_is_no_libraries() {
        let good = json!({ "path": "/l", "steamappsDir": "/l/steamapps", "isPrimary": false });
        assert_eq!(parse_libraries(&json!([good])).len(), 1);
        for bad in [json!({ "path": 1 }), json!({ "path": "/l" }), Value::Null] {
            assert!(parse_libraries(&json!([good, bad])).is_empty());
        }
    }

    #[test]
    fn inside_is_by_whole_segments_and_never_the_folder_itself() {
        let inside = |root: &str, candidate: &str| is_inside(Path::new(root), Path::new(candidate));
        assert!(inside("/games/a", "/games/a/b"));
        assert!(!inside("/games/a", "/games/a"));
        assert!(!inside("/games/a", "/games/ab"));
        assert!(!inside("/games/a", "/games/a/../b"));
    }
}
