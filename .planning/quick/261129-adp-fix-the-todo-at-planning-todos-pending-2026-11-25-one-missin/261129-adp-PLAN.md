---
phase: quick-261129-adp
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-info/src/sysinfo/memory.rs
  - src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs
  - src-tauri/crates/gamelib-info/src/sysinfo/mod.rs
  - src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs
  - src-tauri/crates/gamelib-info/tests/sysinfo_host.rs
  - src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json
  - src-tauri/src/info_dispatch.rs
  - .planning/todos/pending/2026-11-25-one-missing-probe-binary-fails-the-whole-system-information-read.md
  - .planning/todos/completed/2026-11-25-one-missing-probe-binary-fails-the-whole-system-information-read.md
files_deleted:
  - .planning/todos/pending/2026-11-25-one-missing-probe-binary-fails-the-whole-system-information-read.md
autonomous: true
requirements: ["quick:261129-adp"]

estimate:
  # T1 tracer 30k (harness delta kind, Linux free fallback, its two deltas, two shell dispatch tests, first
  # gamelib-shell test build) + T2 14k (sysctl and vm_stat fallback, infallible get_memory_info, the sysctl
  # deltas, a vm_stat test) + T3 14k (Windows OS fallback, infallible get_os_info, docs, the powershell deltas,
  # todo move, Resolution, planning-gates, graphify). estimate-calibration: factor 1, 0 samples.
  tokens: 58000
  raw_tokens: 58000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "On Linux, a system-information read whose `free` cannot start answers zero total and zero used memory (`0 B` each) and the rest of the read (CPU, GPUs, OS, versions). It writes one fixed log line: `Could not read memory: free missing or failed`."
    - "On macOS, a read whose `sysctl` cannot start uses the 4096-byte default page size and still runs `vm_stat`, with the line `Could not read the page size: sysctl missing or failed`. A read whose `vm_stat` cannot start answers zero used memory, with the line `Could not read memory: vm_stat missing or failed`."
    - "On Windows, a read whose operating-system PowerShell query cannot start answers OS name `Unknown Windows Version` with `os.release()` as the version, with the line `Could not read the Windows version: powershell missing or failed`"
    - "A timeout and a non-zero exit of those probes behave exactly as before (no new log line), so every other golden case replays unchanged"
    - "Each warning line is fixed text: never program output, a path, a hostname or an error string (prohibition 1)"
    - "The golden replay passes. Its three TS error cases are replayed through `spawn-failure-falls-back` deltas, each with its own reason. No file under `golden/sysinfo/expected/` and no line of `cases.json` is edited."
    - "The todo is in `.planning/todos/completed/` with a `## Resolution (2026-11-29)` section, and `pnpm planning-gates` passes"
  artifacts:
    - path: "src-tauri/crates/gamelib-info/src/sysinfo/memory.rs"
      provides: "free, sysctl and vm_stat spawn failures fall back with one fixed note each; get_memory_info returns MemoryInfo"
      contains: "Could not read memory: free missing or failed"
    - path: "src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs"
      provides: "the Windows OS query's spawn failure falls back; get_os_info returns OsDetail"
      contains: "Could not read the Windows version: powershell missing or failed"
    - path: "src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs"
      provides: "the spawn-failure-falls-back delta kind (scripts the probes the TS never reached, extends the expected spawns, compares the Rust read) and a vm_stat spawn-failure test"
      contains: "spawn-failure-falls-back"
    - path: "src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json"
      provides: "three spawn-failure-falls-back entries and three events.json replace entries, each with a reason"
      contains: "spawn-failure-falls-back"
  key_links:
    - from: "src-tauri/crates/gamelib-info/src/sysinfo/mod.rs probe_parts"
      to: "get_memory_info / get_os_info"
      via: "a plain await with no error propagation"
      pattern: "let memory = get_memory_info\\(ctx, host\\)\\.await;"
    - from: "src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs run_case"
      to: "deltas.json spawn-failure-falls-back entries"
      via: "the scenario the Machine is built from, the raw spawn list expected_spawns reads, and Deltas::expected for result.json"
      pattern: "SPAWN_FAILURE_FALLS_BACK"
    - from: "src-tauri/src/info_dispatch.rs tests"
      to: "gamelib_info::sysinfo::get_system_info over NoSpecRunner"
      via: "a no-runner read that now answers the fallbacks instead of an error"
      pattern: "a_system_information_read_with_no_runner_answers_the_fallbacks"
