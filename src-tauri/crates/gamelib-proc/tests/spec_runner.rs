//! `SpecProcRunner` against real children: env and replace_env reach the child, the working
//! directory is honoured, stdin text is read, a timeout and a cancel kill the child (and, on unix,
//! what it started), a 2 MiB output under a 1 MiB cap is truncated, and `on_line` sees each line.
//! Every child's environment is built from a `FakeHome` (convention 2), except the one named
//! real-profile arm below.

#[cfg(unix)]
use gamelib_core::process::Pipe;
use gamelib_core::process::{LineSink, ProcSpec, SpecRunner};
use gamelib_proc::{global, SpecProcRunner};
use gamelib_testutil::FakeHome;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// A shell one-liner: `/bin/sh -c` on unix, `cmd /C` on Windows.
fn shell(label: &'static str, unix: &str, windows: &str) -> ProcSpec {
    if cfg!(windows) {
        let mut spec = ProcSpec::new(label, "cmd");
        spec.argv = vec!["/C".into(), windows.into()];
        spec
    } else {
        let mut spec = ProcSpec::new(label, "/bin/sh");
        spec.argv = vec!["-c".into(), unix.into()];
        spec
    }
}

fn sleeper(label: &'static str) -> ProcSpec {
    if cfg!(windows) {
        let mut spec = ProcSpec::new(label, "ping");
        spec.argv = vec!["-n".into(), "30".into(), "127.0.0.1".into()];
        spec
    } else {
        let mut spec = ProcSpec::new(label, "/bin/sleep");
        spec.argv = vec!["30".into()];
        spec
    }
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(|l| l.trim().to_string()).collect()
}

fn fake_env(home: &FakeHome) -> Vec<(String, String)> {
    home.env()
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
        .collect()
}

#[tokio::test]
async fn env_reaches_the_child_and_replace_env_drops_the_rest() {
    let home = FakeHome::new("gamelib-spec-env");
    let mut spec = shell(
        "spec-test-env",
        r#"echo "$GL_SPEC_A"; echo "$HOME"; echo "${USER-unset}""#,
        "echo %GL_SPEC_A%& echo %USERPROFILE%& echo %GL_SPEC_UNSET%",
    );
    spec.env = fake_env(&home);
    spec.env.push(("GL_SPEC_A".into(), "one".into()));
    spec.replace_env = true;
    let out = SpecProcRunner.run(spec, None).await;
    assert_eq!(out.code, Some(0), "{out:?}");
    let got = lines(&out.stdout);
    assert_eq!(got[0], "one");
    assert_eq!(
        std::fs::canonicalize(&got[1]).expect("HOME is a real path"),
        std::fs::canonicalize(home.root()).expect("profile root")
    );
    // With replace_env the operator's USER (set on every unix CI leg and dev box) is not inherited.
    if cfg!(unix) {
        assert_eq!(got[2], "unset");
    }
}

/// With replace_env off the child sees exactly the variables a bare `Command` would, which is
/// the environment of the process running this test. Real-profile arm (convention 2): the child
/// inherits the operator's `HOME`, which is the defect this flag exists to avoid, and the arm only
/// reads it. It proves inheritance is the default without leaning on a variable of our own.
#[tokio::test]
async fn without_replace_env_the_child_inherits_the_parent_environment() {
    let (var, unix, windows) = ("HOME", r#"echo "$HOME""#, "echo %USERPROFILE%");
    let want = std::env::var(if cfg!(windows) { "USERPROFILE" } else { var })
        .expect("the test runner has a home directory variable");
    let mut spec = shell("spec-test-inherit", unix, windows);
    spec.env = vec![("GL_SPEC_A".into(), "added".into())];
    let out = SpecProcRunner.run(spec, None).await;
    assert_eq!(out.code, Some(0), "{out:?}");
    assert_eq!(lines(&out.stdout)[0], want);
}

#[cfg(unix)]
#[tokio::test]
async fn replace_env_gives_the_child_exactly_the_listed_variables() {
    let home = FakeHome::new("gamelib-spec-exact");
    let mut spec = ProcSpec::new("spec-test-exact", "/usr/bin/env");
    spec.env = fake_env(&home);
    spec.env.push(("GL_SPEC_A".into(), "one".into()));
    spec.replace_env = true;
    let out = SpecProcRunner.run(spec, None).await;
    assert_eq!(out.code, Some(0), "{out:?}");
    let mut names: Vec<&str> = out
        .stdout
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, _)| k))
        .collect();
    names.sort_unstable();
    let mut want: Vec<&str> = gamelib_testutil::ENV_KEYS.to_vec();
    want.push("GL_SPEC_A");
    want.sort_unstable();
    assert_eq!(names, want);
}

