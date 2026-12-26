//! Real children, started by a stand-in that looks like GameLib inside an AppImage (Linux): the
//! stand-in sits under `<tmp>/.mount_GameLiTest/usr/bin/` with an environment shaped as `AppRun`
//! leaves it and the working folder `AppRun` gives it (`<mount>/usr`), and starts a shell that prints its
//! working folder and `/usr/bin/env` through each spawn path. What it prints is what a helper, a game or a
//! system tool would see.
//!
//! Two controls keep the test able to fail: the stand-in itself must still see the AppImage's
//! `PYTHONHOME` (GameLib's own process is not cleaned), and the same run with the stand-in outside
//! the mount folder (so no AppImage is active) must pass every variable through unchanged.

#![cfg(target_os = "linux")]

use gamelib_testutil::FakeHome;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const USER_PATH: &str = "/home/u/bin:/usr/bin";
const USER_LIB: &str = "/home/u/lib";
const USER_SHARE: &str = "/home/u/.local/share:/usr/local/share";

/// The stand-in's environment: the table of `gamelib_core::child_env`, as AppRun writes it.
fn appimage_env(mount: &Path) -> Vec<(&'static str, String)> {
    let m = mount.to_string_lossy().into_owned();
    vec![
        ("APPDIR", m.clone()),
        ("APPIMAGE", "/home/u/GameLib.AppImage".to_string()),
        ("ARGV0", "GameLib".to_string()),
        ("OWD", "/home/u".to_string()),
        ("GTK_DATA_PREFIX", m.clone()),
        ("GTK_PATH", format!("{m}//usr/lib/gtk-3.0")),
        ("GTK_THEME", "Adwaita".to_string()),
        ("GDK_BACKEND", "x11".to_string()),
        ("PYTHONHOME", format!("{m}/usr/")),
        ("PYTHONDONTWRITEBYTECODE", "1".to_string()),
        ("PYTHONPATH", format!("{m}/usr/lib/python3:")),
        ("PATH", format!("{m}/usr/bin/:{m}/bin/:{USER_PATH}")),
        (
            "LD_LIBRARY_PATH",
            format!("{m}/usr/lib/:{m}/usr/lib:{USER_LIB}"),
        ),
        (
            "XDG_DATA_DIRS",
            format!("{m}/usr/share/:{m}/usr/share:/usr/share:{USER_SHARE}"),
        ),
    ]
}

struct Seen {
    own_pythonhome: String,
    child: BTreeMap<String, String>,
}

