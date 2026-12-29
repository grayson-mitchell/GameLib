//! The prefix, the Proton and the runtime a Windows game on Linux already has, found from Steam's own records,
//! and the command and variables built from them (quick 261229-vij, D-01 to D-03).
//!
//! - **The prefix** is `<library>/steamapps/compatdata/<appid>`, in the library that holds the game. It is
//!   never created: no prefix, no run.
//! - **The Proton** is the one the prefix's own `config_info` names folders in, spelled as recorded there.
//!   Proton compares that text on each start and refreshes the prefix when it differs, so another path, or
//!   another Proton, could change the prefix Steam also uses. GameLib's own Wine settings are not read.
//! - **The runtime** is what the Proton's `toolmanifest.vdf` requires (`require_tool_appid`), found by appid
//!   in any library, and whatever that one requires.
//! - **The client folder** is the one the record names. Nothing stands in for one that is gone: another path
//!   would change the record Proton compares.
//! - **One Steam.** A Flatpak Steam records folders by the names it sees inside its sandbox, which the normal
//!   package uses too. So the game, the recorded Proton and the recorded client folder must all lie under
//!   `.var/app/com.valvesoftware.Steam`, or none of them. A Flatpak Steam's library outside that folder cannot
//!   be told apart by its path (a known limit).
//!
//! Anything missing or unclear answers `None`, and Play uses Steam (D-02). No app id is set in any form
//! (D-04). This module only reads.

use std::path::{Path, PathBuf};

use gamelib_steambridge::launch_exe::executable_segments;
use gamelib_steamfiles::kv_text::{self, Limits};

use crate::ports::Files;

/// The largest `config_info` read.
pub const MAX_CONFIG_INFO: u64 = 64 * 1024;
/// The most lines of `config_info` looked at.
pub const MAX_CONFIG_LINES: usize = 64;
/// The largest `toolmanifest.vdf` read.
pub const MAX_TOOL_MANIFEST: u64 = 64 * 1024;
/// The deepest a `toolmanifest.vdf` may nest.
const MAX_TOOL_MANIFEST_DEPTH: usize = 8;
/// The most tools one run stacks: Proton and the runtimes it requires.
pub const MAX_TOOLS: usize = 4;
/// What Steam puts for `%verb%` when it runs a game and waits for it.
const VERB: &str = "waitforexitandrun";

/// How Steam would run a Windows game in its prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtonRun {
    /// The words before the exe: the outermost runtime's command first, Proton's last.
    pub command: Vec<String>,
    /// The compatibility-tool variables.
    pub env: Vec<(String, String)>,
    /// The Wine prefix, `<compatdata>/<appid>/pfx`.
    pub prefix: PathBuf,
}

/// One compatibility tool: its folder, its command and the appid of the tool it must run in.
struct Tool {
    folder: PathBuf,
    command: Vec<String>,
    requires: Option<String>,
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn is_file(files: &dyn Files, path: &Path) -> bool {
    files.stat(path).is_some_and(|s| s.is_file)
}

fn is_dir(files: &dyn Files, path: &Path) -> bool {
    files.stat(path).is_some_and(|s| s.is_dir)
}

/// The `steamapps` folder of an install path `<library>/steamapps/common/<dir>`, `None` for any other shape.
pub(crate) fn steamapps_of(folder: &Path) -> Option<&Path> {
    let common = folder.parent()?;
    let steamapps = common.parent()?;
    let named = |path: &Path, name: &str| path.file_name().is_some_and(|n| n == name);
    (folder.file_name().is_some() && named(common, "common") && named(steamapps, "steamapps"))
        .then_some(steamapps)
}

/// Whether `path` lies under a Flatpak Steam's own folder.
fn under_flatpak(path: &Path) -> bool {
    let names: Vec<_> = path.components().map(|c| c.as_os_str()).collect();
    names
        .windows(3)
        .any(|w| w[0] == ".var" && w[1] == "app" && w[2] == "com.valvesoftware.Steam")
}

/// The one Proton folder the recorded lines name folders in: for each absolute line, the first of it and its
/// parents that holds `proton` and `toolmanifest.vdf`. `None` when no line finds one or two find different
/// ones.
fn recorded_proton<'a>(files: &dyn Files, lines: &[&'a str]) -> Option<&'a Path> {
    let mut found: Option<&Path> = None;
    for line in lines.iter().filter(|line| line.starts_with('/')) {
        let folder = Path::new(*line).ancestors().find(|folder| {
            is_file(files, &folder.join("proton"))
                && is_file(files, &folder.join("toolmanifest.vdf"))
        });
        let Some(folder) = folder else {
            continue;
        };
        if found.is_some_and(|other| other != folder) {
            return None;
        }
        found = Some(folder);
    }
    found
}