#[tokio::test]
async fn the_working_directory_is_honoured() {
    let home = FakeHome::new("gamelib-spec-cwd");
    let mut spec = shell("spec-test-cwd", "pwd -P", "cd");
    spec.env = fake_env(&home);
    spec.cwd = Some(home.root().to_path_buf());
    let out = SpecProcRunner.run(spec, None).await;
    assert_eq!(out.code, Some(0), "{out:?}");
    assert_eq!(
        std::fs::canonicalize(lines(&out.stdout)[0].as_str()).expect("cwd is a real path"),
        std::fs::canonicalize(home.root()).expect("profile root")
    );
}

/// G-91-1 G3: a relative program that names a folder (`./<bin>`) with a cwd starts the program in
/// that cwd on every OS, as unix exec and Node do. The test process's own cwd is elsewhere, so
/// resolving against the parent (Rust's std on Windows, before the fix) cannot pass.
#[tokio::test]
async fn a_relative_program_with_a_folder_runs_from_the_spec_cwd() {
    let home = FakeHome::new("gamelib-spec-relative");
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_gamelib-proc-standin"));
    let dir = bin.parent().expect("the stand-in's folder");
    assert_ne!(
        std::fs::canonicalize(std::env::current_dir().expect("test cwd")).expect("test cwd path"),
        std::fs::canonicalize(dir).expect("stand-in folder"),
        "the test would pass by resolving against the parent"
    );
    let label = "spec-test-relative-program";
    let token = CancellationToken::new();
    let mut spec = ProcSpec::new(
        label,
        format!(
            "./{}",
            bin.file_name().expect("file name").to_string_lossy()
        ),
    );
    spec.argv = vec!["lines".into()];
    spec.env = fake_env(&home);
    spec.cwd = Some(dir.to_path_buf());
    spec.cancel = Some(token.clone());
    spec.timeout = Some(Duration::from_secs(30));
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let (sink, stop) = (seen.clone(), token.clone());
    let on_line: LineSink = Box::new(move |l: &str| {
        sink.lock().expect("sink").push(l.trim().to_string());
        stop.cancel();
    });
    let out = SpecProcRunner.run(spec, Some(on_line)).await;
    let seen = seen.lock().expect("seen");
    assert!(
        seen.first().is_some_and(|l| l.parse::<u32>().is_ok()),
        "no pid line from the started program: {out:?}"
    );
    assert!(out.cancelled, "{out:?}");
    assert!(!out.timed_out, "{out:?}");
    assert!(
        !global().labels().contains(&label),
        "a finished run must leave nothing registered"
    );
}

#[tokio::test]
async fn stdin_text_is_read_by_the_child() {
    let mut spec = if cfg!(windows) {
        let mut s = ProcSpec::new("spec-test-stdin", "findstr");
        s.argv = vec!["^".into()];
        s
    } else {
        ProcSpec::new("spec-test-stdin", "/bin/cat")
    };
    spec.stdin = Some("hello\nworld\n".into());
    let out = SpecProcRunner.run(spec, None).await;
    assert_eq!(out.code, Some(0), "{out:?}");
    assert_eq!(lines(&out.stdout), ["hello", "world"]);
}

