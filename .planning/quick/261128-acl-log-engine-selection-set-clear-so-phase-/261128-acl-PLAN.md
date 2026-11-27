---
phase: quick-261128-acl
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-engine/src/bottles/registry.rs
  - src-tauri/crates/gamelib-engine/src/lib.rs
  - src-tauri/crates/gamelib-engine/src/launch/step.rs
  - src-tauri/crates/gamelib-engine/src/tool_settings.rs
  - src-tauri/crates/gamelib-engine/tests/golden_launch.rs
  - src-tauri/crates/gamelib-engine/tests/golden_bottles.rs
  - src-tauri/src/engine_dispatch.rs
  - .planning/quick/261128-acl-log-engine-selection-set-clear-so-phase-/261128-acl-MAC-RUN-SHEET.md
autonomous: true
requirements:
  - "quick:261128-acl"
  - "todo:2026-11-24-phase-87-owed-live-checks-56b-56c-not-run"

estimate:
  tokens: 90000
  raw_tokens: 90000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "A clear of the Rust engine registry that removes a selection writes exactly one info line through the log it is given: `Engine: <key> selection cleared (was <label>)`, where `<label>` is the removed selection's `log_label()`. A clear of a key that has no selection writes nothing, and a clear given no log writes nothing and still removes"
    - "The set side is unchanged: `set_engine_selection_quiet` still writes its existing `Engine: <key> uses <label>` line once per accepted set and nothing for a refused one (bad key, missing wine binaries). No second set line is added"
    - "The `engine_selection_clear` op, which TS `dropEngineSelection` reaches on every Steam Stop, launch-deadline and launch-error clear, passes `ctx.log`. On the shell that log is `ShellEngineLog`, so the clear reaches `gamelib.log` as an `[INFO]` `[Shell]` line whose body the redactor leaves byte-unchanged (a shell test reads the written gamelib.log)"
    - "`end_engine_launch` and the launch refusal's clear in `launch/step.rs` pass `ctx.log` too. Replays of a TS registry op (golden_bottles, golden_launch `registry-clear`) and unit tests that do not assert lines pass `None`. golden_launch drops only the new Rust-only clear line before comparing with the TS goldens. No golden fixture JSON changes, and every gamelib-engine, gamelib-launch and gamelib-shell test that was green before the change is green after it"
    - "`.planning/quick/261128-acl-log-engine-selection-set-clear-so-phase-/261128-acl-MAC-RUN-SHEET.md` lets the operator run owed checks 56b-1, 56b-2, 56b-3 and 56c-3 on the Mac without reading source. For each check it gives preconditions, numbered exact commands, the expected log lines quoted from the source format strings (the new 56b-1 clear line included), the macOS log path and its rotation, pass/fail/skip criteria and restore steps. It ends with four `### N.` result items in UAT shape (`expected:` inline, `result: pending`)"
    - "The todo `.planning/todos/pending/2026-11-24-phase-87-owed-live-checks-56b-56c-not-run.md` and `.planning/phases/87-engine-wine-and-tools/87-HUMAN-UAT.md` are byte-identical to HEAD"
  artifacts:
    - path: "src-tauri/crates/gamelib-engine/src/bottles/registry.rs"
      provides: "clear_engine_selection_quiet(log, key) and clear_engine_selection(log, key), each writing one info line per real clear; unit tests over set and clear lines"
      contains: "selection cleared (was "
    - path: "src-tauri/crates/gamelib-engine/src/lib.rs"
      provides: "the engine_selection_clear op passes ctx.log; its op test asserts the one clear line"
      contains: "clear_engine_selection_quiet("
    - path: "src-tauri/src/engine_dispatch.rs"
      provides: "the_selection_set_and_clear_lines_reach_gamelib_log_as_shell_info_lines, through build_ctx, ShellEngineLog and a real gamelib-log Logger"
      contains: "the_selection_set_and_clear_lines_reach_gamelib_log_as_shell_info_lines"
    - path: ".planning/quick/261128-acl-log-engine-selection-set-clear-so-phase-/261128-acl-MAC-RUN-SHEET.md"
      provides: "the operator's Mac run sheet for 56b-1, 56b-2, 56b-3 and 56c-3"
      contains: "result: pending"
  key_links:
    - from: "src/backend/storeManagers/steam/engine/engineSync.ts dropEngineSelection"
      to: "src-tauri/crates/gamelib-engine/src/lib.rs engine_selection_clear arm"
      via: "clearEngineSelection in src/backend/enginewine/bottles.ts over rustInvoke"
      pattern: "engine_selection_clear"
    - from: "src-tauri/crates/gamelib-engine/src/lib.rs engine_selection_clear arm"
      to: "Registry::clear_engine_selection_quiet"
      via: "ctx.log.as_deref() passed as the first argument (rustfmt may break the call across lines)"
      pattern: "clear_engine_selection_quiet\\("
    - from: "src-tauri/src/engine_dispatch.rs build_ctx"
      to: "gamelib.log"
      via: "with_log(ShellEngineLog) then crate::shell_log_at (Prefix::Shell)"
      pattern: "with_log\\(Arc::new\\(engine_log\\)\\)"
    - from: "261128-acl-MAC-RUN-SHEET.md 56b-1 expected lines"
      to: "registry.rs format strings"
      via: "verbatim quote of `Engine: <key> uses <label>` and `Engine: <key> selection cleared (was <label>)`"
      pattern: "selection cleared \\(was "
---

