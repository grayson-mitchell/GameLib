//! The phase's sidecar-absent proof (98.4-13): links, quit, sign-in capture and boot need no Node sidecar, and the
//! shell keeps it that way.
//!
//! Each of plans 98.4-05 to 98.4-11 proved its own slice with `sidecar_absent_*` tests over a router with no sidecar
//! behind it, and 98.5-01 turned the spawn off. This module is what fails if that regresses *around* those tests: a native
//! module reaching for a sidecar state, a quit gesture or link source that stops calling the Rust path, `run_setup`
//! starting the link sources before the router exists or the boot work before the connectivity owner, a renderer channel
//! with no native handler, a relay command that falls back after a router miss, production code or `Cargo.toml` gaining
//! what a spawn needs, or the per-module tests being deleted.
//!
//! Every pin reads source text through `include_str!` after dropping comment lines (and the module's own `mod tests`), so
//! a comment cannot satisfy a pin. Every pin is a pure function over text, and a planted-text self-test feeds it a reordered
//! or renamed copy to prove it can fail.
//!
//! Test-only: nothing in this module ships. All of it sits in `mod tests` so the TypeScript source-text gates, which read the
//! shell's production text with test modules stripped, do not read these pins' needles as shell code.

#[cfg(test)]
mod tests {
    use crate::ipc_contract::{
        IPC_INVALID_CHANNEL_MARKER, NATIVE_INVOKE_CHANNELS, NATIVE_SEND_CHANNELS, RENDERER_CHANNELS,
    };
    use crate::relay_commands::{no_native_handler, relay_channel_verdict};

    /// `src` up to (not including) its own `mod tests`, so a test's fixture text cannot satisfy a pin over production code.
    fn production(src: &str) -> &str {
        match src.find("\n#[cfg(test)]\nmod tests") {
            Some(at) => &src[..at],
            None => src,
        }
    }