#[tokio::test]
async fn a_timeout_kills_the_child_and_unregisters_it() {
    let label = "spec-test-timeout";
    let mut spec = sleeper(label);
    spec.timeout = Some(Duration::from_millis(300));
    let started = Instant::now();
    let out = SpecProcRunner.run(spec, None).await;
    assert!(out.timed_out, "{out:?}");
    assert!(!out.cancelled);
    assert_eq!(out.code, None);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(
        !global().labels().contains(&label),
        "a timed-out run must leave nothing registered"
    );
}

#[tokio::test]
async fn a_cancel_kills_the_child_and_says_so() {
    let label = "spec-test-cancel";
    let token = CancellationToken::new();
    let mut spec = sleeper(label);
    spec.cancel = Some(token.clone());
    let run = tokio::spawn(SpecProcRunner.run(spec, None));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(global().labels().contains(&label), "registered while alive");
    token.cancel();
    let out = run.await.expect("the run task");
    assert!(out.cancelled, "{out:?}");
    assert!(!out.timed_out);
    assert_eq!(out.code, None);
    assert!(!global().labels().contains(&label));
}

#[tokio::test]
async fn output_past_max_buffer_is_truncated_not_held() {
    let mut spec = if cfg!(windows) {
        let mut s = ProcSpec::new("spec-test-cap", "powershell");
        s.argv = vec![
            "-NoProfile".into(),
            "-Command".into(),
            "[Console]::Out.Write('x' * 2097152)".into(),
        ];
        s
    } else {
        shell(
            "spec-test-cap",
            "head -c 2097152 /dev/zero | tr '\\0' x",
            "",
        )
    };
    spec.max_buffer = 1024 * 1024;
    spec.timeout = Some(Duration::from_secs(60));
    let out = SpecProcRunner.run(spec, None).await;
    assert_eq!(out.code, Some(0), "{:?}", (out.code, out.timed_out));
    assert!(out.truncated);
    assert_eq!(out.stdout.len(), 1024 * 1024);
}

#[tokio::test]
async fn on_line_sees_each_stdout_line() {
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = seen.clone();
    let spec = shell(
        "spec-test-lines",
        "printf 'a\\nb\\r\\nc'",
        "echo a& echo b& echo c",
    );
    let out = SpecProcRunner
        .run(
            spec,
            Some(Box::new(move |l: &str| {
                sink.lock().expect("sink").push(l.trim().to_string());
            })),
        )
        .await;
    assert_eq!(out.code, Some(0), "{out:?}");
    assert_eq!(*seen.lock().expect("seen"), ["a", "b", "c"]);
}

/// `run_streamed` hands over the raw text of both pipes as it arrives: a bare `\r` redraw is not a
/// line break, each pipe is tagged, and the capture is the same as `run`'s.
#[cfg(unix)]
#[tokio::test]
async fn run_streamed_sees_both_pipes_raw() {
    let seen = Arc::new(Mutex::new(Vec::<(Pipe, String)>::new()));
    let sink = seen.clone();
    let spec = shell(
        "spec-test-streamed",
        "printf 'out 1\\rout 2\\n'; printf 'err 1\\r 50%%\\r' >&2",
        "",
    );
    let out = SpecProcRunner
        .run_streamed(
            spec,
            Box::new(move |pipe: Pipe, text: &str| {
                sink.lock().expect("sink").push((pipe, text.to_string()));
            }),
        )
        .await;
    assert_eq!(out.code, Some(0), "{out:?}");
    let seen = seen.lock().expect("seen");
    let of = |pipe: Pipe| -> String {
        seen.iter()
            .filter(|(p, _)| *p == pipe)
            .map(|(_, t)| t.as_str())
            .collect()
    };
    assert_eq!(of(Pipe::Stdout), "out 1\rout 2\n");
    assert_eq!(of(Pipe::Stderr), "err 1\r 50%\r");
    assert_eq!(out.stdout, "out 1\rout 2\n");
    assert_eq!(out.stderr, "err 1\r 50%\r");
}

