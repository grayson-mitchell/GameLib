//! `getDefaultGogSavePaths` (`save_sync.ts` 51-196): the folders a GOG title's cloud saves sync, resolved from GOG's remote
//! config for the install's platform.
//!
//! The steps, in the TS order (each is pinned by a `golden/saves` `path--` case, recorded from the TS before this module
//! existed, 92-12, D-13):
//!
//! 0. a build installed for Linux answers `[]` with one fixed Info line, before anything is asked (quirk (c) fixed: Galaxy has no
//!    Linux client, and the TS read the Windows locations for it);
//! 1. the title's save locations come from [`get_save_sync_location`] (the remote-config GET, which happens before the install
//!    folder is checked). A remote config that could not be read (a failed request, a body that is not JSON) is the op's failure,
//!    [`FAILED`], with the request's own line and nothing more (WR-14, the `golden/saves` delta
//!    `gog-save-path-unread-remote-config-is-an-error`): the TS answered `[]`, which read as "this title has no saves folder". One
//!    that lists no locations, or no install folder, logs one error line (what is missing, never a value) and answers `[]`;
//! 2. a title whose remote config lists no location gets the `__default` one (Galaxy's own storage folder for its client id);
//! 3. the variable map: `<?INSTALL?>` is the install folder, the Windows-style variables stay `%NAME%` text for the expansion
//!    below, `<?DOCUMENTS?>` is `%USERPROFILE%\Documents` for a title run through Wine and, for a native one, the folder the
//!    caller read (Decision 3: the crate reads no environment and no registry, so the shell hands it in);
//! 4. per location: an already-defined non-empty path is kept as it is; a known variable with no folder (an unreadable Windows
//!    Documents) leaves the location **out** with a warning (never a guess: the list can reach `gogdl save-sync` verbatim);
//!    an unknown variable is inserted literally with a warning;
//! 5. the path is resolved: through `winepath` for a title that is not native (Wine already resolves links, so no realpath),
//!    otherwise [`expand_path_variables`], a trim, a normalize and the real path of one that exists. A location that resolves to
//!    nothing (an empty `winepath` answer) is left out with a warning, as in step 4 (92.2-21, the `golden/saves` delta
//!    `gog-save-path-empty-wine-path-leaves-the-location-out`): the TS kept `""` and `gogdl save-sync ""` ran.
//!
//! No shell is run and no environment is read here: `$VAR`, `${VAR}`, `%VAR%` and a leading `~` expand from the runner host
//! the op was handed (threat T-92-116), and nothing else is interpreted. The JavaScript `replace` of a variable's text honours
//! the string patterns `$&`, `` $` `` and `$'` in the replacement; this port writes the replacement literally.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use gamelib_engine::config::game_settings;
use gamelib_engine::jsutil::js_to_string;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::wine_path::{get_wine_path, PathVariant};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use gamelib_wine::wine_cmd::env::{EnvSnapshot, GameSettingsView};
use gamelib_wine::wine_cmd::WineHost;
use serde_json::Value;

use super::{SaveLocation, SavePorts};
use crate::ctx::GogCtx;
use crate::library::gamesdb::get_save_sync_location;
use crate::library::info_file::read_info_file;
use crate::library::log;
use crate::library::reads::{game_info_or_stub, is_native};
use crate::parse::js;
use crate::runner::SeamFuture;

/// The fixed text of an op that could not finish where the TS rejected (a remote config it could not read, a `winepath` that
/// threw): never an OS text, a path or an input.
pub const FAILED: &str = "gog_default_save_paths:failed";

/// What `commandRunner.getWinePath` answers for a title that is not native (`variant` unix). A failure is the TS rejecting
/// (`Err`); the production port never fails: an empty `winepath` answer is `Ok("")` with the launch crate's own fixed line.
pub trait SaveWine: Send + Sync {
    fn wine_path<'a>(
        &'a self,
        app_name: &'a str,
        path: &'a str,
        host: &'a RunnerHost,
    ) -> SeamFuture<'a, Result<String, ()>>;
}

/// The production [`SaveWine`]: the launch crate's `get_wine_path` over the title's own settings.
pub struct LaunchSaveWine {
    launch: Arc<LaunchCtx>,
}

impl LaunchSaveWine {
    pub fn new(launch: Arc<LaunchCtx>) -> LaunchSaveWine {
        LaunchSaveWine { launch }
    }