    /// `text` without its comment lines (a `//` line, doc or plain), so a comment cannot satisfy a pin.
    fn without_comments(text: &str) -> String {
        text.lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The production code of `src` with comments dropped.
    fn code(src: &str) -> String {
        without_comments(production(src))
    }

    /// The body of the top-level `fn` that starts at `signature` in `code`: up to the next column-0 `}`. `Err` when absent.
    fn fn_body<'a>(code: &'a str, signature: &str) -> Result<&'a str, String> {
        let start = code
            .find(signature)
            .ok_or_else(|| format!("`{signature}` is not in the source"))?;
        let rest = &code[start..];
        let end = rest.find("\n}\n").unwrap_or(rest.len());
        Ok(&rest[..end])
    }

    // ---- Pin 1: the five native modules never name the sidecar state. ----

    /// The type the five modules must not reach for. Built in pieces so this file's own text does not name it either.
    fn sidecar_state_name() -> String {
        ["Sidecar", "State"].concat()
    }

    fn check_no_sidecar_state(modules: &[(&str, &str)]) -> Result<(), String> {
        let needle = sidecar_state_name();
        let offenders: Vec<&str> = modules
            .iter()
            .filter(|(_, src)| code(src).contains(&needle))
            .map(|(name, _)| *name)
            .collect();
        if offenders.is_empty() {
            Ok(())
        } else {
            Err(format!("{offenders:?} name `{needle}`"))
        }
    }

    fn native_modules() -> [(&'static str, &'static str); 5] {
        [
            ("quit_native.rs", include_str!("quit_native.rs")),
            ("links_native.rs", include_str!("links_native.rs")),
            (
                "frontend_ready_native.rs",
                include_str!("frontend_ready_native.rs"),
            ),
            ("oauth_native.rs", include_str!("oauth_native.rs")),
            ("boot_native.rs", include_str!("boot_native.rs")),
        ]
    }

    // ---- Pin 2: every quit route calls the Rust quit path. ----

    /// `Ok` when `haystack` contains `needle`; the error names which route lost its call.
    fn route_calls(route: &str, haystack: &str, needle: &str) -> Result<(), String> {
        if haystack.contains(needle) {
            Ok(())
        } else {
            Err(format!("{route}: no `{needle}`"))
        }
    }

    fn check_quit_routes(main: &str, veto: &str, router: &str, quit: &str) -> Result<(), String> {
        let (main, veto, router, quit) = (code(main), code(veto), code(router), code(quit));
        route_calls(
            "tray Quit",
            &main,
            "\"quit\" => quit_native::quit_from_app(app_handle, \"tray Quit\")",
        )?;
        route_calls(
            "window close",
            &main,
            "quit_native::quit_from_app(&close_app_handle, \"window close\")",
        )?;
        route_calls(
            "app menu (Cmd+Q)",
            &veto,
            "quit_from_app(app_handle, \"Cmd+Q\")",
        )?;
        route_calls("Dock Quit", &veto, "quit_from_app(app, \"Dock Quit\")")?;
        route_calls(
            "the `quit` channel",
            &router,
            "(\"quit\", SendPayload::Quit) => quit_native::run_quit_send(ctx)",
        )?;
        // The gestures and the channel meet in one function: both end in `request_quit(`.
        route_calls(
            "quit_from_app",
            fn_body(&quit, "fn quit_from_app(")?,
            "request_quit(",
        )?;
        route_calls(
            "run_quit_send",
            fn_body(&quit, "fn run_quit_send(")?,
            "request_quit(",
        )?;
        Ok(())
    }

    // ---- Pin 3: every link source dispatches in Rust. ----

    fn check_link_sources(main: &str, intake: &str, pipe: &str) -> Result<(), String> {
        let (main, intake, pipe) = (code(main), code(intake), code(pipe));
        let call = "links_native::dispatch_from_app(";
        for (name, haystack, source) in [
            (
                "second instance (unix accept loop)",
                &main,
                "\"second instance\"",
            ),
            ("OS deep link worker", &intake, "\"OS deep link\""),
            ("cold start argv", &main, "\"cold start\""),
            ("Windows pipe", &pipe, "\"windows pipe\""),
        ] {
            // The call and its source label sit on one statement, so a call that is kept under another label still fails here.
            let ok = haystack.match_indices(call).any(|(at, _)| {
                let statement_end = haystack[at..].find(';').map_or(haystack.len(), |e| at + e);
                haystack[at..statement_end].contains(source)
            });
            if !ok {
                return Err(format!("{name}: no `{call}` labelled {source}"));
            }
        }
        Ok(())
    }

    // ---- Pin 4: run_setup's ordering. ----

    /// The position of `needle` in `body`, which must hold it exactly once.
    fn once(body: &str, needle: &str) -> Result<usize, String> {
        let n = body.matches(needle).count();
        if n == 1 {
            Ok(body.find(needle).expect("counted once"))
        } else {
            Err(format!(
                "`{needle}` appears {n} times in run_setup, not once"
            ))
        }
    }

    fn check_run_setup_order(main: &str) -> Result<(), String> {
        let main = code(main);
        let body = fn_body(&main, "fn run_setup(")?;
        let connectivity = once(body, "connectivity_native::start_connectivity(")?;
        let router = once(body, "app.manage(NativeRouter::new(")?;
        let activate = once(body, "signin_dispatch::activate()")?;
        let boot = once(body, "boot_native::start(")?;
        let accept_loop = once(body, "start_single_instance_accept_loop(")?;
        let deep_link = once(body, "install_os_deep_link_handler(")?;
        let cold = once(body, "dispatch_cold_start_link(")?;
        let before = |a: usize, b: usize, why: &str| {
            if a < b {
                Ok(())
            } else {
                Err(why.to_string())
            }
        };
        before(
            connectivity,
            boot,
            "the connectivity owner starts before the boot jobs",
        )?;
        before(
            connectivity,
            activate,
            "the connectivity owner starts before the sign-in activation",
        )?;
        for (name, at) in [
            ("the single-instance accept loop", accept_loop),
            ("the OS deep-link handler", deep_link),
            ("the cold-start link", cold),
        ] {
            before(
                router,
                at,
                &format!("the native router is managed before {name} can deliver a link"),
            )?;
        }
        Ok(())
    }

    // ---- Pin 5: every renderer channel has a native handler, and the relay has no fallback. ----

    fn channels_left_on_the_sidecar() -> Vec<&'static str> {
        RENDERER_CHANNELS
            .iter()
            .copied()
            .filter(|c| !NATIVE_INVOKE_CHANNELS.contains(c) && !NATIVE_SEND_CHANNELS.contains(c))
            .collect()
    }

    // ---- Pin 6: the phase kept its sidecar-absent tests. ----

    /// Test functions named `sidecar_absent_*` in `src`, counted on code lines (a comment naming one does not count).
    fn count_absent_tests(src: &str) -> usize {
        let prefix = ["fn sidecar_", "absent_"].concat();
        without_comments(src)
            .lines()
            .filter(|l| l.trim_start().starts_with(&prefix))
            .count()
    }

    /// `(name, source, floor)`: what each plan wrote.
    fn absent_floors() -> [(&'static str, &'static str, usize); 6] {
        [
            (
                "quit_native.rs (98.4-05)",
                include_str!("quit_native.rs"),
                4,
            ),
            (
                "native_router.rs, the quit channel (98.4-06)",
                include_str!("native_router.rs"),
                2,
            ),
            (
                "links_native.rs (98.4-07)",
                include_str!("links_native.rs"),
                4,
            ),
            (
                "frontend_ready_native.rs (98.4-09)",
                include_str!("frontend_ready_native.rs"),
                3,
            ),
            (
                "oauth_native.rs (98.4-10)",
                include_str!("oauth_native.rs"),
                4,
            ),
            (
                "boot_native.rs (98.4-11)",
                include_str!("boot_native.rs"),
                5,
            ),
        ]
    }

    fn check_absent_floors(floors: &[(&str, &str, usize)]) -> Result<(), String> {
        let short: Vec<String> = floors
            .iter()
            .filter_map(|(name, src, floor)| {
                let n = count_absent_tests(src);
                (n < *floor).then(|| format!("{name}: {n} < {floor}"))
            })
            .collect();
        if short.is_empty() {
            Ok(())
        } else {
            Err(short.join("; "))
        }
    }

    /// Every `.rs` file under the shell's `src/`, read at run time, so a sidecar-absent test added anywhere counts.
    fn absent_tests_in_the_shell() -> usize {
        fn walk(dir: &std::path::Path, total: &mut usize) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, total);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        *total += count_absent_tests(&text);
                    }
                }
            }
        }
        let mut total = 0;
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut total,
        );
        total
    }

    // ---- Pin 7: the shell starts no sidecar process (98.5-01). ----

    /// The shell plugin's dependency name, built in pieces like every needle here.
    fn shell_plugin_dependency() -> String {
        ["tauri-plugin-", "shell"].concat()
    }

    /// What production shell code would need to spawn the sidecar again: `(what, needle)`.
    ///
    /// Every approved spawn route (`gamelib-proc`, `ProcSpec`) is used all over the shell, so the pin matches what a
    /// respawn must name instead: the Node program (as a literal or a resolved path) or the sidecar entry.
    fn spawn_needles() -> [(&'static str, String); 10] {
        [
            (
                "the shell plugin's crate path",
                ["tauri_plugin_", "shell"].concat(),
            ),
            ("the sidecar builder call", [".side", "car("].concat()),
            (
                "the sidecar binary name",
                ["\"gamelib-", "sidecar"].concat(),
            ),
            (
                "a spawn of the Node program",
                ["Command::new(", "\"node"].concat(),
            ),
            (
                "a spawn of a resolved Node path",
                ["Command::new(", "node"].concat(),
            ),
            (
                "a spawn of a borrowed Node path",
                ["Command::new(", "&node"].concat(),
            ),
            ("the Node program as a literal", ["\"no", "de\""].concat()),
            (
                "the Windows Node program as a literal",
                ["\"no", "de.exe\""].concat(),
            ),
            ("the sidecar entry script", ["sidecar", ".js"].concat()),
            (
                "the sidecar entry variable",
                ["GAMELIB_SIDECAR", "_ENTRY"].concat(),
            ),
        ]
    }

    /// `manifest` declares the shell plugin as a dependency (a comment naming it does not count).
    fn declares_shell_plugin(manifest: &str) -> bool {
        let name = shell_plugin_dependency();
        manifest.lines().map(str::trim_start).any(|line| {
            line.strip_prefix(&name)
                .is_some_and(|rest| rest.trim_start().starts_with(['=', '.']))
                || (line.starts_with('[') && line.contains(&format!("dependencies.{name}]")))
        })
    }

    fn check_no_spawn(files: &[(&str, &str)], manifest: &str) -> Result<(), String> {
        let mut offenders = Vec::new();
        for (name, src) in files {
            let code = code(src);
            for (what, needle) in spawn_needles() {
                if code.contains(&needle) {
                    offenders.push(format!("{name}: {what}"));
                }
            }
        }
        if declares_shell_plugin(manifest) {
            offenders.push("Cargo.toml: depends on the shell plugin".to_string());
        }
        if offenders.is_empty() {
            Ok(())
        } else {
            Err(offenders.join("; "))
        }
    }

    /// Every `.rs` file under the shell's `src/` with its text, read at run time, so a spawn added anywhere is seen.
    fn shell_sources() -> Vec<(String, String)> {
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).expect("shell source dir").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).expect("shell source file");
                    // The CRLF of a Windows checkout would hide the `mod tests` cut.
                    out.push((path.display().to_string(), text.replace("\r\n", "\n")));
                }
            }
        }
        let mut out = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut out,
        );
        out
    }

    const MANIFEST: &str = include_str!("../Cargo.toml");

    #[test]
    fn sidecar_absent_no_spawn_in_production_shell_code() {
        let sources = shell_sources();
        assert!(
            sources.iter().any(|(name, _)| name.ends_with("main.rs")) && sources.len() > 50,
            "the walk found {} files, so the pin would be vacuous",
            sources.len()
        );
        let files: Vec<(&str, &str)> = sources
            .iter()
            .map(|(name, src)| (name.as_str(), src.as_str()))
            .collect();
        check_no_spawn(&files, MANIFEST).expect("the shell can start a sidecar process again");
    }

    #[test]
    fn sidecar_absent_no_spawn_pin_fails_on_planted_text() {
        for (what, needle) in spawn_needles() {
            let planted = format!("fn f() {{\n    {needle};\n}}\n");
            assert!(
                check_no_spawn(&[("planted.rs", &planted)], "").is_err(),
                "{what} in production text must fail"
            );
            let comment = format!("// {needle} is gone\nfn f() {{}}\n");
            assert!(
                check_no_spawn(&[("comment.rs", &comment)], "").is_ok(),
                "{what} in a comment passes"
            );
            let in_tests = format!(
                "fn f() {{}}\n#[cfg(test)]\nmod tests {{\n    fn g() {{ {needle}; }}\n}}\n"
            );
            assert!(
                check_no_spawn(&[("tests.rs", &in_tests)], "").is_ok(),
                "{what} in a test module passes"
            );
        }
        let name = shell_plugin_dependency();
        for planted in [
            format!("[dependencies]\n{name} = \"2\"\n"),
            format!("[dependencies]\n{name}.workspace = true\n"),
            format!("[dependencies.{name}]\nversion = \"2\"\n"),
        ] {
            assert!(check_no_spawn(&[], &planted).is_err(), "{planted}");
        }
        assert!(check_no_spawn(&[], &format!("# {name} = \"2\"\n")).is_ok());
    }

    #[test]
    fn sidecar_absent_no_spawn_pin_sees_a_respawn_through_the_approved_routes() {
        let refused = |line: &str| {
            let planted = format!("fn f() {{\n    {line};\n}}\n");
            check_no_spawn(&[("planted.rs", &planted)], "")
                .err()
                .unwrap_or_default()
        };
        for (line, what) in [
            (
                "spawn_helper(Command::new(node_path), \"backend\")",
                "a resolved Node path",
            ),
            (
                "spawn_helper_tokio(&mut tokio::process::Command::new(&node), \"backend\")",
                "a borrowed Node path",
            ),
            (
                "ProcSpec::new(\"backend\", \"node\")",
                "the Node program as a literal",
            ),
            (
                "ProcRunner::helper(\"backend\").run(\"node.exe\", argv, limit)",
                "the Windows Node program",
            ),
            (
                "let entry = dir.join(\"build/main/sidecar.js\")",
                "the sidecar entry script",
            ),
            (
                "std::env::var(\"GAMELIB_SIDECAR_ENTRY\")",
                "the sidecar entry variable",
            ),
        ] {
            let error = refused(line);
            assert!(
                error.contains(what),
                "`{line}` must fail as {what}: {error}"
            );
        }
        // The same routes running something else pass.
        for line in [
            "spawn_helper(Command::new(\"osascript\"), \"probe\")",
            "ProcSpec::new(\"vc\", program)",
            "ProcRunner::helper(\"probe\").run(\"pgrep\", argv, limit)",
        ] {
            assert_eq!(refused(line), "", "{line}");
        }
    }

    const MAIN: &str = include_str!("main.rs");
    const RELAY: &str = include_str!("relay_commands.rs");
    const VETO: &str = include_str!("terminate_veto.rs");
    const ROUTER: &str = include_str!("native_router.rs");
    const QUIT: &str = include_str!("quit_native.rs");
    const INTAKE: &str = include_str!("deep_link_intake.rs");
    const PIPE: &str = include_str!("single_instance/windows_pipe.rs");

    #[test]
    fn no_native_module_names_the_sidecar_state() {
        check_no_sidecar_state(&native_modules())
            .expect("a native module reaches for the sidecar state");
    }

    #[test]
    fn the_sidecar_state_pin_fails_on_planted_text() {
        let planted = format!("fn f(s: &{}) {{}}", sidecar_state_name());
        assert!(check_no_sidecar_state(&[("planted.rs", &planted)]).is_err());
        // A comment naming it does not count, and neither does a test module's fixture text.
        let comment = format!("// the {} is gone\nfn f() {{}}", sidecar_state_name());
        assert!(check_no_sidecar_state(&[("comment.rs", &comment)]).is_ok());
        let in_tests = format!(
            "fn f() {{}}\n#[cfg(test)]\nmod tests {{\n    // {}\n    fn g(_: {}) {{}}\n}}\n",
            sidecar_state_name(),
            sidecar_state_name()
        );
        assert!(check_no_sidecar_state(&[("tests.rs", &in_tests)]).is_ok());
    }

    #[test]
    fn every_quit_route_calls_the_rust_quit_path() {
        check_quit_routes(MAIN, VETO, ROUTER, QUIT).expect("a quit route left the Rust quit path");
    }

    #[test]
    fn the_quit_pin_fails_on_a_renamed_or_commented_route() {
        // A renamed call fails.
        let renamed_tray = MAIN.replace(
            "\"quit\" => quit_native::quit_from_app(app_handle, \"tray Quit\")",
            "\"quit\" => legacy_quit(app_handle, \"tray Quit\")",
        );
        assert_ne!(renamed_tray, MAIN, "the planted edit must change the text");
        assert!(check_quit_routes(&renamed_tray, VETO, ROUTER, QUIT).is_err());
        let renamed_dock = VETO.replace("quit_from_app(app, \"Dock Quit\")", "legacy_quit(app)");
        assert_ne!(renamed_dock, VETO);
        assert!(check_quit_routes(MAIN, &renamed_dock, ROUTER, QUIT).is_err());
        // A quit path that stops asking the Rust quit fails.
        let no_request = QUIT.replace("let _ = request_quit(", "let _ = legacy_quit(");
        assert_ne!(no_request, QUIT);
        assert!(check_quit_routes(MAIN, VETO, ROUTER, &no_request).is_err());
        // The same call turned into a comment does not satisfy the pin.
        let commented = MAIN.replace(
            "quit_native::quit_from_app(&close_app_handle, \"window close\");",
            "// quit_native::quit_from_app(&close_app_handle, \"window close\");",
        );
        assert_ne!(commented, MAIN);
        assert!(check_quit_routes(&commented, VETO, ROUTER, QUIT).is_err());
    }

    #[test]
    fn every_link_source_dispatches_in_rust() {
        check_link_sources(MAIN, INTAKE, PIPE).expect("a link source stopped dispatching in Rust");
    }

    #[test]
    fn the_link_pin_fails_on_a_renamed_or_relabelled_source() {
        let renamed = PIPE.replace("links_native::dispatch_from_app(", "legacy_forward(");
        assert_ne!(renamed, PIPE);
        assert!(check_link_sources(MAIN, INTAKE, &renamed).is_err());
        let relabelled = MAIN.replace("\"cold start\"", "\"startup\"");
        assert_ne!(relabelled, MAIN);
        assert!(check_link_sources(&relabelled, INTAKE, PIPE).is_err());
        let relabelled_intake = INTAKE.replace("\"OS deep link\"", "\"deep link\"");
        assert_ne!(relabelled_intake, INTAKE);
        assert!(check_link_sources(MAIN, &relabelled_intake, PIPE).is_err());
        let renamed_intake = INTAKE.replace("links_native::dispatch_from_app(", "legacy_forward(");
        assert_ne!(renamed_intake, INTAKE);
        assert!(check_link_sources(MAIN, &renamed_intake, PIPE).is_err());
    }

    #[test]
    fn run_setup_orders_the_router_before_the_link_sources_and_the_connectivity_before_the_boot_work(
    ) {
        check_run_setup_order(MAIN).expect("run_setup's order changed");
    }

    #[test]
    fn the_order_pin_fails_on_a_reordered_run_setup() {
        let swap = |a: &str, b: &str| {
            let pa = MAIN.find(a).expect(a);
            let pb = MAIN.find(b).expect(b);
            assert_ne!(pa, pb);
            // Exchanging the two statements' first lines is enough to reverse their order.
            let (lo, hi, first, second) = if pa < pb {
                (pa, pb, a, b)
            } else {
                (pb, pa, b, a)
            };
            let mut out = String::new();
            out.push_str(&MAIN[..lo]);
            out.push_str(second);
            out.push_str(&MAIN[lo + first.len()..hi]);
            out.push_str(first);
            out.push_str(&MAIN[hi + second.len()..]);
            out
        };
        // Connectivity started after the boot jobs.
        let late_connectivity = swap(
            "connectivity_native::start_connectivity(",
            "boot_native::start(",
        );
        assert!(check_run_setup_order(&late_connectivity).is_err());
        // A link source started before the router exists.
        let early_link = swap(
            "app.manage(NativeRouter::new(",
            "install_os_deep_link_handler(app)",
        );
        assert!(check_run_setup_order(&early_link).is_err());
        // The activation before the connectivity owner.
        let late_activate = swap(
            "connectivity_native::start_connectivity(",
            "signin_dispatch::activate()",
        );
        assert!(check_run_setup_order(&late_activate).is_err());
        // A landmark that is gone is an error, not a pass.
        let gone = MAIN.replace("boot_native::start(", "boot_native::begin(");
        assert!(check_run_setup_order(&gone).is_err());
    }

    #[test]
    fn every_renderer_channel_is_native() {
        let left = channels_left_on_the_sidecar();
        assert!(left.is_empty(), "no native handler for {left:?}");
        assert!(
            !RENDERER_CHANNELS.is_empty(),
            "an empty contract would make the pin vacuous"
        );
    }

    /// Both relay commands answer a router miss with `no_native_handler` and nothing else.
    fn check_relay_has_no_fallback(relay: &str) -> Result<(), String> {
        let relay = code(relay);
        route_calls(
            "sidecar_invoke",
            fn_body(&relay, "fn sidecar_invoke(")?,
            "None => Err(no_native_handler(&channel)),",
        )?;
        let send = fn_body(&relay, "fn sidecar_send(")?;
        route_calls("sidecar_send", send, "Err(no_native_handler(&channel))")
    }

    #[test]
    fn sidecar_absent_relay_refuses_an_unowned_renderer_channel() {
        // An allow-listed name passes the verdict, so a router miss is what has to refuse it.
        let channel = RENDERER_CHANNELS.first().expect("a renderer channel");
        assert!(relay_channel_verdict(channel).is_ok());
        let refusal = no_native_handler(channel);
        assert!(refusal.starts_with(IPC_INVALID_CHANNEL_MARKER), "{refusal}");
        assert!(refusal.contains(channel), "{refusal}");
        check_relay_has_no_fallback(RELAY)
            .expect("a relay command answers a router miss otherwise");
        // The pin itself can fail: a fallback in place of the refusal.
        let planted = RELAY.replace(
            "None => Err(no_native_handler(&channel)),",
            "None => fallback(channel).await,",
        );
        assert_ne!(planted, RELAY);
        assert!(check_relay_has_no_fallback(&planted).is_err());
    }

    #[test]
    fn the_phase_kept_its_sidecar_absent_tests() {
        check_absent_floors(&absent_floors()).expect("a module lost its sidecar-absent tests");
        let total = absent_tests_in_the_shell();
        assert!(
            total >= 22,
            "the shell has {total} sidecar-absent tests, the phase wrote at least 22"
        );
    }

    #[test]
    fn the_floor_pin_fails_on_a_module_with_too_few_tests() {
        let one = ["#[test]\nfn sidecar_", "absent_a() {}\n"].concat();
        let commented = ["// fn sidecar_", "absent_b() {}\n"].concat();
        let text = format!("{one}{commented}");
        assert_eq!(count_absent_tests(&text), 1);
        assert!(check_absent_floors(&[("planted", &text, 2)]).is_err());
        assert!(check_absent_floors(&[("planted", &text, 1)]).is_ok());
    }
}