/// The tool in `folder`, from its `toolmanifest.vdf`: manifest version 2, a command whose first word is a
/// file inside the folder and no word a shell would have to read.
fn tool(files: &dyn Files, folder: &Path) -> Result<Tool, &'static str> {
    let bytes = files
        .read(&folder.join("toolmanifest.vdf"), MAX_TOOL_MANIFEST)
        .map_err(|_| "a tool manifest cannot be read")?;
    let limits = Limits {
        max_bytes: MAX_TOOL_MANIFEST as usize,
        max_depth: MAX_TOOL_MANIFEST_DEPTH,
    };
    let pairs = kv_text::parse(&bytes, &limits).map_err(|_| "a tool manifest does not parse")?;
    let root = kv_text::merged(&pairs);
    let manifest = root
        .map("manifest")
        .ok_or("a tool manifest has no manifest")?;
    if manifest.str("version").as_deref() != Some("2") {
        return Err("a tool manifest of another version");
    }
    let line = manifest
        .str("commandline")
        .ok_or("a tool manifest has no command")?;
    if line.contains(['"', '\'', '$']) {
        return Err("a tool command that needs a shell");
    }
    let mut words = line.split_whitespace();
    let first = words
        .next()
        .and_then(|first| first.strip_prefix('/'))
        .ok_or("a tool command that does not start in its folder")?;
    let program = executable_segments(first)
        .ok_or("a tool program outside its folder")?
        .iter()
        .fold(folder.to_path_buf(), |path, segment| path.join(segment));
    if !is_file(files, &program) {
        return Err("a tool program that is not there");
    }
    let command = std::iter::once(text(&program))
        .chain(words.map(|word| word.replace("%verb%", VERB)))
        .collect();
    Ok(Tool {
        folder: folder.to_path_buf(),
        command,
        requires: manifest.str("require_tool_appid"),
    })
}