<objective>
Make Phase 87's owed live check 56b-1 observable: the Rust engine registry writes one log line when Stop, the deadline
or a launch error clears a title's engine selection. Registration is already logged (`Engine: <key> uses <label>`, wired
to gamelib.log by 87-61); the clear logs nothing today. Then write the operator a Mac run sheet for the four owed checks
56b-1, 56b-2, 56b-3 and 56c-3.

Purpose: the todo `2026-11-24-phase-87-owed-live-checks-56b-56c-not-run` says 56b-1 cannot be observed at all ("there is
no log line, and the badge is independent of the live selection"). The other three each need a precondition the 87-59
gate did not have (a DRM-mode title, CrossOver under `~/Applications`, an undismissed notices store). The sheet tells the
operator how to create each precondition safely and how to undo it.

Output: the registry clear log line with its tests and call-site updates (Task 1), and
`.planning/quick/261128-acl-log-engine-selection-set-clear-so-phase-/261128-acl-MAC-RUN-SHEET.md` (Task 2). This machine is
Windows. Nothing in this plan runs the live checks, and neither the todo file nor 87-HUMAN-UAT.md is edited (the
orchestrator reports back to the user).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.claude/skills/gamelib-conventions/SKILL.md
@.planning/todos/pending/2026-11-24-phase-87-owed-live-checks-56b-56c-not-run.md
@src-tauri/crates/gamelib-engine/src/bottles/registry.rs

Established facts (planner-verified at HEAD b5d8f2fc9, do not re-derive):

- `registry.rs`: `set_engine_selection(log, key, selection)` (L121) delegates to `set_engine_selection_quiet(log, key,
  selection)` (L135). That function already writes `log.info(&format!("Engine: {key} uses {}", selection.log_label()))`
  after validation and before the insert (L150-152), so an accepted set is logged and a refused one is not.
  `clear_engine_selection(key)` (L164) and `clear_engine_selection_quiet(key)` (L172) take no log; the quiet one is
  `lock(&self.selections).remove(key).is_some()`.
- Since 87-61 the shell's `build_ctx` (`src-tauri/src/engine_dispatch.rs` L293-330) calls
  `.with_log(Arc::new(ShellEngineLog::for_home(&user_home)))`. Every `ctx.log` line reaches gamelib.log as a `[Shell]`
  line at the crate's level, through `EngineLineRedactor` (`src-tauri/src/engine_log.rs`). The 87-HUMAN-UAT "deferred
  gap: the shell wires no EngineLog" predates 87-61.
- All clear call sites (grep `clear_engine_selection` over `src-tauri`):
  - production: `gamelib-engine/src/lib.rs` L283-288, the `engine_selection_clear` op;
    `gamelib-engine/src/launch/step.rs` L438 (`refuse`) and L1026 (`end_engine_launch`)
  - tests and replays: `registry.rs` tests (L198-199, L259-260, L264-265), `tool_settings.rs` L547,
    `tests/golden_bottles.rs` L923-926, `tests/golden_launch.rs` L949-951, `src-tauri/src/engine_dispatch.rs` L1235
  - `end_engine_launch` is also called from `gamelib-engine/src/lib.rs` L623 and from the Rust launch funnel
    `src-tauri/crates/gamelib-launch/src/funnel/steps.rs` L85; its signature does not change
- The Steam Stop path is TS: the bottle monitor's stop and the launch-error and deadline paths call
  `dropEngineSelection` (`src/backend/storeManagers/steam/engine/engineSync.ts` L76). That clears the
  `engineSelectionView` (no log) and then calls the Rust op `engine_selection_clear` through `clearEngineSelection` in
  `src/backend/enginewine/bottles.ts`. The TS set, `setSteamEngineSelection`, writes its own
  `Engine: <key> uses <label>` line under `LogPrefix.Backend`. The Rust registration happens in the bottle switch
  (`bottles/switch.rs` L477-490, `register_selection` with `register_quietly`, passing `ctx.log`), so a Steam bridge
  launch writes the same text twice: once as `[Backend]` (TS view) and once as `[Shell]` (Rust registry).
- `crate::testing::RecordingLog` (`gamelib-engine/src/testing.rs` L409-440, `lines() -> Vec<(&'static str, String)>`)
  can be used from the crate's own unit tests, because `Cargo.toml` dev-depends on itself with feature `testing`
  (switch.rs and lifecycle.rs tests already use it).
- golden_launch compares the RecordingLog lines with TS-recorded goldens (L986-997), and drops the Rust-only probe line
  with `is_probe_noise` (L1029). Its cases `fallback-toast-on-every-launch`, `deadline-cancel-by-end-launch` and
  `deadline-end-launch-without-arm` run `select` then `end`. golden_bottles compares its logs too (L1204-1215) and its
  `deltas.json` has an exact-key test, so it gets no new delta.
- Formatter: `npx prettier --file-info` reports `{ "ignored": false, "inferredParser": null }` for
  `src-tauri/crates/gamelib-engine/src/bottles/registry.rs` and `{ "ignored": true, "inferredParser": null }` for the run
  sheet path (measured 2026-11-28). Prettier has no Rust parser and ignores `.planning`, so neither task carries a
  prettier check: rustfmt is Task 1's formatter check, and Task 2 states its omission.
- Rust shutdown contract: this plan spawns nothing and adds no task, timer, registrant or exit work.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1 (tracer): a Stop's engine_selection_clear writes one [Shell] line to gamelib.log; the registry clear takes the log and every call site passes one</name>
  <files>src-tauri/crates/gamelib-engine/src/bottles/registry.rs, src-tauri/crates/gamelib-engine/src/lib.rs, src-tauri/crates/gamelib-engine/src/launch/step.rs, src-tauri/crates/gamelib-engine/src/tool_settings.rs, src-tauri/crates/gamelib-engine/tests/golden_launch.rs, src-tauri/crates/gamelib-engine/tests/golden_bottles.rs, src-tauri/src/engine_dispatch.rs</files>
  <precondition>src-tauri/binaries/ holds a built sidecar for the host triple, which `cargo test --bin gamelib-shell` needs (measured present 2026-11-28: gamelib-sidecar-x86_64-pc-windows-msvc.exe)</precondition>
  <read_first>
    - src-tauri/crates/gamelib-engine/src/bottles/registry.rs (whole file, 273 lines: the API, log_label, the four existing tests)
    - src-tauri/crates/gamelib-engine/src/lib.rs L280-290 (the engine_selection_clear arm), L1433-1448 (test `ctx` builder), L1992-2028 (`the_selection_clear_op_drops_a_selection_quietly`)
    - src-tauri/crates/gamelib-engine/src/launch/step.rs L435-446 (`refuse`) and L1018-1031 (`end_engine_launch`)
    - src-tauri/crates/gamelib-engine/src/testing.rs L409-440 (`RecordingLog`)
    - src-tauri/crates/gamelib-engine/tests/golden_launch.rs L940-955 and L985-1031; tests/golden_bottles.rs L905-930
    - src-tauri/src/engine_dispatch.rs L293-345 (`build_ctx`), L1219-1245 (the registry frame test), L1983-2110 (the macOS-only offline-refusal test: its FixedNow/Utc clock, `gamelib_log::writer::Logger::start`, `ShellEngineLog::with_sink` routed to `crate::shell_log_at_to`, `dispatch_sync`, flush and gamelib.log read)
    - src-tauri/src/engine_log.rs L1-80 (`ShellEngineLog`, `with_sink`, the redaction contract)
  </read_first>
  <behavior>
    - registry: given a RecordingLog, an accepted crossover set for "620" (no build) writes exactly one info line `Engine: 620 uses engine=crossover build=unknown reason=cx-healthy`; a refused set ("abc", and a pinned selection whose wine binaries are absent) writes nothing
    - registry: after that set, `clear_engine_selection_quiet(Some(log), "620")` returns true and writes exactly one info line `Engine: 620 selection cleared (was engine=crossover build=unknown reason=cx-healthy)`; a second call returns false and writes nothing
    - registry: `clear_engine_selection_quiet(None, key)` removes and returns true but writes nothing
    - registry: the notifying `clear_engine_selection(Some(log), key)` writes the same single line and calls the change hook once; a clear of nothing neither logs nor notifies (the existing hook test keeps its assertions under the new signature)
    - registry: clearing a pinned selection (wine and wineserver as temp files) writes `Engine: <key> selection cleared (was engine=pinned name="<label>" version=<v> reason=<r>)`
    - op: on a ctx with a RecordingLog, two `engine_selection_clear` dispatches answer true then false, the change hook count stays 0, and the log holds exactly one line `Engine: 620 selection cleared (was engine=crossover build=unknown reason=cx-healthy)`
    - shell: through `build_ctx` plus a capturing `ShellEngineLog` writing to a real gamelib-log Logger, a pinned set for 206060 and two clears put exactly two lines for 206060 into the written gamelib.log, both `[INFO]` and `[Shell]`. Their bodies are byte-equal to `Engine: 206060 uses engine=pinned name="Wine-Staging 11.20 + DXVK-macOS 1.10.3 (built-in)" version=11.20 reason=cx-missing` and `Engine: 206060 selection cleared (was engine=pinned name="Wine-Staging 11.20 + DXVK-macOS 1.10.3 (built-in)" version=11.20 reason=cx-missing)`
  </behavior>
  <action>
    Step 0, baseline. Before editing anything, run the four test commands of this task's verify block on the unmodified
    tree: gamelib-engine, gamelib-launch, the full `--bin gamelib-shell`, and the workspace check. Record pass and fail
    counts. Any failure already red at baseline is recorded in the SUMMARY with its name and is not fixed here. Jest is
    not involved (CI for jest is ubuntu-only), but a Windows-only Rust red can exist and must not be blamed on this
    change.

    Step 1, tests first. Write the registry and op tests from `<behavior>`, run them, and see them fail (they will not
    compile until the signature changes, which counts as red). Then implement.

    Step 2, the registry (`registry.rs`). Change the two clear methods to take the log first, mirroring
    `set_engine_selection(log, key, selection)`:
    - `clear_engine_selection_quiet(&self, log: Option<&dyn EngineLog>, key: &str) -> bool`
    - `clear_engine_selection(&self, log: Option<&dyn EngineLog>, key: &str)`

    The quiet one takes the removed value from `remove(key)` and drops the map guard before it logs (hold the lock only
    for the remove). When a value was removed and a log is given, it writes one `log.info` line:
    `Engine: {key} selection cleared (was {label})`, where label is the removed selection's `log_label()`. It returns
    whether a value was removed. The notifying one passes the same log to the quiet one and notifies on true, as it does
    today.

    Do NOT add or change a set line. `set_engine_selection_quiet`'s existing `Engine: {key} uses {label}` is already the
    registration line and has reached gamelib.log since 87-61, so a second set line would only duplicate it. The planning
    instruction was to check this before adding anything.

    Update the module doc and the method docs: each real set and each real clear writes one info line through the log
    it is given; a clear of nothing writes nothing; the TS registry logged no clear, so a replay of a TS registry op
    passes `None`. The line carries only the key and the fixed `log_label` text (engine kind, name, version, build,
    reason). It never carries a path, URL, query or token (the `sinks.rs` crate rule). Update the four existing tests to
    the new signatures without weakening any assertion.

    Step 3, production call sites. Each passes `ctx.log.as_deref()`.
    - `lib.rs`, the `engine_selection_clear` arm. This is the op that TS `dropEngineSelection` reaches on every Steam
      Stop, deadline and launch-error clear, so it is the 56b-1 path. Extend its comment to say the clear is logged so
      the live gate can see Stop's clear.
    - `step.rs`, `refuse`: `self.ctx.log.as_deref()`.
    - `step.rs`, `end_engine_launch`: `ctx.log.as_deref()`. This is a real clear on the non-Steam path and the Rust launch
      funnel's path; one line per real change is the rule. Update its doc comment ("cleared quietly" now means "no change
      hook", not "no log").

    Step 4, test and replay call sites. These pass `None`:
    - the `tool_settings.rs` test at L547
    - golden_bottles' registry clear replay (L923-926), which replays a TS op whose golden has no clear line
    - golden_launch's `registry-clear` replay (L949-951), same reason
    - the engine_dispatch.rs frame test at L1235

    Step 5, golden_launch's comparison. `select` (a set through `ctx.log`) followed by `end` (`end_engine_launch` with
    `ctx.log`) now writes the Rust-only clear line in the three cases named in `<context>`. Add a predicate next to
    `is_probe_noise`, for example `is_registry_clear_line`. It is true for a line that starts with `Engine: ` and
    contains ` selection cleared (was `. Give it a doc comment naming quick 261128-acl: TS `clearEngineSelection`
    logged nothing, and the Rust registry logs each real clear. Apply it in the same `.filter` as `is_probe_noise`. Edit
    no golden fixture JSON, and add no `deltas.json` entry anywhere.

    Other tests that compare exact line lists may also start to differ. Treat them in two ways:
    - a golden replay against a TS-recorded golden (for example in gamelib-launch or the shell's `launch_dispatch.rs`
      tests) that differs only by this line: filter it the same way, with the same comment
    - a hand-written expected-line list that differs only by this line: add the line to the expectation, because it is
      the intended behaviour

    Any other difference is a real regression. Fix it, do not filter it.

    Step 6, the op test (`lib.rs`). Extend `the_selection_clear_op_drops_a_selection_quietly`: build the ctx as
    `ctx(&home).with_log(log.clone())` with `log` an `Arc<RecordingLog>`. Keep its `None` set, so the only line is the
    clear. After the two dispatches, assert that `log.lines()` equals exactly one `("info", ...)` entry with the clear
    text from `<behavior>`.

    Step 7, the shell test. In `src-tauri/src/engine_dispatch.rs` `mod tests`, add an ungated `#[test]`
    `the_selection_set_and_clear_lines_reach_gamelib_log_as_shell_info_lines`. The registry and the op are
    platform-agnostic, so the test gets no `cfg(target_os)` gate. Model its logger on the macOS-only offline-refusal test:
    the FixedNow and Utc structs, `Logger::start` with `log_dir` at the FakeHome root, and
    `ShellEngineLog::for_home(home.root()).with_sink(...)` routing to `crate::shell_log_at_to(Some(&sink_logger), level,
    line)`. Then `build_ctx(...)`, as the frame test calls it, followed by `.with_log(Arc::new(log))`.

    Inside the FakeHome, create two empty files for wine and wineserver. Decode a pinned `EngineSelection` from JSON with
    these fields:
    - kind `pinned`, pinId any string, reason `cx-missing`
    - wineBin and wineserverBin: the two files
    - label `Wine-Staging 11.20 + DXVK-macOS 1.10.3 (built-in)`, version `11.20`, dxvk null

    Register it with `ctx.registry.set_engine_selection_quiet(ctx.log.as_deref(), "206060", selection)`. Call
    `gamelib_engine::dispatch_sync("engine_selection_clear", &[json!({"key": "206060"})], &ctx)` twice and assert true
    then false. Flush the logger with a bounded timeout. Read gamelib.log through `gamelib_core::paths::join(platform,
    &root, &["gamelib.log"])` and assert the two lines from `<behavior>`: both carry `[INFO]` and `[Shell]`, their bodies
    are byte-equal to the two expected strings (so the redactor changed nothing), and exactly one line contains
    ` selection cleared (was `. The FakeHome supplies the test's isolated profile (fake-HOME convention).

    Step 8, compile and format. Run `cargo fmt` on the touched crate and `rustfmt` on engine_dispatch.rs. Then run the
    verify block. The workspace `cargo check --all-targets`, which mirrors rust-test.yml L229, proves that no call site
    in another crate was missed (the CLIs, gamelib-wine and gamelib-launch).

    Step 9, the graph. Run `graphify update .` after the code change (AST-only, as CLAUDE.md asks).

    The task writes only `.rs` files. Prettier has no parser for them (`--file-info` reports `"inferredParser": null`),
    so a `npx prettier --check` would match nothing. The formatter check here is rustfmt, and that is stated rather than
    a vacuous prettier green being carried.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-engine --lib -- bottles::registry the_selection_clear_op_drops_a_selection_quietly && cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-engine && cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch && cargo test --manifest-path src-tauri/Cargo.toml --bin gamelib-shell -- engine_dispatch::tests::the_selection_set_and_clear_lines_reach_gamelib_log_as_shell_info_lines engine_dispatch::tests::a_registry_change_sends_one_selection_changed_frame_and_a_quiet_one_sends_none && cargo test --manifest-path src-tauri/Cargo.toml --bin gamelib-shell && cargo check --manifest-path src-tauri/Cargo.toml --workspace --all-targets && cargo fmt --manifest-path src-tauri/Cargo.toml --check -p gamelib-engine && rustfmt --check --edition 2021 src-tauri/src/engine_dispatch.rs && test "$(grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-engine/src/bottles/registry.rs | grep -c 'selection cleared (was ')" -ge 1 && test "$(grep -A3 'clear_engine_selection_quiet(' src-tauri/crates/gamelib-engine/src/lib.rs | grep -c 'ctx.log.as_deref()')" -ge 1</automated>
  </verify>
  <done>
    - Each real clear given a log writes one `Engine: <key> selection cleared (was <label>)` info line; a clear of nothing or without a log writes nothing
    - The set line is unchanged and not duplicated
    - The `engine_selection_clear` op, `refuse` and `end_engine_launch` pass `ctx.log`; replays pass `None`
    - The new shell test proves both lines reach a real gamelib.log as unredacted `[INFO]` `[Shell]` lines
    - gamelib-engine, gamelib-launch and the full gamelib-shell bin tests are as green as at baseline (any baseline red is named in the SUMMARY); the workspace check, cargo fmt and rustfmt are clean
    - No golden fixture JSON changed
    - The commit carries the attribution trailer
  </done>