    /// `game.getSettings()` as the wine crate reads it.
    fn settings(&self, app_name: &str) -> Result<GameSettingsView, ()> {
        let settings = game_settings(
            &self.launch.engine,
            &self.launch.engine.settings_facts,
            app_name,
        );
        serde_json::from_value(Value::Object(settings)).map_err(|_| ())
    }
}

/// The Darwin kernel release a toolkit is checked against (`validWine` compares it to 23); `None` off macOS or when `uname`
/// fails.
#[cfg(target_os = "macos")]
fn darwin_release() -> Option<String> {
    // SAFETY: `uname` fills the zeroed struct it is given; `release` is a NUL-terminated C string.
    let mut info: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut info) } != 0 {
        return None;
    }
    let release = unsafe { std::ffi::CStr::from_ptr(info.release.as_ptr()) };
    Some(release.to_string_lossy().into_owned())
}

#[cfg(not(target_os = "macos"))]
fn darwin_release() -> Option<String> {
    None
}

/// The process facts the wine builders read: the runner host's environment and, on macOS, the Darwin release.
fn wine_host(host: &RunnerHost) -> WineHost {
    WineHost {
        env: EnvSnapshot::new(host.env.clone()),
        darwin_release: darwin_release(),
        ..WineHost::default()
    }
}