/// [`plan`], naming the step that failed.
fn build(
    files: &dyn Files,
    runtime: &dyn Fn(&str) -> Option<String>,
    install_path: &str,
    app_id: &str,
) -> Result<ProtonRun, &'static str> {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("not a Steam appId");
    }
    let steamapps = steamapps_of(Path::new(install_path)).ok_or("not in a Steam library")?;
    let compat = steamapps.join("compatdata").join(app_id);
    let prefix = compat.join("pfx");
    if !is_dir(files, &prefix) {
        return Err("no prefix");
    }
    let record = files
        .read(&compat.join("config_info"), MAX_CONFIG_INFO)
        .map_err(|_| "no prefix record")?;
    let record = std::str::from_utf8(&record)
        .ok()
        .filter(|text| !text.contains('\0'))
        .ok_or("a prefix record that is not text")?;
    let lines: Vec<&str> = record.lines().take(MAX_CONFIG_LINES).collect();
    let proton = recorded_proton(files, &lines).ok_or("no one Proton for the prefix")?;

    // Proton first, then what each tool requires.
    let mut tools = vec![tool(files, proton)?];
    while let Some(required) = tools.last().and_then(|t| t.requires.clone()) {
        if tools.len() == MAX_TOOLS {
            return Err("too many runtimes");
        }
        let folder = runtime(&required).ok_or("a runtime that is not installed")?;
        let folder = PathBuf::from(folder);
        if tools.iter().any(|t| t.folder == folder) {
            return Err("a runtime that requires itself");
        }
        tools.push(tool(files, &folder)?);
    }

    let client = lines
        .iter()
        .filter(|line| line.starts_with('/'))
        .map(Path::new)
        .find(|path| !path.starts_with(proton) && is_dir(files, path))
        .map(text)
        .ok_or("no Steam client folder")?;
    let sandboxed = under_flatpak(Path::new(install_path));
    if under_flatpak(proton) != sandboxed || under_flatpak(Path::new(&client)) != sandboxed {
        return Err("another Steam's records");
    }

    // The libraries in use: the game's, then each tool's that is in one.
    let mut libraries = vec![text(steamapps)];
    for library in tools.iter().filter_map(|t| steamapps_of(&t.folder)) {
        let library = text(library);
        if !libraries.contains(&library) {
            libraries.push(library);
        }
    }
    let folders: Vec<String> = tools.iter().map(|t| text(&t.folder)).collect();
    // The two lists are colon lists, so a colon in any path would change what they say.
    if [install_path, client.as_str()]
        .into_iter()
        .chain(libraries.iter().map(String::as_str))
        .chain(folders.iter().map(String::as_str))
        .any(|path| path.contains(':'))
    {
        return Err("a path with a colon");
    }
    let pair = |name: &str, value: String| (name.to_string(), value);
    let env = vec![
        pair("STEAM_COMPAT_DATA_PATH", text(&compat)),
        pair("STEAM_COMPAT_CLIENT_INSTALL_PATH", client),
        pair("STEAM_COMPAT_INSTALL_PATH", install_path.to_string()),
        pair("STEAM_COMPAT_TOOL_PATHS", folders.join(":")),
        pair("STEAM_COMPAT_LIBRARY_PATHS", libraries.join(":")),
    ];
    let command = tools.into_iter().rev().flat_map(|t| t.command).collect();
    Ok(ProtonRun {
        command,
        env,
        prefix,
    })
}

/// How to run the game installed at `install_path` in the prefix Steam made for it, `None` when there is no
/// prefix, or its Proton or a runtime it requires is not there (D-02). `runtime` answers a tool's install
/// folder by appid.
pub fn plan(
    files: &dyn Files,
    runtime: &dyn Fn(&str) -> Option<String>,
    install_path: &str,
    app_id: &str,
) -> Option<ProtonRun> {
    build(files, runtime, install_path, app_id)
        .map_err(|step| log::info!("direct-launch: appId {app_id}: no Proton run ({step})"))
        .ok()
}