/// A multi-byte character split across two reads is delivered whole, never as replacement
/// characters.
#[cfg(unix)]
#[tokio::test]
async fn run_streamed_never_cuts_a_character_in_half() {
    let seen = Arc::new(Mutex::new(String::new()));
    let sink = seen.clone();
    // U+00E9 is C3 A9; the sleep makes the two bytes arrive in separate reads.
    let spec = shell(
        "spec-test-utf8",
        "printf 'caf\\303'; sleep 0.3; printf '\\251 ok'",
        "",
    );
    let out = SpecProcRunner
        .run_streamed(
            spec,
            Box::new(move |_pipe: Pipe, text: &str| {
                sink.lock().expect("sink").push_str(text);
            }),
        )
        .await;
    assert_eq!(out.code, Some(0), "{out:?}");
    assert_eq!(*seen.lock().expect("seen"), "caf\u{e9} ok");
}

#[tokio::test]
async fn a_missing_program_is_a_spawn_error_not_a_flag() {
    let spec = ProcSpec::new("spec-test-missing", "gamelib-spec-no-such-program");
    let out = SpecProcRunner.run(spec, None).await;
    assert_eq!(out.code, None);
    assert!(!out.timed_out && !out.cancelled && !out.truncated);
    assert!(
        out.stderr.contains("gamelib-spec-no-such-program"),
        "{out:?}"
    );
    assert!(!global().labels().contains(&"spec-test-missing"));
}