</task>

<task type="auto">
  <name>Task 2: the Mac run sheet for owed live checks 56b-1, 56b-2, 56b-3 and 56c-3</name>
  <files>.planning/quick/261128-acl-log-engine-selection-set-clear-so-phase-/261128-acl-MAC-RUN-SHEET.md</files>
  <read_first>
    - .planning/phases/87-engine-wine-and-tools/87-HUMAN-UAT.md: L60-100 (P-steps, sandbox profiles and the signed-app launch command), L180-190 (the item-1 notes on 56b and 56c), L215-240 (log sink, the per-launch archive and rotation), L328-345 (the owed-checks table)
    - .planning/phases/87-engine-wine-and-tools/87-56b-SUMMARY.md L147-151 and 87-56c-SUMMARY.md L168-172 (what each owed check proves)
    - .planning/quick/261128-1gz-add-a-per-trial-dismiss-to-the-crossover/261128-1gz-SUMMARY.md (the trial Dismiss and the Buy log line) and the 261128-935 quick directory's SUMMARY (whether the Stop abort-controller error still appears)
    - .claude/skills/spike-findings-gamelib/references/bridge-steam-drm.md (SteamStub = a `.bind` PE section; CEG markers route tcp; Grim Dawn proven live in spike 044; editing game exes is outside the boundary)
    - the source files named per check in the action (read only the ranges you quote)
  </read_first>
  <action>
    Write `.planning/quick/261128-acl-log-engine-selection-set-clear-so-phase-/261128-acl-MAC-RUN-SHEET.md` for the
    operator to run on their Mac. Every log line the sheet expects is quoted verbatim from the source format string or
    TS template literal, with its fields shown as `<appId>`, `<label>` and so on, followed by the concrete line expected
    for the named example title. For each quote, name the source file and function so a mismatch can be traced. Commands
    use only what stock macOS plus Xcode CLT provides: grep -E with POSIX classes (not `\s`), `LC_ALL=C grep -a -c -F`,
    pgrep, ps, shasum, cp -p, ditto, sandbox-exec, osascript -l JavaScript for JSON. Use no jq and no Python. Every
    transcript line is appended with `tee -a "$S/notes.log"`, never written with `>`. Write in plain, direct sentences.

    Sections, in this order:

    1. Purpose and scope. Name the four checks and what each proves, from the 56b and 56c SUMMARYs. Say:
       - the sheet is run on the Mac against a signed build
       - nothing here was run on Windows
       - results are pasted back by the orchestrator, and the todo is not edited by the operator
       - if the build is newer than this sheet and a line differs, record the real line instead of scoring from the sheet.
         Phase 88.x is moving launch into Rust: check at HEAD which path a Steam bridge built-in launch takes, the TS
         bridge launch in `src/backend/storeManagers/steam/` or the Rust funnel in
         `src-tauri/crates/gamelib-launch/src/funnel/`, and describe that path. After Task 1 both clear sites log.

    2. Preconditions (P-steps).
       - The session directory: `S="$HOME/gamelib-uat/261128-acl"`, then `mkdir -p "$S"`.
       - The build check. Run `LC_ALL=C grep -a -c -F 'selection cleared (was ' /Applications/GameLib.app/Contents/MacOS/gamelib-shell`;
         it must be at least 1. Run the same check for `CrossOver trial notice dismissed` (quick 261128-1gz). A 0 means
         the build predates this work: stop.
       - The clean-process check. `pgrep -fl` for gamelib-shell, the sidecar, the reaper, wineserver and CrossOver must
         all be empty. Quit from the menus if not. Repeat this check before every move and every restore.
       - Copy `no-crossover.sb` from `.planning/milestones/v0.9-phases/59-steam-engine-fallback-when-crossover-is-unavailable/wave0/`
         into `$S` unchanged. It denies reads of `/Applications/CrossOver.app` only.
       - The signed-app sandbox launch command from 87-HUMAN-UAT.
       - Archive the logs that already exist.
       - Back up first: the notices file (`cp -p` plus `shasum -a 256`), and each test title's bottle
         `.gamelib-engine.json` and `cxbottle.conf` from `~/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-<appId>/`.
         A whole-bottle `ditto` is optional; say that restoring one also reverts in-game saves.
       - Record whether `~/Applications` exists.
       - Name the test titles: a Steam bridge Windows title with its own per-game bottle (Avernum 6, 206060, as in the
         87 gate) and a DRM-mode title (see 56b-2).
       - Check the pinned engine is present under the tools path. Confirm the absolute macOS path from
         `src-tauri/crates/gamelib-core/src/paths.rs`. If it is absent, the first fallback launch downloads it.

    3. The log. The path is `~/Library/Logs/GameLib/gamelib.log`. Each launch's first write rotates the previous file to
       `gamelib.log.old`, so copy `gamelib.log` (and `.old` if present) to `$S/gamelib-launch-<N>.log` after every quit
       and before the next launch. Give the line shape from `gamelib-log` `format_line`: `(HH:MM:SS) [INFO]:` and
       `[Shell]:`, each padded. `[Shell]` is a Rust crate line through `ShellEngineLog` (redacted), `[Backend]` is the
       sidecar TS and `[Frontend]` is the renderer. Give grep recipes that match the prefix and the body with
       `[[:space:]]+`, and recall `exit finished in <ms> ms` from 56c-1.

    4. Run order. Order the launches so each precondition holds and the number of relaunches stays small:
       - (a) under no-crossover.sb: 56c-3's reset and dismissal, then 56b-1
       - (b) under no-crossover.sb again: 56c-3's persistence
       - (c) plain: 56b-2, and the re-adopt of 56b-1's title by CrossOver
       - (d) with CrossOver moved: 56b-3
       - (e) plain, after restore: the control launch

       Place 56b-2's install half wherever its trigger and engine state hold, as researched below. Archive the logs
       after each launch.

    5. One section per check. Each section has: what it proves; the code path (file and function); preconditions;
       numbered exact steps; expected lines; PASS, FAIL and SKIP criteria (each falsifiable, never scored on an absence
       that cannot fail); and restore.

       56b-1, the selection registers, the game runs, and Stop clears it.
       - Read the Stop-to-clear wiring at HEAD: where `clearEngineSelection` and `dropEngineSelection` are called in
         `gameBridgeWineLaunch.ts`, `gameLaunch.ts` and `gameBridgeLaunchGate.ts`; `engineSync.ts`; the
         `engine_selection_clear` op.
       - Expected lines, quoting `setSteamEngineSelection` and `registry.rs`:
         - at launch, `[Backend]` `Engine: <appId> uses <label>` (TS view)
         - at launch, `[Shell]` `Engine: <appId> uses <label>` (Rust registry)
         - after Stop, exactly one `[Shell]` `Engine: <appId> selection cleared (was <label>)`, timestamped after the Stop
           click
         - for Avernum 6 under no-crossover.sb, `<label>` is `engine=pinned name="Wine-Staging 11.20 + DXVK-macOS 1.10.3 (built-in)" version=11.20 reason=cx-missing`
       - PASS needs all of these: the game process runs under the pinned wineserver (`ps -axo pid,command` filtered on
         the pin directory); no clear line for that appId falls between the launch's set and the Stop; and exactly one
         clear line follows the Stop.
       - FAIL: no `[Shell]` set line; no clear line after Stop (the selection leaked); or a label that does not match.
       - The badge is independent of the live selection, so it is not evidence.
       - The Stop abort-controller error is not a 56b-1 failure either way; check the 261128-935 SUMMARY for whether it
         still appears.
       - Note that the run switches the title's bottle to the built-in engine in place, and the next CrossOver launch
         re-adopts it (87 item 1(c), save intact).

       56b-2, the DRM restore and the install's redist switch reach Rust. Two halves, scored separately.

       DRM half. A bridge launch is DRM mode when `resolveBridgeMode` (`bridge/drm/steamclientLayerMode.ts`) answers
       `steamclient-layer`: the launch exe, or the UE runtime exe found by `detectLaunchDrmWrapper`, carries a SteamStub
       `.bind` section and has no CEG markers. Explain how to find a candidate:
       - read the persisted verdict `bridge.mode` written by `writeBridgeModeVerdict` (`bridge/bridgeVerdict.ts`). Find
         the store file `steamMetadataStore` writes to and its macOS path, and give an `osascript -l JavaScript` one-liner
         that lists app ids whose `bridge.mode` is `steamclient-layer`. Say that a title gets a verdict only after one
         bridge launch
       - check an installed title's exe for a `.bind` section header with `head -c 4096 "<exe>" | LC_ALL=C grep -a -c -F '.bind'`
         (a heuristic: section headers sit in the first 4 KB)
       - name Grim Dawn (219990) as a title proven SteamStub in spike 044, if owned

       State plainly that GameLib cannot put a title into DRM mode. The mode is recomputed from the exe on every launch,
       the stored verdict does not drive it, and editing a game exe is outside the DRM boundary. So with no such title
       the half is scored `skipped` with that reason.

       Expected for the DRM half:
       - the mode or verdict lines the DRM launch writes (find them in `gameBridgeLaunch.ts` and `bridge/drm/`)
       - the `[Shell]` registration line `Engine: <appId> uses engine=crossover build=<build> reason=cx-healthy`, because
         `prepareBottle` always sends `registerSelection: true` and its arrival proves the restore reached Rust
       - for a real restore (bottle marker not crossover beforehand), the switch's `engine switch for "<bottle>": <prev> -> <next>`
         line from `bottles/switch.rs`. Read `identity_of` for the exact `<prev>` and `<next>` forms
       - the refusal line `SteamGame: appId <appId> DRM launch cannot switch the bottle back to CrossOver (<reason>: <detail>); not launching`
         from `gameEngineDialogs.ts` as the FAIL signal

       Install half. Read `resolveInstallEngineSettings` (`gameInstallBridge.ts` L385-460) and its caller to say exactly
       which install action reaches the `prepareBottle` call: `installEngine` is null only when the bottle already
       existed. Give the expected `[Shell]` lines for it. Say that this registration is not cleared by the install path,
       so no clear line is expected until a later launch of that title ends. If no cheap trigger exists, score the half
       `skipped` with the reason.

       56b-3, CrossOver only under `~/Applications`. Read the candidate order in `crossoverBinDirSync` (twin.ts) and
       `resolve_bin_dir_sync` / `with_system_applications` (`gamelib-engine/src/crossover/locate.rs`), and say what the
       sync lookup feeds (`steam/engine/crossoverBinDir.ts` and its bootstrap consumer). The stored hints and bottle
       markers name `/Applications/CrossOver.app/...`, so after the move they point nowhere and the lookup has to reach
       the user Applications candidate. That is what makes the check meaningful.

       Steps:
       - quit CrossOver and GameLib, then run the clean-process check
       - create `~/Applications` if it does not exist, and record that it was created
       - `mv /Applications/CrossOver.app ~/Applications/`. If Terminal is refused with "Operation not permitted" (macOS
         App Management), move it in Finder or grant Terminal App Management
       - `test ! -e /Applications/CrossOver.app && test -d ~/Applications/CrossOver.app`
       - do a plain launch of the bridge title (not under the sandbox, not a DRM title)

       Expected: `Engine: <appId> uses engine=crossover build=<build> reason=cx-healthy` with no `reason=cx-missing`, and
       while the game runs `ps -axo pid,command | grep -F "$HOME/Applications/CrossOver.app"` shows its wine and
       wineserver processes. FAIL: the fallback engine, a refusal, or processes from anywhere else.

       Restore:
       - quit GameLib and run the clean-process check
       - move CrossOver back to `/Applications`, then `test -d /Applications/CrossOver.app && test ! -e ~/Applications/CrossOver.app`
       - remove `~/Applications` with `rmdir` only if this sheet created it and it is empty
       - run the control launch, where the processes come from `/Applications/CrossOver.app` again
       - compare the bottle marker with its backup: a changed `wineserverBin` path is expected, anything else is noted

       56c-3, engine state and notice dismissals come from Rust alone. Explain from `engine_state.rs` that the
       no-CrossOver note shows only while CrossOver is not installed and not dismissed, so it is reached under
       no-crossover.sb. Explain from `state/notices.rs` the keys, the two-key write with `__timestamp.<key>` and the
       corrupt-file refusal (FND-06). Confirm the macOS profile directory (paths.rs and `engine_dispatch.rs` `install`),
       which gives the full path of `store_cache/steam_engine_notices.json`.

       Reset, with GameLib quit:
       - copy the notices file to `$S/steam_engine_notices.before.json` with `cp -p` and record its `shasum -a 256`
       - move the live file aside into `$S`; with no file, nothing reads as dismissed
       - never hand-edit the JSON: a file that is not a JSON object is refused, so every notice reads as not dismissed,
         every dismissal is refused and a `.corrupt.<stamp>.json` copy is made. The check would then fail for the wrong
         reason
       - mention a fresh profile only as the code supports one. If the only route is moving the whole profile directory
         aside, say so and say why the file reset is preferred (sign-ins and library state)

       Steps: under no-crossover.sb, open the game page of a fallback-engine title. The note reads (quote
       `EngineNotices.tsx`) "CrossOver isn't installed. GameLib runs Windows games on its built-in engine; CrossOver gives
       better compatibility and performance." Click Dismiss.

       Expected: the note hides at once. The re-created file holds `noCrossoverNoteDismissed` true plus its timestamp
       entry; describe the on-disk shape the StoreHost writes for the dot-path. No log line is expected for this
       dismissal, because only the trial dismissal logs (261128-1gz). After a second sandboxed launch, the note stays
       hidden on that page and on another title's page.

       Optional trial sub-check. It applies only while a CrossOver trial with 7 or fewer days left is live; otherwise it
       is recorded as not applicable inside the item. The trial notice now has a Dismiss (quick 261128-1gz). Quote its
       Rust line `Engine: CrossOver trial notice dismissed daysRemaining=<n> trialEndDay=<day> ok=<bool>` and the
       renderer's `[engine-notice] Buy CrossOver clicked runner=<runner> appName=<appName> daysRemaining=<n>`. Name the
       87 item-2 nolicence.sb plus backdate rig as the only way to reach it on a licensed Mac. It is not required.

       Restore: with GameLib quit, copy `$S/steam_engine_notices.before.json` back with `cp -p` and confirm the
       `shasum -a 256` matches.

    6. Final restore and closing inventory. Run the clean-process check; CrossOver is in `/Applications`; the notices
       file matches its hash; bottle markers are compared with their backups; the archived logs are listed.

    7. Results, shaped for pasting into a UAT file:
       - four items, `### 1. 56b-1 ...` to `### 4. 56c-3 ...`, each heading at column 0 and numbered so gsd-core parses it
       - each with one inline `expected:` line and a `result: pending` line straight after
       - per the UAT convention, `result:` opens with a bare status word (pass, issue, skipped, blocked, or pending) and
         prose may only follow the word
       - 56b-2's result names both halves

    Gate hygiene. No other line in the file may start with `expected: ` or `result: `, and no other line may start with
    `### <number>. `. The verify block prints every such line with `grep -n`; read that listing and confirm it shows
    exactly the four items, each heading followed by its `expected:` and `result: pending` lines.

    Self-check before committing. Grep each quoted template's fixed text in the source file it names, and list every
    template with its file and hit count in the SUMMARY. A quote that matches no source is corrected, never kept.

    Formatter. `npx prettier --file-info` on this path reports `{ "ignored": true, "inferredParser": null }`
    (`.planning` is ignored, measured 2026-11-28), so a prettier check would prove nothing. It is omitted by design, and
    the file follows the wrap and heading style of the surrounding `.planning` markdown by hand.

    Edit neither the todo file nor 87-HUMAN-UAT.md.
  </action>
  <verify>
    <automated>F=.planning/quick/261128-acl-log-engine-selection-set-clear-so-phase-/261128-acl-MAC-RUN-SHEET.md && test -f "$F" && test "$(grep -cE '^### [1-4]\. ' "$F")" -ge 4 && test "$(grep -c '^expected: ' "$F")" -ge 4 && test "$(grep -c '^result: pending' "$F")" -ge 4 && grep -nE '^(### [0-9]+\. |expected: |result: )' "$F" && grep -qF 'selection cleared (was ' "$F" && grep -qF 'Engine: 206060 uses engine=pinned name="Wine-Staging 11.20 + DXVK-macOS 1.10.3 (built-in)" version=11.20 reason=cx-missing' "$F" && grep -qF '~/Library/Logs/GameLib/gamelib.log' "$F" && grep -qF 'steam_engine_notices.json' "$F" && grep -qF '~/Applications' "$F" && grep -qF 'no-crossover.sb' "$F" && grep -qF 'sandbox-exec' "$F" && grep -qF 'CrossOver trial notice dismissed' "$F" && grep -qF 'steamclient-layer' "$F" && grep -qF 'CrossOver trial notice dismissed' src-tauri/crates/gamelib-engine/src/state/notices.rs && git diff --quiet HEAD -- .planning/todos/pending/2026-11-24-phase-87-owed-live-checks-56b-56c-not-run.md .planning/phases/87-engine-wine-and-tools/87-HUMAN-UAT.md</automated>
  </verify>
  <done>
    - The run sheet exists with the purpose, preconditions, log, run-order, four per-check, restore and results sections
    - Every expected log line is quoted verbatim from a named source, and the SUMMARY lists each with its grep hit count
    - The 56b-3 move and restore, the 56c-3 backup and reset, and the 56b-2 DRM identification and skip rule are concrete commands
    - The four result items parse as UAT items (`### N.` at column 0, inline `expected:`, `result: pending`)
    - The prettier omission is stated
    - The todo and 87-HUMAN-UAT.md are unchanged
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Rust engine crate to the uploadable gamelib.log | `uploadLogFile` posts gamelib.log to a public paste service (84-17), so every new line must stay fixed text |
| Run sheet to the operator's Mac | the sheet tells a person to move an app bundle, move a profile store file and switch a bottle's engine on their real machine |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261128acl-01 | I | `Registry::clear_engine_selection_quiet` line in gamelib.log | low | mitigate | The line is `Engine: <key> selection cleared (was <log_label>)`: an engine key plus the fixed label (kind, name, version, build, reason), never a path, URL or token (sinks.rs rule). It passes through `EngineLineRedactor` on the shell, and the new shell test asserts the written body is byte-equal, so nothing identifying is in it |
| T-261128acl-02 | D | log volume from repeated clears | low | mitigate | One line per real removal only. A clear of an absent key writes nothing (unit test and op test assert the second clear is silent), and gamelib-log's limiter still applies |
| T-261128acl-03 | T | run sheet: CrossOver.app move, notices-file reset, in-place bottle engine switch | medium | mitigate | Backups before each mutation (`cp -p` plus `shasum -a 256` of the notices file, copies of each bottle's marker and conf, optional `ditto`). A clean-process check before every move and restore. Explicit restore steps with `test`/`shasum` confirmation. A ban on hand-editing the notices JSON (the FND-06 refusal). `rmdir ~/Applications` only when the sheet created it |
| T-261128acl-04 | I | archived logs in `$S` | low | accept | The logs stay on the operator's machine, the engine lines are already redacted, and this is the same evidence practice as the 87-59 gate |
| T-261128acl-SC | T | npm/pip/cargo installs | low | accept | The plan installs no package and adds no dependency |
</threat_model>

<verification>
- Task 1's chain is green against the recorded baseline: the gamelib-engine lib tests (registry and op), the full
  gamelib-engine and gamelib-launch tests, the new and the existing engine_dispatch tests, the full gamelib-shell bin
  tests, the workspace `cargo check --all-targets`, `cargo fmt --check -p gamelib-engine`, and rustfmt on
  engine_dispatch.rs.
- `git diff --stat HEAD` after Task 1 touches only the seven Rust files listed, and no file under `tests/fixtures/`.
- Task 2's chain is green: the sheet's structure counts, the presence of the required literals, and an unchanged todo and
  87-HUMAN-UAT.md.
</verification>

<success_criteria>
- The live selection's clear is observable: a Steam bridge Stop produces exactly one `[Shell]`
  `Engine: <appId> selection cleared (was <label>)` line, proven by a test against a real gamelib.log
- The operator holds one self-contained Mac run sheet that, on a build carrying this commit, makes each of 56b-1, 56b-2,
  56b-3 and 56c-3 runnable or names exactly why it is scored skipped, and that restores the Mac afterwards
</success_criteria>

<output>
Create `.planning/quick/261128-acl-log-engine-selection-set-clear-so-phase-/261128-acl-SUMMARY.md` when done. Include:
the baseline and after test counts; any baseline-red tests by name; which golden or line-list tests needed the new line
and how each was treated; the list of quoted templates with their grep hit counts; and the HEAD path (TS bridge or Rust
funnel) the run sheet describes for a Steam bridge built-in launch.
</output>