// The module runs on Linux only, and these paths are Linux paths: Windows would neither join nor root them so.
#[cfg(all(test, unix))]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::ports::FileStat;

    const GAME: &str = "/lib/two/steamapps/common/Game";
    const COMPAT: &str = "/lib/two/steamapps/compatdata/620";
    const PROTON: &str = "/lib/one/steamapps/common/Proton 9.0 (Beta)";
    const SNIPER: &str = "/lib/one/steamapps/common/SteamLinuxRuntime_sniper";
    const SNIPER_APPID: &str = "1628350";
    const CLIENT: &str = "/home/u/.local/share/Steam";

    /// Files and folders held in memory.
    #[derive(Clone, Default)]
    struct Memory {
        files: BTreeMap<String, Vec<u8>>,
        dirs: BTreeSet<String>,
        /// Tool folders by appid.
        tools: BTreeMap<String, String>,
    }

    impl Files for Memory {
        fn stat(&self, path: &Path) -> Option<FileStat> {
            let path = path.to_str()?;
            let trimmed = path.trim_end_matches('/');
            let file = self.files.get(path);
            let inside = format!("{trimmed}/");
            let folder = self.dirs.contains(trimmed)
                || self.files.keys().any(|f| f.starts_with(&inside))
                || self.dirs.iter().any(|d| d.starts_with(&inside));
            (file.is_some() || folder).then(|| FileStat {
                is_file: file.is_some(),
                is_dir: file.is_none(),
                len: file.map_or(0, |f| f.len() as u64),
                mtime_ms: None,
            })
        }
        fn read(&self, path: &Path, max_len: u64) -> Result<Vec<u8>, String> {
            let bytes = path.to_str().and_then(|p| self.files.get(p));
            match bytes {
                Some(bytes) if bytes.len() as u64 <= max_len => Ok(bytes.clone()),
                _ => Err("read".to_string()),
            }
        }
        fn read_range(&self, _: &Path, _: u64, _: u64) -> Result<Vec<u8>, String> {
            Err("unused".to_string())
        }
        fn list_dir(&self, _: &Path, _: usize) -> Result<Vec<String>, String> {
            Err("unused".to_string())
        }
    }

    fn manifest(command: &str, requires: Option<&str>) -> Vec<u8> {
        let requires = requires.map_or_else(String::new, |appid| {
            format!("  \"require_tool_appid\" \"{appid}\"\n")
        });
        let command = command.replace('"', "\\\"");
        format!(
            "\"manifest\"\n{{\n  \"version\" \"2\"\n  \"commandline\" \"{command}\"\n{requires}}}\n"
        )
        .into_bytes()
    }

    fn config_info(proton: &str, client: &str) -> Vec<u8> {
        format!(
            "9.0-200\n{proton}/files/share/fonts/\n{proton}/files/lib/\n{proton}/files/lib64/\n{client}\n1700000000.0\n1700000000.0\n{proton}/files/share/default_pfx/\n(None, None)\n"
        )
        .into_bytes()
    }

    impl Memory {
        fn put(&mut self, path: &str, bytes: impl Into<Vec<u8>>) {
            self.files.insert(path.to_string(), bytes.into());
        }

        fn add_tool(&mut self, appid: &str, folder: &str, command: &str, requires: Option<&str>) {
            self.tools.insert(appid.to_string(), folder.to_string());
            self.put(
                &format!("{folder}/toolmanifest.vdf"),
                manifest(command, requires),
            );
            self.put(&format!("{folder}/run"), "#!");
        }

        fn plan_for(&self, install: &str, app_id: &str) -> Option<ProtonRun> {
            plan(
                self,
                &|appid| self.tools.get(appid).cloned(),
                install,
                app_id,
            )
        }

        fn plan(&self) -> Option<ProtonRun> {
            self.plan_for(GAME, "620")
        }
    }

    /// A Proton 9 prefix in the second library, with Proton and sniper in the first.
    fn world() -> Memory {
        world_at("/lib/two", "/lib/one", CLIENT)
    }

    /// [`world`] with the game's library, the tools' library and the recorded client folder as given.
    fn world_at(game_library: &str, tool_library: &str, client: &str) -> Memory {
        let compat = format!("{game_library}/steamapps/compatdata/620");
        let proton = format!("{tool_library}/steamapps/common/Proton 9.0 (Beta)");
        let sniper = format!("{tool_library}/steamapps/common/SteamLinuxRuntime_sniper");
        let mut files = Memory::default();
        files.dirs.insert(format!("{compat}/pfx"));
        files.dirs.insert(client.to_string());
        for sub in ["share/fonts", "lib", "lib64", "share/default_pfx"] {
            files.dirs.insert(format!("{proton}/files/{sub}"));
        }
        files.put(
            &format!("{compat}/config_info"),
            config_info(&proton, client),
        );
        files.put(&format!("{proton}/proton"), "#!");
        files.put(
            &format!("{proton}/toolmanifest.vdf"),
            manifest("/proton %verb%", Some(SNIPER_APPID)),
        );
        files.add_tool(
            SNIPER_APPID,
            &sniper,
            "/_v2-entry-point --verb=%verb% --",
            None,
        );
        files.put(&format!("{sniper}/_v2-entry-point"), "#!");
        files
    }

    #[test]
    fn a_prefix_in_a_second_library_runs_under_its_proton_in_the_runtime() {
        let run = world().plan().expect("a plan");
        assert_eq!(
            run.command,
            [
                format!("{SNIPER}/_v2-entry-point"),
                "--verb=waitforexitandrun".to_string(),
                "--".to_string(),
                format!("{PROTON}/proton"),
                "waitforexitandrun".to_string(),
            ]
        );
        let pair = |name: &str, value: String| (name.to_string(), value);
        assert_eq!(
            run.env,
            vec![
                pair("STEAM_COMPAT_DATA_PATH", COMPAT.to_string()),
                pair("STEAM_COMPAT_CLIENT_INSTALL_PATH", CLIENT.to_string()),
                pair("STEAM_COMPAT_INSTALL_PATH", GAME.to_string()),
                pair("STEAM_COMPAT_TOOL_PATHS", format!("{PROTON}:{SNIPER}")),
                pair(
                    "STEAM_COMPAT_LIBRARY_PATHS",
                    "/lib/two/steamapps:/lib/one/steamapps".to_string()
                ),
            ]
        );
        assert_eq!(run.prefix, Path::new(COMPAT).join("pfx"));
    }

    #[test]
    fn a_proton_that_requires_no_tool_is_the_first_word() {
        let mut files = world();
        files.put(
            &format!("{PROTON}/toolmanifest.vdf"),
            manifest("/proton %verb%", None),
        );
        let run = files.plan().expect("a plan");
        assert_eq!(
            run.command,
            [format!("{PROTON}/proton"), "waitforexitandrun".to_string()]
        );
    }

    #[test]
    fn a_recorded_client_folder_that_is_gone_is_no_run() {
        let mut files = world();
        assert_eq!(files.plan().expect("a plan").env[1].1, CLIENT);
        files.dirs.remove(CLIENT);
        assert_eq!(files.plan(), None);
    }

    #[test]
    fn a_flatpak_prefix_does_not_run_under_another_steam() {
        let flatpak = "/home/u/.var/app/com.valvesoftware.Steam/data/Steam";
        let native = "/lib/one";
        let plan = |game: &str, tools: &str, client: &str| {
            world_at(game, tools, client).plan_for(&format!("{game}/steamapps/common/Game"), "620")
        };
        assert!(plan(flatpak, flatpak, flatpak).is_some(), "all Flatpak");
        assert!(plan(native, native, CLIENT).is_some(), "none Flatpak");
        for (what, game, tools, client) in [
            // What a sandboxed Steam records: its own folder by the name the normal package uses.
            ("only the game", flatpak, native, CLIENT),
            ("the client is not", flatpak, flatpak, CLIENT),
            ("Proton is not", flatpak, native, flatpak),
            ("only the client", native, native, flatpak),
            ("only Proton", native, flatpak, CLIENT),
        ] {
            assert_eq!(plan(game, tools, client), None, "{what}");
        }
    }

    #[test]
    fn four_tools_stack_and_five_do_not() {
        let mut files = world();
        let run_in = |files: &mut Memory, appid: &str, next: Option<&str>| {
            files.add_tool(appid, &format!("/tools/{appid}"), "/run", next);
        };
        files.add_tool(
            SNIPER_APPID,
            SNIPER,
            "/_v2-entry-point --verb=%verb% --",
            Some("2"),
        );
        run_in(&mut files, "2", Some("3"));
        run_in(&mut files, "3", None);
        let run = files.plan().expect("four tools");
        assert_eq!(run.command[..2], ["/tools/3/run", "/tools/2/run"]);
        run_in(&mut files, "3", Some("4"));
        run_in(&mut files, "4", None);
        assert_eq!(files.plan(), None);
    }

    #[test]
    fn anything_missing_or_unclear_is_no_run() {
        type Break = fn(&mut Memory);
        let cases: Vec<(&str, Break)> = vec![
            ("no compatdata folder", |f| {
                f.files.remove(&format!("{COMPAT}/config_info"));
                f.dirs.remove(&format!("{COMPAT}/pfx"));
            }),
            ("no pfx", |f| {
                f.dirs.remove(&format!("{COMPAT}/pfx"));
            }),
            ("no config_info", |f| {
                f.files.remove(&format!("{COMPAT}/config_info"));
            }),
            ("a config_info that is too long", |f| {
                let mut record = config_info(PROTON, CLIENT);
                record.resize(MAX_CONFIG_INFO as usize + 1, b'\n');
                f.put(&format!("{COMPAT}/config_info"), record);
            }),
            ("a config_info that is not text", |f| {
                f.put(&format!("{COMPAT}/config_info"), vec![0xff, 0xfe]);
            }),
            ("recorded folders that are gone", |f| {
                f.put(
                    &format!("{COMPAT}/config_info"),
                    config_info("/gone/Proton", CLIENT),
                );
            }),
            ("two different Protons", |f| {
                f.put("/other/Proton/proton", "#!");
                f.put("/other/Proton/toolmanifest.vdf", manifest("/proton", None));
                let mut record = config_info(PROTON, CLIENT);
                record.extend_from_slice(b"/other/Proton/files/lib/\n");
                f.put(&format!("{COMPAT}/config_info"), record);
            }),
            ("no toolmanifest.vdf", |f| {
                f.files.remove(&format!("{PROTON}/toolmanifest.vdf"));
            }),
            ("a manifest version other than 2", |f| {
                f.put(
                    &format!("{PROTON}/toolmanifest.vdf"),
                    "\"manifest\" { \"version\" \"1\" \"commandline\" \"/proton\" }",
                );
            }),
            ("a runtime that is not installed", |f| {
                f.tools.clear();
            }),
            ("a runtime that requires itself", |f| {
                f.add_tool(SNIPER_APPID, SNIPER, "/run", Some(SNIPER_APPID));
            }),
            ("a command with a quote", |f| {
                f.put(
                    &format!("{PROTON}/toolmanifest.vdf"),
                    manifest("/proton \"%verb%\"", None),
                );
            }),
            ("a command with a dollar sign", |f| {
                f.put(
                    &format!("{PROTON}/toolmanifest.vdf"),
                    manifest("/proton $HOME", None),
                );
            }),
            ("a first word that is not rooted", |f| {
                f.put(
                    &format!("{PROTON}/toolmanifest.vdf"),
                    manifest("proton %verb%", None),
                );
            }),
            ("a first word that leaves the folder", |f| {
                f.put(
                    &format!("{PROTON}/toolmanifest.vdf"),
                    manifest("/../SteamLinuxRuntime_sniper/_v2-entry-point", None),
                );
            }),
            ("a first word that is no file", |f| {
                f.put(
                    &format!("{PROTON}/toolmanifest.vdf"),
                    manifest("/files %verb%", None),
                );
            }),
        ];
        assert!(world().plan().is_some());
        for (what, broken) in cases {
            let mut files = world();
            broken(&mut files);
            assert_eq!(files.plan(), None, "{what}");
        }
    }

    #[test]
    fn an_install_path_or_appid_of_another_shape_is_no_run() {
        let files = world();
        for install in [
            "/lib/two/Game",
            "/lib/two/steamapps/Game",
            "/lib/two/other/common/Game",
        ] {
            assert_eq!(files.plan_for(install, "620"), None, "{install}");
        }
        for app_id in ["", "62o", "../620"] {
            assert_eq!(files.plan_for(GAME, app_id), None, "{app_id}");
        }
    }

    #[test]
    fn a_path_holding_a_colon_is_no_run() {
        let mut files = world();
        let game = "/lib/two:x/steamapps/common/Game";
        let compat = "/lib/two:x/steamapps/compatdata/620";
        files.dirs.insert(format!("{compat}/pfx"));
        files.put(
            &format!("{compat}/config_info"),
            config_info(PROTON, CLIENT),
        );
        assert_eq!(files.plan_for(game, "620"), None);
    }
}