/// One run at a time: a thread that forks while another holds the freshly copied stand-in open for
/// writing makes that file busy to exec (ETXTBSY).
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Runs the stand-in copied to `<dir>/gamelib-proc-standin` and answers what it and its child saw.
fn run(home: &FakeHome, dir: &Path, mount: &Path, via: &str) -> Seen {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(dir).expect("create stand-in dir");
    let exe = dir.join("gamelib-proc-standin");
    std::fs::copy(env!("CARGO_BIN_EXE_gamelib-proc-standin"), &exe).expect("copy stand-in");
    let capture = home.root().join(format!("capture-{via}.txt"));
    std::fs::create_dir_all(mount.join("usr")).expect("create the mount's usr");
    let mut cmd = Command::new(&exe);
    cmd.arg("child-env")
        .arg(via)
        .arg(&capture)
        .env_clear()
        .current_dir(mount.join("usr"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    home.apply(&mut cmd);
    cmd.envs(appimage_env(mount));
    let mut child = cmd.spawn().expect("spawn stand-in");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match child.try_wait().expect("try_wait") {
            Some(status) => {
                assert!(status.success(), "{via}: stand-in failed: {status}");
                break;
            }
            None if Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("{via}: the stand-in did not finish in 30 s");
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    let mut stdout = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take().expect("stdout"), &mut stdout)
        .expect("read stdout");
    let own_pythonhome = stdout
        .lines()
        .find_map(|l| l.strip_prefix("SELF_PYTHONHOME="))
        .unwrap_or_else(|| panic!("{via}: no SELF_PYTHONHOME in {stdout:?}"))
        .to_string();
    let captured = std::fs::read_to_string(&capture).expect("capture file");
    let child = captured
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    Seen {
        own_pythonhome,
        child,
    }
}

const VIAS: [&str; 5] = [
    "helper-tokio",
    "spec-inherited",
    "spec-replace",
    "game-tracked",
    "game-cleared",
];

/// Whether this path hands GDK_BACKEND=x11 to the child on purpose (the game's own setting).
fn sets_gdk_itself(via: &str) -> bool {
    matches!(via, "spec-replace" | "game-cleared")
}

fn mount_of(home: &FakeHome) -> PathBuf {
    home.root().join(".mount_GameLiTest")
}

#[test]
fn children_see_no_appimage_variable_and_keep_the_users_entries() {
    let home = FakeHome::new("gamelib-child-env-");
    let mount = mount_of(&home);
    let m = mount.to_string_lossy().into_owned();
    for via in VIAS {
        let seen = run(&home, &mount.join("usr").join("bin"), &mount, via);
        // Control one: the stand-in itself is still inside the AppImage's environment.
        assert_eq!(seen.own_pythonhome, format!("{m}/usr/"), "{via}");
        for key in [
            "APPDIR",
            "APPIMAGE",
            "ARGV0",
            "OWD",
            "GTK_DATA_PREFIX",
            "GTK_PATH",
            "GTK_THEME",
            "PYTHONHOME",
            "PYTHONDONTWRITEBYTECODE",
            "PYTHONPATH",
        ] {
            assert_eq!(seen.child.get(key), None, "{via}: {key} reached the child");
        }
        match (sets_gdk_itself(via), seen.child.get("GDK_BACKEND")) {
            (true, Some(v)) => assert_eq!(v, "x11", "{via}: the game's own setting is lost"),
            (true, None) => panic!("{via}: the game's own GDK_BACKEND=x11 did not arrive"),
            (false, v) => assert_eq!(v, None, "{via}: the AppImage's GDK_BACKEND arrived"),
        }
        assert_eq!(
            seen.child.get("PATH").map(String::as_str),
            Some(USER_PATH),
            "{via}"
        );
        assert_eq!(
            seen.child.get("LD_LIBRARY_PATH").map(String::as_str),
            Some(USER_LIB),
            "{via}"
        );
        assert_eq!(
            seen.child.get("XDG_DATA_DIRS").map(String::as_str),
            Some(USER_SHARE),
            "{via}"
        );
        assert!(
            seen.child.values().all(|v| !v.contains(&m)),
            "{via}: a value still names the mount folder: {:?}",
            seen.child
        );
        assert_eq!(
            seen.child.get("HOME").map(String::as_str),
            home.root().to_str(),
            "{via}: an unrelated variable was lost"
        );
        assert_eq!(
            seen.child.get("CHILD_CWD").map(PathBuf::from),
            home.root().canonicalize().ok(),
            "{via}: the child did not start in the home folder"
        );
    }
}

#[test]
fn outside_the_mount_folder_nothing_changes() {
    let home = FakeHome::new("gamelib-child-env-");
    let mount = mount_of(&home);
    let m = mount.to_string_lossy().into_owned();
    let elsewhere = home.root().join("elsewhere");
    for via in VIAS {
        let seen = run(&home, &elsewhere, &mount, via);
        assert_eq!(seen.own_pythonhome, format!("{m}/usr/"), "{via}");
        assert_eq!(
            seen.child.get("CHILD_CWD").map(PathBuf::from),
            mount.join("usr").canonicalize().ok(),
            "{via}: the working folder was changed with no AppImage active"
        );
        // The stand-in is not under APPDIR, so no AppImage is active and every variable passes.
        // `spec-replace` and `game-cleared` start from the unscrubbed snapshot, which holds all of it too.
        for (key, value) in appimage_env(&mount) {
            assert_eq!(
                seen.child.get(key).map(String::as_str),
                Some(value.as_str()),
                "{via}: {key} was changed with no AppImage active"
            );
        }
    }
}