---

<objective>
Fix the medium todo `.planning/todos/pending/2026-11-25-one-missing-probe-binary-fails-the-whole-system-information-read.md`
and then close it. Today one probe binary that cannot start rejects the whole System Information read. That is `free` on
Linux, `sysctl` (and the same `?` on `vm_stat`) on macOS, or the operating-system PowerShell query on Windows. The boot
log line, Settings' System Information and the clipboard copy all lose their answer to one absent helper (a minimal
container without procps has no `free`).

**Where the code is now.** The todo names `src/backend/utils/systeminfo/**`. That TS tree is gone. The probes were
ported to `src-tauri/crates/gamelib-info/src/sysinfo/` (`memory.rs`, `os_info.rs`, `mod.rs`), and the todo's own Solution
names that port: "decide the fallback (zero memory with a warning, as a timeout already gives) in the Rust probe and the
golden together, in one deliberate change recorded in `deltas.json`". The TS needs no change.

**The decision, applied (from the todo's Solution).** A probe that cannot start reaches the fallback a timeout already
reaches, plus one fixed warning line through `ctx.note` (the pattern `gpu.rs` uses: "Could not list GPUs: lspci missing
or failed"):
- Linux `free`: zero memory.
- macOS `sysctl`: the default 4096-byte page size. `vm_stat` then still runs.
- macOS `vm_stat`: zero used memory. Not named in the todo, but it is the same `?` in the same function with the same
  defect. Leaving it would keep the todo's title true for a fourth binary.
- Windows OS query: `Unknown Windows Version`, with `os.release()` as the version.

A timeout and a non-zero exit stay exactly as they are, with no new line, so every other golden case replays unchanged.
`ProbeError::Spawn` stays: `run_probe` still returns it, and every caller now falls back on it. Afterwards the read
fails only for a host that lists no CPU, or for a cancelled read.

**The golden, together.** The three TS error goldens recorded a read that stopped at the failing probe, so their
scenarios script nothing past it. A Rust read that continues reaches probes the TS never ran, and the harness fails any
spawn it does not script. So this plan adds one delta kind, `spawn-failure-falls-back`, to `golden_sysinfo.rs`. Its
`scripts` answer only the probes the recorded scenario left `null`, and it asserts that they were `null`. Its `spawns`
append those probes' spawns in the golden's own shape to the recorded list, and `expected_spawns` reads that list. Its
`rust` is the read the Rust now gives. Each case's new warning line goes through the existing `events.json` `replace`
delta. The recorded files under `expected/` and `cases.json` stay byte-for-byte as the TS wrote them. The precedent is
the `gpu-field-unknown` delta.

Purpose: one missing helper no longer blanks the whole System Information answer on any OS.
Output: the fallbacks in `memory.rs` and `os_info.rs`, the new delta kind and six delta entries, a vm_stat test, updated
shell dispatch tests, and the closed todo.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-11-25-one-missing-probe-binary-fails-the-whole-system-information-read.md
@src-tauri/crates/gamelib-info/src/sysinfo/memory.rs
@src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs
@src-tauri/crates/gamelib-info/src/sysinfo/mod.rs
@src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json

Interface facts the executor needs (read from the code at planning time, 2026-11-29):
- `run_probe(ctx, label, program, argv, env, hide_window) -> Result<SpecOutput, ProbeError>` in `sysinfo/mod.rs`. It
  returns `Err(ProbeError::Spawn(program))` only when the program could not start. A timeout or a non-zero exit comes
  back `Ok` with whatever stdout there was.
- `ctx.note(&str)` writes one line to the installed `InfoLog`, or nothing when none is installed (`ctx.rs:152`).
  `gpu.rs:141-147` is the pattern to copy.
- `MemoryInfo` derives `Default` (total 0, used 0). `OsDetail::named(name)` gives a version of `None`, which
  `probe_parts` fills from `host.release()`.
- The golden harness (`tests/golden_sysinfo.rs`) is organised as follows:
  - `Deltas::load` (line ~106) is the allow-list of kinds.
  - `Deltas::find` (line ~152) matches the first entry by `(id, file)`, apart from the excluded version and GPU kinds.
  - `Deltas::expected` (line ~214) returns `rust` only for kind `replace`.
  - `run_case` (line ~781) builds `Machine::of(scenario)`. It compares `result.json` through `deltas.expected`. It
    builds the spawns through `expected_spawns(&read_json(spawns.json), ...)` (line ~654), which strips `seq`/`result`,
    keeps the `PROBE_PROGRAMS`, and appends the four version spawns when the list holds comet's `--version`. It takes the
    events from a `find(id, "events.json")` delta's `rust` lines when there is one. It fails on any
    `runner.unscripted()` spawn.
  - `text.json` is `null` for the three error cases, so the text comparison is skipped for them.
- `cargo test -p gamelib-info --test golden_sysinfo` is green on this Windows machine at planning time: 3 passed, 1.9 s.
- `src-tauri/src/info_dispatch.rs` has two tests that rely on today's rejection. `test_ctx` is Platform::Linux with
  `NoSpecRunner`, whose every spawn fails as "spawn <program>: no process runner installed".
  - `a_system_information_read_with_no_runner_fails_with_fixed_text_and_is_not_cached` (line ~3000) asserts
    `Err("getSystemInfo: spawn free failed")` twice.
  - `the_copy_without_a_context_or_a_clipboard_fails_with_a_fixed_sentence` (line ~3011) asserts that a no-runner
    context's copy fails with "the system information read failed" and writes nothing.
  - `gamelib_info::guarded` (crates/gamelib-info/src/lib.rs:129) answers `Err("<op>:shutdown")` at once when
    `ctx.shutdown.token()` is cancelled. That is the way to keep the copy test's failed-read branch reachable.
- Formatter: every source path this plan writes is a `.rs` file. `npx prettier --file-info` reports them
  `{ "ignored": false, "inferredParser": null }`, and `npx prettier --check` on one errors with "No parser could be
  inferred". `deltas.json` and every `.planning/` path report `{ "ignored": true, "inferredParser": null }`. No path
  here can carry a meaningful prettier check, so the verify blocks omit it (per the repo convention) and run `rustfmt`
  instead. The baseline at planning time: `cargo fmt -p gamelib-info --check` exits 0, and
  `rustfmt --check --edition 2021 src/info_dispatch.rs` exits 0. `cargo fmt -p gamelib-shell --check` is already red on
  other files, so do not use it.
- File overlap in this batch: sibling 261129-adv (os-release quoting) edits `os_info.rs` and `deltas.json` too. The
  batch's file-overlap partitioner puts the two in separate waves, so neither declares a dependency. Whichever runs
  second must merge its `deltas.json` entries with the other's. They are separate array entries and do not conflict.
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Tracer, Linux `free` falls back end to end (probe, read, shell IPC, golden delta kind)</name>
  <files>src-tauri/crates/gamelib-info/src/sysinfo/memory.rs, src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs, src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json, src-tauri/src/info_dispatch.rs</files>
  <precondition>The gitignored sidecar placeholder `src-tauri/binaries/gamelib-sidecar-x86_64-pc-windows-msvc.exe` exists. tauri-build needs it to compile `cargo test --bin gamelib-shell`, and it was present at planning time.</precondition>
  <behavior>
    - The golden case `system-information-probes-spawn-through-the-runner-free-rejects-on-enoent` replays as a successful read with memory total 0 and used 0 (`0 B` each), GPUs `[]`, OS Ubuntu `22.04.3 LTS (Jammy Jellyfish)`, and the scripted versions. Its one event is `Could not read memory: free missing or failed`.
    - A read on a context with no process runner (shell `test_ctx`) answers `Ok`, with `memory.total` 0, `memory.used` 0 and `GPUs` `[]`, on both of two calls.
    - A copy on a context whose shutdown token is cancelled fails with "the system information read failed" and writes nothing.
    - Every other golden case replays unchanged.
  </behavior>
  <action>
1. `memory.rs`, `memory_linux` (the todo's Solution: zero memory with a warning, as a timeout already gives). Change it
   to return `MemoryInfo`, not `Result`. Match on the `run_probe` result. On `Err(_)`, call
   `ctx.note("Could not read memory: free missing or failed")` and return `MemoryInfo::default()`. On `Ok(out)`, parse
   with `parse_free` as today. In `get_memory_info`, wrap the Linux arm as `Ok(memory_linux(ctx).await)`, and leave the
   signature alone for now (Task 2 makes it infallible once macOS is fixed). Update `memory_linux`'s doc comment: a `free`
   that cannot start gives zero memory and one fixed note, never the error text (prohibition 1). Leave the macOS arms
   alone in this task.

2. `golden_sysinfo.rs`. Add the delta kind `spawn-failure-falls-back`.
   - Add a doc comment on a new const `SPAWN_FAILURE_FALLS_BACK` beside `GPU_FIELD_UNKNOWN`. It should say: the TS
     rejected the read when a probe could not start; the Rust falls back as a timeout does. The delta scripts the probes
     the TS never reached, appends their spawns to the recorded ones, and gives the Rust read.
   - Add the kind to the `Deltas::load` allow-list.
   - Give `Delta` two new fields, read in `load`: `scripts: Option<Value>` (from `d["scripts"]`) and `spawns: Vec<Value>`
     (from `d["spawns"]`, empty when absent).
   - Add `Deltas::falls_back(&self, id: &str) -> Option<&Delta>`. It finds the entry with this kind and this id and marks
     it used.
   - In `Deltas::expected`, return `d.rust` for this kind as for `replace`. Its `find` already matches it by
     `(id, "result.json")`.
   - In `run_case`, call `falls_back(id)` before `Machine::of`. When it is present:
     - (a) Build a clone of the scenario. For each key of `scripts`, assert that the recorded scenario's value is
       `null`, so a delta can never overwrite a script the TS recorded, then set it.
     - (b) Build the `Machine` from that clone.
     - (c) Hand `expected_spawns` the recorded `spawns.json` array with the delta's `spawns` appended, and the clone as
       its scenario.
   - Change nothing else in the harness. Events keep coming from a `find(id, "events.json")` delta.

3. `deltas.json`. Remove the free case's existing `result.json` `replace` entry (the one recording the rejected read).
   Add two entries for the same id.
   - (i) `"file": "result.json"`, `"kind": "spawn-failure-falls-back"`, with these fields:
     - `scripts`: `lspci` is `{ "stdout": "", "code": 0 }`, so no GPU and no lookup, and `dns.json` and `cache.json`
       still hold. `comet` and `managers` are copied verbatim from the scenario of the sibling Linux case
       `system-information-probes-spawn-through-the-runner-free-b-with-a-replaced-lang-c-env-and-the-default-timeout`
       in `cases.json`.
     - `spawns`: that sibling's `lspci -mm -v -n -k` entry and its `/pins/bin/comet --version` entry from its
       `expected/.../spawns.json`, without `seq` and `result`.
     - `rust`: `{ "systemInfo": ... }` with these values:
       - CPU `AMD Ryzen 7 5800X 8-Core Processor` with 16 cores.
       - memory total 0, used 0, totalFormatted and usedFormatted `0 B` (the `filesize-vectors` base2 answer for 0).
       - GPUs `[]`.
       - OS platform `linux`, name `Ubuntu`, version `22.04.3 LTS (Jammy Jellyfish)` (from the case's os-release).
       - steamDeckInfo `{ "isDeck": false }`, isFlatpak false, isAppImage false.
       - softwareInUse copied from the sibling's `result.json`.
     - `reason`: say that this is a deliberate change (todo 2026-11-25, quick 261129-adp). The TS rejected the whole
       read with Node's spawn error when `free` could not start, so one absent helper cost the boot log line and
       Settings their answer. The Rust gives zero memory as a timeout already did, plus one fixed note. The recorded
       files stay as the TS wrote them. `scripts` answers only the probes the TS never reached, and `spawns` lists
       their spawns.
   - (ii) `"file": "events.json"`, `"kind": "replace"`, with `rust`
     `[{ "level": "warning", "text": "Could not read memory: free missing or failed" }]` and a reason saying this is
     the fixed note of the fallback (it never carries the error string, prohibition 1).
   - Write each value by reasoning from the scenario first. If the test then disagrees, find out which side is wrong
     from the code. Never paste the harness's "got" output in unexamined.

4. `info_dispatch.rs` tests.
   - Rename `a_system_information_read_with_no_runner_fails_with_fixed_text_and_is_not_cached` to
     `a_system_information_read_with_no_runner_answers_the_fallbacks`. Rewrite its comment: no runner is installed, so
     no probe can start, and the read still answers with zero memory and no GPU. Loop twice over
     `system_info_value(ctx, true)`. Assert `Ok`, `value["memory"]["total"] == 0`, `value["memory"]["used"] == 0` and
     `value["GPUs"] == json!([])`. The CPU and OS come from the real host, so do not pin them.
   - In `the_copy_without_a_context_or_a_clipboard_fails_with_a_fixed_sentence`, replace the "a context whose probes
     cannot start" block. Use a fresh `test_ctx` whose `shutdown.token()` is cancelled before the copy. Assert the copy
     is `Err("the system information read failed")` and that `written` is empty. Update that comment to match.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-info --test golden_sysinfo && cargo test -p gamelib-info --lib sysinfo::memory && cargo test --bin gamelib-shell a_system_information_read_with_no_runner && cargo test --bin gamelib-shell the_copy_without_a_context && cargo fmt -p gamelib-info --check && rustfmt --check --edition 2021 src/info_dispatch.rs && grep -qF 'Could not read memory: free missing or failed' crates/gamelib-info/src/sysinfo/memory.rs && test "$(grep -oF '"kind": "spawn-failure-falls-back"' crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json | wc -l)" -eq 1 && test -z "$(git status --porcelain -- crates/gamelib-info/tests/fixtures/golden/sysinfo/expected crates/gamelib-info/tests/fixtures/golden/sysinfo/cases.json)"</automated>
    No prettier check: every path written is either a `.rs` file (prettier has no parser for it; rustfmt is the check)
    or the prettier-ignored `deltas.json`. The first `cargo test --bin gamelib-shell` build can take several minutes on
    this machine.
  </verify>
  <done>The free case replays as a successful zero-memory read with its one fixed note. Every other golden case still
  replays. Both shell dispatch tests pass in their new form. No recorded golden file changed. One commit:
  `fix(quick-261129-adp): a free that cannot start gives zero memory, not a failed system-information read`.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: macOS `sysctl` and `vm_stat` fall back; `get_memory_info` cannot fail</name>
  <files>src-tauri/crates/gamelib-info/src/sysinfo/memory.rs, src-tauri/crates/gamelib-info/src/sysinfo/mod.rs, src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs, src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json</files>
  <behavior>
    - Golden `mac-sysctl-spawn-failure-rejects-the-whole-read` replays as a successful read: total 34359738368 (`32 GiB`), used 61440 (`60 KiB`, so (10 + 5) pages times 4096), GPUs `[]`, OS darwin `23.4.0` macOS. Its spawns are sysctl, vm_stat, then the four version probes. Its one event is `Could not read the page size: sysctl missing or failed`.
    - New test `a_vm_stat_that_cannot_start_falls_back_to_zero_used_memory_with_one_warning`. The scenario is the macOS timeout case's, with sysctl answering `16384\n` and vm_stat throwing. The read answers `Ok` with total 34359738368, used 0, lines exactly `["Could not read memory: vm_stat missing or failed"]`, and no unscripted spawn.
    - The macOS timeout and non-zero vm_stat goldens replay unchanged, with no new line.
  </behavior>
  <action>
1. `memory.rs` (the todo's Solution, macOS half, plus `vm_stat`, the same defect in the same function).
   - `page_size(ctx)` returns `f64`. On a `run_probe` `Err(_)`, call
     `ctx.note("Could not read the page size: sysctl missing or failed")` and return `DEFAULT_PAGE_SIZE`. The `Ok` path
     is unchanged.
   - `active_and_wired_pages(ctx)` returns `(f64, f64)`. On `Err(_)`, call
     `ctx.note("Could not read memory: vm_stat missing or failed")` and return `(0.0, 0.0)`.
   - `memory_macos` returns `MemoryInfo`.
   - `get_memory_info` now returns `MemoryInfo`, not `Result`. Its three arms have no `Ok` wrap.
   - Drop the `ProbeError` import if nothing in the file uses it any more, or clippy and the compiler will flag it.
   - Update the doc comments to say that a probe that cannot start falls back as a timeout does, with one fixed note.

2. `mod.rs`, `probe_parts`: `let memory = get_memory_info(ctx, host).await;` with no error propagation. Leave the OS
   line and the module docs for Task 3.

3. `deltas.json`. Remove the sysctl case's existing `result.json` `replace` entry and add the same two entries Task 1
   added for free.
   - The `spawn-failure-falls-back` entry:
     - `scripts`: `vmStat`, `comet` and `managers` copied verbatim from the scenario of
       `system-information-probes-spawn-through-the-runner-macos-sysctl-then-vm-stat-timeout-falls-back-to-defaults`.
     - `spawns`: that case's `vm_stat` entry and its `/pins/bin/comet --version` entry, without `seq` and `result`.
     - `rust`: that case's `result.json` value. It is the same read, because a spawn failure now reaches the same
       defaults its timeout reached.
     - `reason`: written in the same manner as Task 1's.
   - The `events.json` `replace` entry: `[{ "level": "warning", "text": "Could not read the page size: sysctl missing or failed" }]`.

4. `golden_sysinfo.rs`. Add the `#[test]` named in the behavior block.
   - Read `cases.json`, take that macOS timeout case's scenario, set `sysctl` to `{ "stdout": "16384\n" }` and `vmStat`
     to `{ "throws": "spawn vm_stat ENOENT" }`, and build `Machine::of`.
   - Run `machine.read()` on a current-thread runtime, as `run_case` does.
   - Assert the memory figures on `info.probe.memory`, the captured `machine.lines`, and an empty
     `machine.runner.unscripted()`.
   - It is a plain test function, not a `cases.json` case, so the 94-case floor and the MANIFEST are untouched.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-info --test golden_sysinfo && cargo test -p gamelib-info --lib sysinfo && cargo fmt -p gamelib-info --check && grep -qF 'let memory = get_memory_info(ctx, host).await;' crates/gamelib-info/src/sysinfo/mod.rs && grep -qF 'Could not read the page size: sysctl missing or failed' crates/gamelib-info/src/sysinfo/memory.rs && grep -qF 'Could not read memory: vm_stat missing or failed' crates/gamelib-info/src/sysinfo/memory.rs && test "$(grep -oF '"kind": "spawn-failure-falls-back"' crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json | wc -l)" -eq 2 && test -z "$(git status --porcelain -- crates/gamelib-info/tests/fixtures/golden/sysinfo/expected crates/gamelib-info/tests/fixtures/golden/sysinfo/cases.json)"</automated>
    No prettier check (the paths are `.rs` files and the prettier-ignored `deltas.json`); rustfmt covers the Rust.
  </verify>
  <done>The macOS memory probe cannot fail the read. The sysctl golden replays as the defaults read with its note, and
  the vm_stat test passes. One commit:
  `fix(quick-261129-adp): a sysctl or vm_stat that cannot start falls back instead of failing the read`.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Windows OS query falls back; docs say what can still fail; close the todo</name>
  <files>src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs, src-tauri/crates/gamelib-info/src/sysinfo/mod.rs, src-tauri/crates/gamelib-info/tests/sysinfo_host.rs, src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json, src-tauri/src/info_dispatch.rs, .planning/todos/pending/2026-11-25-one-missing-probe-binary-fails-the-whole-system-information-read.md, .planning/todos/completed/2026-11-25-one-missing-probe-binary-fails-the-whole-system-information-read.md</files>
  <behavior>
    - Golden `windows-os-info-powershell-missing-rejects-the-whole-read` replays as a successful read with these values. Total 34359738368 (`32 GiB`) and used 21474836480 (`20 GiB`). One GPU, the NVIDIA object as `windows-gpu-array-nvidia-and-amd/result.json` records it (deviceId `2684`, vendorId `10de`, subdeviceId `88ee`, subvendorId `1043`, driverVersion `537.13`, `AD104 [GeForce RTX 4070]`, `NVIDIA Corporation`). OS win32 `Unknown Windows Version` version `10.0.22631`. Its spawns are the two recorded PowerShell queries, then the four version probes. Its one event is `Could not read the Windows version: powershell missing or failed`. Its recorded `dns.json` and `cache.json` hold unchanged.
    - `sysinfo_host.rs`'s Linux OS test still passes against the infallible `get_os_info`.
  </behavior>
  <action>
1. `os_info.rs` (the todo's Solution, Windows half).
   - `os_info_windows(ctx)` returns `OsDetail`. On a `run_probe` `Err(_)`, call
     `ctx.note("Could not read the Windows version: powershell missing or failed")` and return
     `OsDetail::named("Unknown Windows Version")`, the answer a timeout's empty stdout already gives through
     `parse_windows_os`. On `Ok(out)`, return `parse_windows_os(&out.stdout)`.
   - `get_os_info` returns `OsDetail`. Its three arms have no `Ok` wrap.
   - Drop the `ProbeError` import if it is unused.
   - Rewrite the `os_info_windows` doc sentence about a PowerShell that cannot start: it now falls back with one fixed
     note.
   - Do not touch `strip_quotes` or `parse_os_release`. Sibling 261129-adv owns those, and the batch partitioner keeps
     the two items in separate waves.

2. `mod.rs`.
   - `probe_parts`: `let os = get_os_info(ctx, host).await;`.
   - Rewrite the docs that still say a missing binary rejects the read. That is the module header bullet (lines 6-7) and
     the `probe_parts` doc ("The first probe that cannot start rejects the whole read"). A probe that cannot start now
     reaches the fallback a timeout reaches, with one fixed note (`deltas.json`, kind `spawn-failure-falls-back`). The
     read fails only for a host that lists no CPU, or for a cancelled read.
   - Adjust the `ProbeError::Spawn` doc to say that every probe caller falls back on it, so it never ends a read.

3. `sysinfo_host.rs`: the `get_os_info` call returns `OsDetail` directly. Drop the `.expect(...)` and keep the
   assertions.

4. `info_dispatch.rs`: the `read_system_info` doc no longer lists "a program the probes name" among the failure texts.
   The remaining texts are fixed sentences.

5. `deltas.json`. Remove the powershell case's existing `result.json` `replace` entry and add the two entries in the
   same form as Tasks 1-2.
   - The `spawn-failure-falls-back` entry:
     - `scripts`: `comet` and `managers` copied verbatim from the scenario of
       `system-information-probes-spawn-through-the-runner-windows-os-info-runs-powershell-and-falls-back-when-it-fails`.
     - `spawns`: that case's `/pins/bin/comet --version` entry, without `seq` and `result`.
     - `rust`: the read described in the behavior block, with CPU `12th Gen Intel(R) Core(TM) i7-12700K` with 20 cores,
       steamDeckInfo `{ "isDeck": false }`, both flags false, and softwareInUse copied from that sibling's
       `result.json`.
     - `reason`: say that the GPU query and both name lookups ran before the OS query, as the TS recorded, and the
       Windows version now falls back as a timeout's unparsable answer already did.
   - The `events.json` `replace` entry: `[{ "level": "warning", "text": "Could not read the Windows version: powershell missing or failed" }]`.
   - If sibling 261129-adv has already landed entries in this file, keep them. Your entries are additional array
     elements.

6. Close the todo.
   - Append `## Resolution (2026-11-29)` to the pending file, matching the shape of
     `.planning/todos/completed/2026-11-25-launch-command-log-line-carries-the-raw-home-path-and-env.md`'s Resolution:
     - **Where the code is now.** The TS files the todo names were removed; the probes are `gamelib-info`'s
       `sysinfo/memory.rs` and `sysinfo/os_info.rs`.
     - **The decision.** The four fallbacks and their four fixed notes, plus `vm_stat` and why it is included.
     - **How it is verified.** The `spawn-failure-falls-back` delta kind and its three entries, the vm_stat test, and the
       two shell tests. No recorded golden file was edited.
     - **The commits, by subject.**
     - That no live-app run was made.
   - Then `git mv` it to `.planning/todos/completed/` under the same filename. Keep the frontmatter as it is: `completed/`
     is exempt from the triage gate.

7. Run `graphify update .` from the repo root (the CLAUDE.md rule after code changes).
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-info --test golden_sysinfo && cargo test -p gamelib-info --test sysinfo_host && cargo test -p gamelib-info --lib sysinfo && cargo test --bin gamelib-shell a_system_information_read_with_no_runner && cargo test --bin gamelib-shell the_copy_without_a_context && cargo fmt -p gamelib-info --check && rustfmt --check --edition 2021 src/info_dispatch.rs && grep -qF 'let os = get_os_info(ctx, host).await;' crates/gamelib-info/src/sysinfo/mod.rs && grep -qF 'Could not read the Windows version: powershell missing or failed' crates/gamelib-info/src/sysinfo/os_info.rs && test "$(grep -oF '"kind": "spawn-failure-falls-back"' crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json | wc -l)" -eq 3 && ! grep -qF 'still fails as a whole' crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json && test -z "$(git status --porcelain -- crates/gamelib-info/tests/fixtures/golden/sysinfo/expected crates/gamelib-info/tests/fixtures/golden/sysinfo/cases.json)" && cd .. && test -f .planning/todos/completed/2026-11-25-one-missing-probe-binary-fails-the-whole-system-information-read.md && test ! -e .planning/todos/pending/2026-11-25-one-missing-probe-binary-fails-the-whole-system-information-read.md && grep -q '^## Resolution (2026-11-29)' .planning/todos/completed/2026-11-25-one-missing-probe-binary-fails-the-whole-system-information-read.md && pnpm planning-gates</automated>
    Then run `cd src-tauri && cargo clippy -p gamelib-info --all-targets` and confirm that no warning points into
    `sysinfo/memory.rs`, `sysinfo/os_info.rs`, `sysinfo/mod.rs`, `tests/golden_sysinfo.rs` or `tests/sysinfo_host.rs`
    (CI runs a shrink-only clippy ratchet). No prettier check: the paths are `.rs` files plus the prettier-ignored
    `deltas.json` and `.planning/` todo.
  </verify>
  <done>No missing probe binary fails the System Information read on any OS. The three TS error goldens replay through
  documented `spawn-failure-falls-back` deltas. The docs say what can still fail. The todo is in `completed/` with its
  Resolution, and `pnpm planning-gates` passes. Two commits: `fix(quick-261129-adp): a Windows OS query that cannot
  start falls back instead of failing the read` (code and deltas), then
  `docs(todo): close the one-missing-probe-binary todo` (the move).</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| probe child process to gamelib-info | Output and spawn errors of `free`, `sysctl`, `vm_stat` and `powershell` cross into the read; spawn-error text can carry a path or an OS error |
| gamelib-info to gamelib.log / renderer | The fallback notes and the System Information object leave the crate for the log and the UI |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-adp-01 | Information disclosure | `ctx.note` lines in memory.rs / os_info.rs | medium | mitigate | Each note is a fixed string literal that names only the crate's own program identifier and never interpolates the `ProbeError`, stderr or stdout (prohibition 1, same as gpu.rs). Each Task greps the exact literal, and the golden events delta pins the text byte for byte. |
| T-adp-02 | Tampering | golden replay (`golden_sysinfo.rs` `spawn-failure-falls-back`) | low | mitigate | The harness asserts that every `scripts` key was `null` in the recorded scenario, so a delta can only answer probes the TS never reached and cannot rewrite a recorded answer. Every delta carries a reason over 20 characters (the existing `load` assertion), `assert_all_used` fails on an unused delta, and each verify checks that `expected/` and `cases.json` are unmodified. |
| T-adp-03 | Denial of service | `probe_parts` read assembly | medium | mitigate | This is the defect being fixed. One absent helper no longer rejects the read, and every probe stays bounded by `PROBE_TIMEOUT` (30 s), so continuing past a failed probe adds no unbounded wait (the Rust shutdown contract, rule 4). |
| T-adp-04 | Repudiation / integrity of displayed data | System Information shows `0 B` memory | low | accept | A zero is the value a timeout already produced, and the warning line records why. The user still gets every other field instead of nothing. |
| T-adp-SC | Tampering | npm/pip/cargo installs | low | accept | This plan installs no package and adds no dependency. Nothing is subject to the legitimacy gate. |
</threat_model>

<verification>
- `cd src-tauri && cargo test -p gamelib-info` (the whole crate: goldens, sysinfo_host and unit tests) passes.
- `cd src-tauri && cargo test --bin gamelib-shell a_system_information_read_with_no_runner` and
  `... the_copy_without_a_context` pass.
- `git status --porcelain` lists nothing under `golden/sysinfo/expected/` or `cases.json`.
- `deltas.json` holds exactly three `spawn-failure-falls-back` entries and three matching `events.json` `replace`
  entries for the three error case ids. None of the removed rejected-read entries remains.
- `pnpm planning-gates` passes. The todo is in `completed/` with `## Resolution (2026-11-29)`.
</verification>

<success_criteria>
- On every OS, a probe binary that cannot start gives the timeout fallback and one fixed warning, never a rejected
  System Information read.
- The fallback is recorded in `deltas.json` as one deliberate change with its reasons, and the TS goldens stay as
  recorded.
- The shell's no-runner tests describe the new behaviour, and the failed-read branch of the copy is still tested.
- The todo is closed with a Resolution that names the commits.
</success_criteria>

<output>
Create `.planning/quick/261129-adp-fix-the-todo-at-planning-todos-pending-2026-11-25-one-missin/261129-adp-SUMMARY.md` when done.
</output>