/// The shell exits at once and leaves a child of its own holding the pipe: the run is still going when
/// the timeout ends it, and what the shell left goes too.
#[cfg(unix)]
#[tokio::test]
async fn a_timeout_kills_what_an_exited_child_left_holding_the_pipe() {
    let mut spec = ProcSpec::new("spec-test-left-behind", "/bin/sh");
    spec.argv = vec!["-c".into(), "sleep 30 & echo $!".into()];
    spec.post_exit = gamelib_core::process::PostExit::UntilClosed;
    spec.timeout = Some(Duration::from_millis(700));
    let out = SpecProcRunner.run(spec, None).await;
    assert!(out.timed_out, "{out:?}");
    let left: u32 = out.stdout.trim().parse().expect("the pid the shell wrote");
    let deadline = Instant::now() + Duration::from_secs(5);
    while gamelib_proc::probe::is_alive(left) {
        assert!(Instant::now() < deadline, "{left} outlived the timeout");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The timeout reaches what the child started, not only the child (a winetricks run that hangs in
/// a wine process). The child backgrounds a sleeper and prints its pid.
#[cfg(unix)]
#[tokio::test]
async fn a_timeout_kills_the_grandchild_too() {
    use gamelib_proc::probe::is_alive;
    let pid = Arc::new(Mutex::new(None::<u32>));
    let sink = pid.clone();
    let mut spec = shell("spec-test-tree-timeout", "sleep 30 & echo $!; wait", "");
    spec.timeout = Some(Duration::from_millis(800));
    let out = SpecProcRunner
        .run(
            spec,
            Some(Box::new(move |l: &str| {
                *sink.lock().expect("sink") = l.trim().parse().ok();
            })),
        )
        .await;
    assert!(out.timed_out, "{out:?}");
    let grandchild = pid
        .lock()
        .expect("pid")
        .expect("the child printed its sleeper's pid");
    let deadline = Instant::now() + Duration::from_secs(10);
    while is_alive(grandchild) {
        assert!(
            Instant::now() < deadline,
            "grandchild {grandchild} outlived the timed-out run"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A descendant that keeps the output pipe open after the child exits does not hold the run open.
#[cfg(unix)]
#[tokio::test]
async fn a_daemonised_descendant_holding_the_pipe_does_not_stall_the_run() {
    let spec = shell("spec-test-daemon", "sleep 8 & echo done", "");
    let started = Instant::now();
    let out = SpecProcRunner.run(spec, None).await;
    assert_eq!(out.code, Some(0), "{out:?}");
    assert_eq!(lines(&out.stdout), ["done"]);
    assert!(
        started.elapsed() < Duration::from_secs(6),
        "the run waited {:?} for a descendant's pipe",
        started.elapsed()
    );
}

/// Kills every recorded pid when dropped, on pass or panic, so a red arm leaves no idle stand-in
/// behind (the same helper as tests/orphans.rs's `Strays`).
struct Strays(Vec<u32>);

impl Drop for Strays {
    fn drop(&mut self) {
        for pid in &self.0 {
            kill_pid(*pid);
        }
    }
}

#[cfg(unix)]
fn kill_pid(pid: u32) {
    // SAFETY: signals one pid the stand-in reported to this test; no pointers are dereferenced.
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGKILL);
    }
}

#[cfg(windows)]
fn kill_pid(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    // SAFETY: OpenProcess takes plain values and returns null on failure; a valid handle is
    // terminated and closed exactly once.
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !h.is_null() {
            TerminateProcess(h, 1);
            CloseHandle(h);
        }
    }
}

/// A spec that runs the stand-in binary in `mode`, with a fake-profile environment and `go` on
/// stdin. The pids the child prints (one per line) are collected into the returned list.
fn standin_spec(
    home: &FakeHome,
    label: &'static str,
    mode: &str,
) -> (ProcSpec, Arc<Mutex<Vec<u32>>>, LineSink) {
    let mut spec = ProcSpec::new(label, env!("CARGO_BIN_EXE_gamelib-proc-standin"));
    spec.argv = vec![mode.into()];
    spec.env = fake_env(home);
    spec.stdin = Some("go\n".into());
    let pids = Arc::new(Mutex::new(Vec::<u32>::new()));
    let sink = pids.clone();
    let on_line: LineSink = Box::new(move |l: &str| {
        if let Ok(pid) = l.trim().parse::<u32>() {
            sink.lock().expect("sink").push(pid);
        }
    });
    (spec, pids, on_line)
}

/// WR-03: a child that ends on its own leaves what it started running, on every OS (the old Node
/// runner and unix always did; Windows closed the kill-on-close Job on the clean exit and killed it).
/// The grandchild must stay alive through a bounded observation window, polled, never one sleep.
#[tokio::test]
async fn a_clean_exit_leaves_what_the_child_started_running() {
    use gamelib_proc::probe::is_alive;
    let home = FakeHome::new("gamelib-spec-detach");
    let label = "spec-test-detach";
    let (spec, pids, on_line) = standin_spec(&home, label, "detach");
    let out = SpecProcRunner.run(spec, Some(on_line)).await;
    let grandchild = *pids
        .lock()
        .expect("pids")
        .first()
        .expect("the child printed its grandchild's pid");
    let _strays = Strays(vec![grandchild]);
    assert_eq!(out.code, Some(0), "{out:?}");
    assert!(!out.timed_out && !out.cancelled, "{out:?}");
    assert!(
        !global().labels().contains(&label),
        "a finished run must leave nothing registered"
    );
    let window = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < window {
        assert!(
            is_alive(grandchild),
            "grandchild {grandchild} died with the clean exit of its parent"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Close=kill still holds on a timeout, on Windows too: the stand-in's grandchild dies with the
/// timed-out child (the Windows twin of `a_timeout_kills_the_grandchild_too`).
#[tokio::test]
async fn a_timeout_kills_the_standin_grandchild_too() {
    use gamelib_proc::probe::is_alive;
    let home = FakeHome::new("gamelib-spec-tree-timeout");
    let (mut spec, pids, on_line) = standin_spec(&home, "spec-test-standin-timeout", "spec-tree");
    spec.timeout = Some(Duration::from_millis(800));
    let out = SpecProcRunner.run(spec, Some(on_line)).await;
    assert!(out.timed_out, "{out:?}");
    let grandchild = *pids
        .lock()
        .expect("pids")
        .get(1)
        .expect("the child printed its own pid then its grandchild's");
    let _strays = Strays(vec![grandchild]);
    let deadline = Instant::now() + Duration::from_secs(10);
    while is_alive(grandchild) {
        assert!(
            Instant::now() < deadline,
            "grandchild {grandchild} outlived the timed-out run"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