impl SaveWine for LaunchSaveWine {
    fn wine_path<'a>(
        &'a self,
        app_name: &'a str,
        path: &'a str,
        host: &'a RunnerHost,
    ) -> SeamFuture<'a, Result<String, ()>> {
        Box::pin(async move {
            let settings = self.settings(app_name)?;
            Ok(get_wine_path(
                &self.launch,
                &settings,
                path,
                PathVariant::Unix,
                &wine_host(host),
            )
            .await)
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// Variable expansion and path normalizing
// ---------------------------------------------------------------------------------------------------------

/// Expands the variables `echo` used to expand, without a shell: on Windows `%VAR%` (names compared without regard to case,
/// an unknown one stays literal, as `cmd` left it), elsewhere `$VAR` and `${VAR}` (an unset one is `''`, as `sh` did) and a
/// leading `~` or `~/`. Nothing else is interpreted, so `$(...)`, backticks, `;`, `&` and `|` stay literal.
pub fn expand_path_variables(
    path: &str,
    windows: bool,
    env: &BTreeMap<String, String>,
    home: &str,
) -> String {
    if windows {
        return expand_percent(path, env);
    }
    let expanded = expand_dollar(path, env);
    match expanded.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{home}{rest}"),
        _ => expanded,
    }
}

/// `path.replace(/%([^%]+)%/g, (match, name) => lookup(name) ?? match)`.
fn expand_percent(path: &str, env: &BTreeMap<String, String>) -> String {
    let chars: Vec<char> = path.chars().collect();
    let mut out = String::with_capacity(path.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            let mut k = i + 1;
            while k < chars.len() && chars[k] != '%' {
                k += 1;
            }
            if k > i + 1 && k < chars.len() {
                let name: String = chars[i + 1..k].iter().collect();
                let wanted = name.to_uppercase();
                match env.iter().find(|(key, _)| key.to_uppercase() == wanted) {
                    Some((_, value)) => out.push_str(value),
                    None => out.extend(&chars[i..=k]),
                }
                i = k + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `path.replace(/\$(?:\{([A-Za-z_][A-Za-z0-9_]*)\}|([A-Za-z_][A-Za-z0-9_]*))/g, (_, braced, bare) => env[braced ?? bare] ?? '')`.
fn expand_dollar(path: &str, env: &BTreeMap<String, String>) -> String {
    let chars: Vec<char> = path.chars().collect();
    let mut out = String::with_capacity(path.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' {
            // `${NAME}`
            if chars.get(i + 1) == Some(&'{')
                && chars.get(i + 2).is_some_and(|c| is_ident_start(*c))
            {
                let mut k = i + 3;
                while k < chars.len() && is_ident(chars[k]) {
                    k += 1;
                }
                if chars.get(k) == Some(&'}') {
                    let name: String = chars[i + 2..k].iter().collect();
                    out.push_str(env.get(&name).map_or("", String::as_str));
                    i = k + 1;
                    continue;
                }
            }
            // `$NAME`
            if chars.get(i + 1).is_some_and(|c| is_ident_start(*c)) {
                let mut k = i + 2;
                while k < chars.len() && is_ident(chars[k]) {
                    k += 1;
                }
                let name: String = chars[i + 1..k].iter().collect();
                out.push_str(env.get(&name).map_or("", String::as_str));
                i = k;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn is_sep(c: char) -> bool {
    c == '/' || c == '\\'
}

/// Node's `normalizeString` for `path.win32`: `.` and `..` segments folded, separators `\`.
fn normalize_segments(path: &[char], allow_above_root: bool) -> String {
    let mut res: Vec<char> = Vec::new();
    let mut last_segment_length: usize = 0;
    let mut last_slash: isize = -1;
    let mut dots: isize = 0;
    let mut code: char = '\0';
    let mut i: usize = 0;
    while i <= path.len() {
        if i < path.len() {
            code = path[i];
        } else if is_sep(code) {
            break;
        } else {
            code = '/';
        }
        let idx = i as isize;
        if is_sep(code) {
            if last_slash == idx - 1 || dots == 1 {
                // A doubled separator or a `.` segment: nothing.
            } else if dots == 2 {
                let ends_dotdot =
                    res.len() >= 2 && res[res.len() - 1] == '.' && res[res.len() - 2] == '.';
                if res.len() < 2 || last_segment_length != 2 || !ends_dotdot {
                    if res.len() > 2 {
                        match res.iter().rposition(|c| *c == '\\') {
                            None => {
                                res.clear();
                                last_segment_length = 0;
                            }
                            Some(at) => {
                                res.truncate(at);
                                last_segment_length = match res.iter().rposition(|c| *c == '\\') {
                                    None => res.len(),
                                    Some(prev) => res.len() - 1 - prev,
                                };
                            }
                        }
                        last_slash = idx;
                        dots = 0;
                        i += 1;
                        continue;
                    } else if !res.is_empty() {
                        res.clear();
                        last_segment_length = 0;
                        last_slash = idx;
                        dots = 0;
                        i += 1;
                        continue;
                    }
                }
                if allow_above_root {
                    if !res.is_empty() {
                        res.push('\\');
                    }
                    res.extend(['.', '.']);
                    last_segment_length = 2;
                }
            } else {
                let segment = &path[(last_slash + 1) as usize..i];
                if !res.is_empty() {
                    res.push('\\');
                }
                res.extend_from_slice(segment);
                last_segment_length = (idx - last_slash - 1) as usize;
            }
            last_slash = idx;
            dots = 0;
        } else if code == '.' && dots != -1 {
            dots += 1;
        } else {
            dots = -1;
        }
        i += 1;
    }
    res.into_iter().collect()
}

/// Node's `path.win32.normalize`.
fn win32_normalize(path: &str) -> String {
    let chars: Vec<char> = path.chars().collect();
    let len = chars.len();
    if len == 0 {
        return ".".to_string();
    }
    if len == 1 {
        return if is_sep(chars[0]) {
            "\\".to_string()
        } else {
            path.to_string()
        };
    }
    let mut root_end = 0usize;
    let mut device: Option<String> = None;
    let mut absolute = false;
    if is_sep(chars[0]) {
        absolute = true;
        if is_sep(chars[1]) {
            // A possible UNC root: `\\server\share`.
            let mut j = 2usize;
            let mut last = j;
            while j < len && !is_sep(chars[j]) {
                j += 1;
            }
            if j < len && j != last {
                let first_part: String = chars[last..j].iter().collect();
                last = j;
                while j < len && is_sep(chars[j]) {
                    j += 1;
                }
                if j < len && j != last {
                    last = j;
                    while j < len && !is_sep(chars[j]) {
                        j += 1;
                    }
                    let share: String = chars[last..j].iter().collect();
                    if j == len {
                        return format!("\\\\{first_part}\\{share}\\");
                    }
                    if j != last {
                        device = Some(format!("\\\\{first_part}\\{share}"));
                        root_end = j;
                    }
                }
            }
        } else {
            root_end = 1;
        }
    } else if chars[0].is_ascii_alphabetic() && chars[1] == ':' {
        device = Some(chars[..2].iter().collect());
        root_end = 2;
        if len > 2 && is_sep(chars[2]) {
            absolute = true;
            root_end = 3;
        }
    }
    let mut tail = if root_end < len {
        normalize_segments(&chars[root_end..], !absolute)
    } else {
        String::new()
    };
    if tail.is_empty() && !absolute {
        tail = ".".to_string();
    }
    if !tail.is_empty() && is_sep(chars[len - 1]) {
        tail.push('\\');
    }
    match device {
        None if absolute => format!("\\{tail}"),
        None => tail,
        Some(device) if absolute => format!("{device}\\{tail}"),
        Some(device) => format!("{device}{tail}"),
    }
}

/// `path.normalize` for the host's path style.
fn normalize(path: &str, windows_paths: bool) -> String {
    if windows_paths {
        win32_normalize(path)
    } else {
        gamelib_engine::jsutil::path_join(&[path])
    }
}

/// The real path of one that exists, without the Windows verbatim prefix (`realpathSync`). `Err` is a path that exists but
/// whose real path could not be read.
fn real_path(path: &str) -> Result<String, ()> {
    let real = std::fs::canonicalize(path).map_err(|_| ())?;
    Ok(gamelib_safety::safe_path::strip_verbatim_prefix(
        &real.to_string_lossy(),
    ))
}

/// `getShellPath` then the realpath of an existing path (`save_sync.ts` 175-190): the expansion, a trim, a normalize.
fn native_path(
    ctx: &GogCtx,
    app_name: &str,
    text: &str,
    host: &RunnerHost,
    ports: &SavePorts,
) -> String {
    let home = ctx
        .launch
        .engine
        .paths
        .user_home
        .to_string_lossy()
        .into_owned();
    let expanded = expand_path_variables(text, ports.flavor.windows, &host.env, &home);
    let mut absolute = normalize(js::trim(&expanded), ports.flavor.windows_paths);
    if Path::new(&absolute).exists() {
        match real_path(&absolute) {
            Ok(real) => absolute = real,
            Err(()) => log(
                ctx,
                Prefix::Gog,
                Level::Warning,
                &realpath_failed_line(app_name),
            ),
        }
    }
    absolute
}

// ---------------------------------------------------------------------------------------------------------
// The save locations
// ---------------------------------------------------------------------------------------------------------

/// What a `<?NAME?>` variable resolves to.
enum Variable {
    /// Not one of the seven GOG names.
    Unknown,
    /// A known name whose folder could not be resolved (the native Windows Documents).
    Unresolved,
    Value(String),
}

/// `gogVariableMap[name]`.
fn variable(name: &str, install_path: &str, native: bool, documents: Option<&str>) -> Variable {
    let text = |value: &str| Variable::Value(value.to_string());
    match name {
        "INSTALL" => text(install_path),
        "SAVED_GAMES" => text("%USERPROFILE%/Saved Games"),
        "APPLICATION_DATA_LOCAL" => text("%LOCALAPPDATA%"),
        "APPLICATION_DATA_LOCAL_LOW" => text("%APPDATA%\\..\\LocalLow"),
        "APPLICATION_DATA_ROAMING" => text("%APPDATA%"),
        "APPLICATION_SUPPORT" => text("$HOME/Library/Application Support"),
        "DOCUMENTS" if !native => text("%USERPROFILE%\\Documents"),
        "DOCUMENTS" => documents.map_or(Variable::Unresolved, text),
        _ => Variable::Unknown,
    }
}

/// `text.matchAll(/<\?(\w+)\?>/g)`: each match's text and variable name, in order (`\w` is the ASCII word class).
fn variables_of(text: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' && chars.get(i + 1) == Some(&'?') {
            let mut k = i + 2;
            while k < chars.len() && is_ident(chars[k]) {
                k += 1;
            }
            if k > i + 2 && chars.get(k) == Some(&'?') && chars.get(k + 1) == Some(&'>') {
                found.push((
                    chars[i..k + 2].iter().collect(),
                    chars[i + 2..k].iter().collect(),
                ));
                i = k + 2;
                continue;
            }
        }
        i += 1;
    }
    found
}

/// The save locations remote config lists, as a list of [`SaveLocation`]s. `None` is a list that is not one (an entry that
/// is not a name and a location): the TS threw there.
fn locations_of(list: &Json) -> Option<Vec<SaveLocation>> {
    list.as_array()?
        .iter()
        .map(|entry| {
            Some(SaveLocation {
                name: entry.get("name")?.as_str()?.to_string(),
                location: entry.get("location")?.as_str()?.to_string(),
            })
        })
        .collect()
}

/// `getDefaultGogSavePaths(deps, appName, alreadyDefinedGogSaves)`. `Err` is the op's fixed text: a remote config that could not
/// be read (WR-14), or one whose locations are not a list of names and paths (where the TS rejected). An empty list is an answer:
/// there is no folder to give.
pub async fn default_gog_save_paths(
    ctx: &GogCtx,
    host: &RunnerHost,
    app_name: &str,
    already_defined: &[SaveLocation],
    ports: &SavePorts,
) -> Result<Vec<SaveLocation>, String> {
    let game = game_info_or_stub(ctx, app_name);
    let install = game
        .get("install")
        .cloned()
        .unwrap_or_else(|| Json::Obj(Default::default()));
    // Galaxy has no Linux client, so a native Linux build has no cloud-save locations: the TS asked for the Windows ones and
    // synced a junk relative folder (`%LOCALAPPDATA%` stays literal on Linux), `gog-linux-native-builds-have-no-save-locations`.
    if install.get("platform").and_then(Json::as_str) == Some("linux") {
        log(ctx, Prefix::Gog, Level::Info, &linux_line(app_name));
        return Ok(Vec::new());
    }
    // The request has already logged why it could not be read.
    let remote = get_save_sync_location(ctx, app_name, &install)
        .await
        .map_err(|_| FAILED.to_string())?;
    let install_path = install
        .get("install_path")
        .and_then(Json::as_str)
        .map(str::to_string);
    let (Some(remote), Some(install_path)) = (
        remote.as_ref(),
        install_path.as_deref().filter(|p| !p.is_empty()),
    ) else {
        log(
            ctx,
            Prefix::General,
            Level::Error,
            &missing_line(
                app_name,
                remote.is_none(),
                install_path.as_deref().map_or(true, str::is_empty),
            ),
        );
        return Ok(Vec::new());
    };
    let mut locations = locations_of(remote).ok_or_else(|| FAILED.to_string())?;
    // If no save locations are defined, assume the default.
    if locations.is_empty() {
        let windows = install.get("platform").and_then(Json::as_str) == Some("windows");
        locations.push(default_location(ctx, app_name, windows));
    }

    let native = is_native(ctx, app_name);
    let documents = ports.documents.as_deref();
    let mut resolved: Vec<SaveLocation> = Vec::new();
    for location in locations.drain(..) {
        // If a location with the same name already has a path set, skip doing all this work.
        if let Some(kept) = already_defined
            .iter()
            .find(|defined| defined.name == location.name)
            .filter(|defined| !defined.location.is_empty())
        {
            resolved.push(kept.clone());
            continue;
        }
        let matches = variables_of(&location.location);
        // A known variable whose folder could not be resolved leaves the location out.
        if let Some((_, unresolved)) = matches.iter().find(|(_, name)| {
            matches!(
                variable(name, install_path, native, documents),
                Variable::Unresolved
            )
        }) {
            log(
                ctx,
                Prefix::Gog,
                Level::Warning,
                &format!(
                    "Leaving out save location \"{}\": the Windows Documents folder (<?{unresolved}?>) could not be read from the registry (User Shell Folders \"Personal\"), so it was not guessed",
                    location.name
                ),
            );
            continue;
        }
        let mut without_variables = location.location.clone();
        for (matched, name) in &matches {
            let value = match variable(name, install_path, native, documents) {
                Variable::Value(value) => Some(value),
                _ => None,
            };
            if value.as_deref().map_or(true, str::is_empty) {
                log(
                    ctx,
                    Prefix::Gog,
                    Level::Warning,
                    &format!(
                        "Unknown save path variable: {name}, inserting variable itself into save path. User will have to manually correct the path"
                    ),
                );
            }
            without_variables =
                without_variables.replacen(matched.as_str(), value.as_deref().unwrap_or(name), 1);
        }
        // Path now contains no more GOG-defined variables, but might still contain Windows (%NAME%) or Unix ($NAME) ones.
        let absolute = if native {
            native_path(ctx, app_name, &without_variables, host, ports)
        } else {
            // Wine already resolves symlinks and `./..` for us, so no realpath here.
            ports
                .wine
                .wine_path(app_name, &without_variables, host)
                .await
                .map_err(|()| FAILED.to_string())?
        };
        // 92.2-21 (HANDOFF [92-22] LaunchSaveWine, `golden/saves` delta `gog-save-path-empty-wine-path-leaves-the-location-out`): a
        // location that resolved to nothing (`winepath` answered an empty string, which the launch crate's `get_wine_path` does when
        // the Wine call fails) is left out, never kept as `""`: the list reaches `gogdl save-sync` verbatim, so `""` would be run.
        // The line names the location, never a path (quirk (b)).
        if absolute.is_empty() {
            log(
                ctx,
                Prefix::Gog,
                Level::Warning,
                &format!(
                    "Leaving out save location \"{}\": its path resolved to nothing, so it was not synced",
                    location.name
                ),
            );
            continue;
        }
        resolved.push(SaveLocation {
            name: location.name.clone(),
            location: absolute,
        });
    }
    Ok(resolved)
}

/// The location of a title whose remote config lists none: Galaxy's own storage folder for the title's client id, read from its
/// `goggame-<id>.info` (as JavaScript template text, so a title with none gets `undefined`, parity).
fn default_location(ctx: &GogCtx, app_name: &str, windows: bool) -> SaveLocation {
    let client_id = read_info_file(ctx, app_name, None)
        .and_then(|info| info.get("clientId").cloned())
        .map_or_else(
            || "undefined".to_string(),
            |id| js_to_string(&id.to_value()),
        );
    SaveLocation {
        name: "__default".to_string(),
        location: if windows {
            format!("%LocalAppData%/GOG.com/Galaxy/Applications/{client_id}/Storage/Shared/Files")
        } else {
            format!(
                "$HOME/Library/Application Support/GOG.com/Galaxy/Applications/{client_id}/Storage"
            )
        },
    }
}

/// The error line of a title with no remote save locations or no install folder: what is missing, never the install folder or the
/// locations (quirk (b): the TS line carried both values, `gog-save-path-logs-no-path`).
fn missing_line(app_name: &str, remote_missing: bool, path_missing: bool) -> String {
    let what = match (remote_missing, path_missing) {
        (true, true) => "the save locations and the install path are",
        (true, false) => "the save locations are",
        _ => "the install path is",
    };
    format!("Cannot resolve the save paths of {app_name}: {what} undefined")
}

/// The line a native Linux build logs instead of looking for save locations.
fn linux_line(app_name: &str) -> String {
    format!("GOG has no Linux client, so {app_name} has no cloud-save locations")
}

/// The warning for a location that exists but whose real path could not be read: the title, never the path (quirk (b)).
fn realpath_failed_line(app_name: &str) -> String {
    format!("Failed to run `realpath` on a save location of {app_name}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn posix_expansion_is_dollar_names_and_a_leading_tilde_only() {
        let e = env(&[("HOME", "/home/a"), ("X", "x")]);
        let go = |p: &str| expand_path_variables(p, false, &e, "/home/a");
        assert_eq!(go("$HOME/s"), "/home/a/s");
        assert_eq!(go("${HOME}/s"), "/home/a/s");
        assert_eq!(go("~/s"), "/home/a/s");
        assert_eq!(go("~"), "/home/a");
        assert_eq!(go("~user/s"), "~user/s");
        assert_eq!(go("a/~/s"), "a/~/s");
        assert_eq!(go("$UNSET/s"), "/s");
        assert_eq!(go("${UNSET}s"), "s");
        assert_eq!(go("$1 $ $-"), "$1 $ $-");
        assert_eq!(go("${HOME"), "${HOME");
        assert_eq!(go("$X$X"), "xx");
        // A percent name is not expanded off Windows.
        assert_eq!(go("%X%"), "%X%");
    }

    /// T-92-116: no shell runs, so nothing but the four forms is interpreted.
    #[test]
    fn expansion_leaves_shell_syntax_literal() {
        let e = env(&[("HOME", "/home/a")]);
        for text in [
            "$(echo hi)/s",
            "`id`/s",
            "a;b&c|d>e<f",
            "$(HOME)",
            "x\ny",
            "\"quoted\"",
        ] {
            let got = expand_path_variables(text, false, &e, "/home/a");
            assert_eq!(got, text, "{text}");
        }
        let win = env(&[("USERPROFILE", "C:\\u")]);
        assert_eq!(
            expand_path_variables(
                "%USERPROFILE%\\a & echo hi | x ; `id` $(id)",
                true,
                &win,
                "H"
            ),
            "C:\\u\\a & echo hi | x ; `id` $(id)"
        );
    }

    #[test]
    fn windows_expansion_is_percent_names_without_regard_to_case() {
        let e = env(&[("USERPROFILE", "C:\\u"), ("APPDATA", "C:\\u\\r")]);
        let go = |p: &str| expand_path_variables(p, true, &e, "H");
        assert_eq!(go("%USERPROFILE%/Saved Games"), "C:\\u/Saved Games");
        assert_eq!(go("%userprofile%"), "C:\\u");
        assert_eq!(go("%APPDATA%\\..\\LocalLow"), "C:\\u\\r\\..\\LocalLow");
        assert_eq!(go("%NOPE%/x"), "%NOPE%/x");
        assert_eq!(go("100% sure"), "100% sure");
        assert_eq!(go("%%"), "%%");
        assert_eq!(go("%APPDATA%%APPDATA%"), "C:\\u\\rC:\\u\\r");
        // `$HOME` and `~` are Unix forms.
        assert_eq!(go("$HOME/~"), "$HOME/~");
    }

    #[test]
    fn variables_are_the_ascii_word_names_between_question_marks() {
        let found = |t: &str| -> Vec<(String, String)> { variables_of(t) };
        assert_eq!(
            found("<?INSTALL?>/a/<?DOCUMENTS?>"),
            vec![
                ("<?INSTALL?>".to_string(), "INSTALL".to_string()),
                ("<?DOCUMENTS?>".to_string(), "DOCUMENTS".to_string())
            ]
        );
        assert!(found("<??>").is_empty());
        assert!(found("<?A B?>").is_empty());
        assert!(found("<?é?>").is_empty());
        assert_eq!(found("<<?A?>").len(), 1);
    }

    /// Node's documented `path.win32.normalize` results.
    #[test]
    fn win32_normalize_follows_node() {
        for (input, want) in [
            ("C:\\temp\\\\foo\\bar\\..\\", "C:\\temp\\foo\\"),
            ("C:////temp\\\\/\\/\\/foo/bar", "C:\\temp\\foo\\bar"),
            ("\\\\server\\share\\a\\..\\b", "\\\\server\\share\\b"),
            ("\\\\server\\share", "\\\\server\\share\\"),
            ("a/b/../../..", ".."),
            ("a/b/..", "a"),
            ("", "."),
            (".", "."),
            ("/..", "\\"),
            ("/a/./b", "\\a\\b"),
            ("C:", "C:."),
            ("C:\\a\\..\\..", "C:\\"),
            ("C:a\\..", "C:."),
            ("/", "\\"),
            ("x", "x"),
        ] {
            assert_eq!(win32_normalize(input), want, "{input:?}");
        }
    }

    /// Quirk (b): the two lines this module writes about a missing input name the title and what is missing, whatever the values.
    #[test]
    fn the_missing_and_realpath_lines_name_no_value() {
        assert_eq!(
            missing_line("1313144493", true, false),
            "Cannot resolve the save paths of 1313144493: the save locations are undefined"
        );
        assert_eq!(
            missing_line("1313144493", false, true),
            "Cannot resolve the save paths of 1313144493: the install path is undefined"
        );
        assert_eq!(
            missing_line("1313144493", true, true),
            "Cannot resolve the save paths of 1313144493: the save locations and the install path are undefined"
        );
        assert_eq!(
            realpath_failed_line("1313144493"),
            "Failed to run `realpath` on a save location of 1313144493"
        );
    }

    #[test]
    fn the_linux_line_names_the_title_only() {
        assert_eq!(
            linux_line("1313144493"),
            "GOG has no Linux client, so 1313144493 has no cloud-save locations"
        );
    }

    #[test]
    fn a_native_path_is_normalized_as_the_host_does() {
        assert_eq!(normalize("/a/./b/../c", false), "/a/c");
        assert_eq!(normalize("", false), ".");
        assert_eq!(normalize("a\\b/../c", false), "c");
        assert_eq!(normalize("C:\\a\\.\\b", true), "C:\\a\\b");
    }
}
