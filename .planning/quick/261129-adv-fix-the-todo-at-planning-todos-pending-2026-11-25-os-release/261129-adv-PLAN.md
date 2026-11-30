---
phase: quick-261129-adv
plan: 01
type: execute
wave: 2
depends_on: ["261129-adp"]
files_modified:
  - src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs
  - src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs
  - src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json
  - .planning/todos/pending/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md
  - .planning/todos/completed/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md
files_deleted:
  - .planning/todos/pending/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md
autonomous: true
requirements:
  - "quick:261129-adv"

must_haves:
  truths:
    - "An os-release with no `VERSION=` line and `VERSION_ID=\"22.04\"` plus `VERSION_CODENAME=jammy` gives the OS version `22.04 jammy`, and the System Information text line reads `OS: Quoted 22.04 jammy (linux)`, not `OS: Quoted \"22.04\" jammy (linux)`."
    - "Every os-release field the parser reads (`NAME`, `PRETTY_NAME`, `VERSION`, `VERSION_ID`, `VERSION_CODENAME`) loses one enclosing pair of matching quotes, double or single. `NAME='Quoted OS'` plus `VERSION='9'` reads `OS: Quoted OS 9 (linux)`. A value with a quote at one end only, or with mismatched quotes (`\"x'`), is kept as written."
    - "A field that is empty after its quotes are removed counts as absent, like an unquoted empty one does. `NAME=\"\"` falls back to `PRETTY_NAME`, then to `Linux`. `VERSION_ID=\"22.04\"` with `VERSION_CODENAME=\"\"` gives no os-release version, never `22.04 ` with a trailing space. `VERSION=\"\"` falls through to `VERSION_ID VERSION_CODENAME`."
    - "All 94 `golden/sysinfo` cases replay green. Only `os-release-quoted-version-id-keeps-its-quotes` and `os-release-single-quotes-are-kept` change, and each passes through its own `os-release-unquoted` entry in `deltas.json`, with a reason. No file under `golden/sysinfo/expected/`, `cases.json` or `MANIFEST.json` is edited: they are the TS recording, and the TS recorder is deleted."
    - "The golden harness fails any successful read whose OS name or version starts or ends with a `\"` or `'`, across every case, so the rule cannot regress silently."
    - "adp's changes to the same three files (the Windows OS probe in `os_info.rs`, its own `deltas.json` entries and any delta kind it adds to the harness) survive this plan unchanged."
    - "The todo is in `.planning/todos/completed/` with a `## Resolution` section, and nothing is left in `pending/`."
  artifacts:
    - path: "src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs"
      provides: "`strip_quotes` removes one matching pair of `\"` or `'`. `parse_os_release` unquotes every field before the empty check, with unit cases for each rule."
      contains: "fn strip_quotes"
    - path: "src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs"
      provides: "the `os-release-unquoted` delta kind, applied to `result.json` (`systemInfo.OS`) and to the `OS: ` line of `text.json`, plus a no-enclosing-quote guard on every read's OS name and version"
      contains: "os-release-unquoted"
    - path: "src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json"
      provides: "two recorded differences, one per changed case, each with its reason"
      contains: "\"kind\": \"os-release-unquoted\""
    - path: ".planning/todos/completed/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution"
  key_links:
    - from: "src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json"
      to: "src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs"
      via: "each entry's `rust.OS` replaces the recorded `systemInfo.OS`, and its `rust.osLine` replaces the recorded `OS: ` text line. `Deltas::find` marks it used, and `Deltas::assert_all_used` fails a dead entry."
      pattern: "os-release-unquoted"
    - from: "src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs"
      to: "src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs"
      via: "`run_case` reads through `fetch_system_info` -> `get_os_info` -> `os_info_linux` -> `parse_os_release`, then `format_system_info`, over each case's scripted `osReleaseFiles`"
      pattern: "parse_os_release"
---

<objective>
Fix the todo `2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes` (severity minor,
`ready: code`) the way it asks. Its Solution says: once the Rust parser replays the golden, decide the quoting rule
("strip both quote styles on every field") "in the Rust parser and the golden together, in one deliberate change
recorded in `deltas.json`". The Rust parser replays the golden (88.1-09, `3027711fe`). The TS file the todo cites,
`src/backend/utils/systeminfo/osInfo/linux.ts`, no longer exists, and nothing under `src/` parses os-release. So this
fix is Rust-only. The one parser is `parse_os_release` in `src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs`, and
`strip_quotes` there has no other caller (grep at `d4db04823`).

**The quoting rule (planner's discretion; the todo fixes only "both styles, every field"):**

1. Every field the parser reads (`NAME`, `PRETTY_NAME`, `VERSION`, `VERSION_ID`, `VERSION_CODENAME`) is unquoted.
   Today only `NAME`, `PRETTY_NAME` and `VERSION` are, so the `VERSION_ID VERSION_CODENAME` fallback prints raw
   quotes.
2. Unquoting removes exactly one enclosing pair of the same quote character, `"` or `'`, which are the two styles the
   os-release spec allows. A quote at one end only, or mismatched ends (`"x'`), is kept as written. The inner text is
   not touched. A lone `"` or `'` still unquotes to nothing, as the ported lone-`"` behaviour does today, so it falls
   under rule 3.
3. A field that is empty after unquoting counts as absent, the same as an unquoted empty value does today. Without
   this rule, rule 1 would turn `VERSION_ID="22.04"` + `VERSION_CODENAME=""` into `22.04 ` (trailing space), and a
   quoted-empty `VERSION=""` would block the `VERSION_ID VERSION_CODENAME` fallback. Under this rule a quoted-empty
   and an unquoted-empty value mean the same thing, as they do in the shell syntax os-release uses.

Only two golden cases change under this rule. I measured this by listing every distinct `osReleaseFiles` input in
`cases.json` at `d4db04823`. There are 11 of them, and none of the other nine has a single-quoted value, a quoted
`VERSION_ID`/`VERSION_CODENAME` without `VERSION`, or a quoted-empty field. The two case ids name the TS behaviour
("keeps its quotes", "are kept"). They stay as recorded, because they are keys into the TS recording, and the delta
reasons say so.

**Delivery as two vertical slices, each one green and committed:** Task 1 is the tracer: the double-quoted
`VERSION_ID` path through parser, harness and `deltas.json`. Task 2 adds the single-quote style and the
suite-wide guard. Task 3 closes the todo.

**Ordering with sibling 261129-adp.** adp ("one missing probe binary fails the whole System Information read") edits
the same three code files. It changes `os_info_windows` in this `os_info.rs`, it records its fallback in this
`deltas.json` (its todo's Solution says so, against `windows-os-info-powershell-missing-rejects-the-whole-read` among
others), and it probably adds a delta kind to `Deltas::load` in `golden_sysinfo.rs`. This plan therefore runs after
adp. Read all three files fresh at task start, and do not rely on line numbers: name functions and keys. Keep every
adp entry and kind exactly as adp left it.

Output: the parser fix, its unit cases, two `deltas.json` entries, the harness delta kind and guard, and the closed
todo.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md
@src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs
@src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs
@src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json
@src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected/os-release-quoted-version-id-keeps-its-quotes/result.json
@src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected/os-release-quoted-version-id-keeps-its-quotes/text.json
@src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected/os-release-single-quotes-are-kept/result.json
@src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected/os-release-single-quotes-are-kept/text.json
@.planning/todos/completed/2026-11-25-format-system-info-prints-the-word-undefined-for-a-gpu-without-sub-ids-or-driver.md

Interface facts (read at `d4db04823`, re-check after adp lands):

- `os_info.rs`: `pub(crate) fn strip_quotes(text: &str) -> String` strips one `"` pair only.
  `pub(crate) fn parse_os_release(contents: &str) -> OsDetail` builds a `field` closure from
  `line_after_key(contents, key).filter(|v| !v.is_empty())`. That is an empty check on the RAW value, before unquoting.
  `name` matches `(field("NAME="), field("PRETTY_NAME="))` and falls back to `"Linux"`. `version` matches
  `(field("VERSION="), field("VERSION_ID="), field("VERSION_CODENAME="))`. The ID+codename arm is
  `format!("{id} {codename}")` with no unquoting. The final `version.filter(|v| !v.is_empty())` stays.
  `OsDetail { name: String, version: Option<String> }`. A `None` version is filled by the caller from `os.release()`.
  Unit tests in `mod tests`: `strip_quotes_removes_one_pair_of_double_quotes_only`,
  `os_release_prefers_name_then_pretty_name_then_linux`, `os_release_version_is_the_version_field_or_id_with_codename`
  and `windows_os_needs_caption_and_version_text`. That is 4 tests under the `sysinfo::os_info` filter at `d4db04823`.
- `golden_sysinfo.rs`: delta kind consts `VERSION_DIRECT_SPAWN`, `VERSION_BOUNDED`, `GPU_FIELD_UNKNOWN`. `Deltas::load`
  asserts each kind is in an allowed list and each `reason` is longer than 20 chars. `Deltas::find(id, file)` returns
  the first entry matching `file` and the case `id` (it excludes the wildcard kinds) and marks it used.
  `Deltas::expected(id, file, want)` matches `Some(d) if d.kind == "replace"`, then a generic `Some(d)` arm that is the
  `env-inherited` rewrite, then `None`. `Deltas::expected_text(want)` applies the GPU word. `Deltas::assert_all_used`.
  `run_case` compares `json!({ "systemInfo": info.to_value() })` with `deltas.expected(id, "result.json", ..)`, and
  `format_system_info(info, machine.platform)` with `deltas.expected_text(text)`. It already fails any text containing
  `undefined`.
- The text's OS line comes from `format.rs`: `OS: {os_name} {os_version} ({os_platform})`, one line per text.
- The two changed cases, as the TS recorded them:
  `os-release-quoted-version-id-keeps-its-quotes`: input `NAME="Quoted"`, `VERSION_ID="22.04"`, `VERSION_CODENAME=jammy`.
  Recorded `systemInfo.OS` is `{platform: linux, version: "\"22.04\" jammy", name: Quoted}`, and the text line is
  `OS: Quoted "22.04" jammy (linux)`.
  `os-release-single-quotes-are-kept`: input `NAME='Quoted OS'`, `VERSION='9'`. Recorded `systemInfo.OS` is
  `{platform: linux, version: "'9'", name: "'Quoted OS'"}`, and the text line is `OS: 'Quoted OS' '9' (linux)`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1 (tracer): a double-quoted VERSION_ID reads unquoted, through the parser, the harness and deltas.json</name>
  <files>src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs, src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs, src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json</files>
  <behavior>
    - `parse_os_release("NAME=\"Quoted\"\nVERSION_ID=\"22.04\"\nVERSION_CODENAME=jammy\n")` has name `Quoted` and version `Some("22.04 jammy")`.
    - `parse_os_release("NAME=A\nVERSION_ID=1\nVERSION_CODENAME=\"jammy\"\n").version` is `Some("1 jammy")`.
    - `parse_os_release("NAME=\"\"\nPRETTY_NAME=\"Arch\"\n").name` is `Arch`. `parse_os_release("NAME=\"\"\n").name` is `Linux`.
    - `parse_os_release("NAME=A\nVERSION_ID=\"22.04\"\nVERSION_CODENAME=\"\"\n").version` is `None`.
    - `parse_os_release("NAME=A\nVERSION=\"\"\nVERSION_ID=1\nVERSION_CODENAME=x\n").version` is `Some("1 x")`.
    - The existing three os-release tests and the Windows test stay green unchanged, including `VERSION=\"\"` alone giving `None`.
  </behavior>
  <action>
    Start by measuring. Run the `sysinfo::os_info` filter and `--test golden_sysinfo` from `<verify>` and write down
    both passed counts as PRE. adp may have added tests, so PRE may not be 4. Also read adp's commit(s) on `main`
    (`git log --oneline -15`) and the current `Deltas::load` allowed-kinds list.

    RED. In `os_info.rs` `mod tests`, add two test fns with the `<behavior>` cases. Name them
    `os_release_unquotes_version_id_and_codename` (the first two bullets) and
    `os_release_field_empty_after_unquoting_is_absent` (bullets 3 to 5). Run the `sysinfo::os_info` filter and confirm
    the new ones fail on the old parser. Commit nothing yet.

    GREEN (parser). This implements rules 1 and 3 of the objective. Change only the `field` closure in
    `parse_os_release`. It now unquotes the raw value with `strip_quotes` first, then drops an empty result, so it
    yields `Option<String>`. Every match arm then uses the already-unquoted value: drop the per-arm `strip_quotes`
    calls, and the ID+codename arm joins the two unquoted values with one space. Keep the final empty filter on
    `version`. Rewrite the `parse_os_release` doc comment to state the rule: each field loses one enclosing quote
    pair, and a field empty after that counts as absent. Leave `strip_quotes` itself unchanged in this task, because
    single quotes are Task 2. Do not touch `os_info_windows` or `parse_windows_os` (adp's ground). Run the filter
    until it is green.

    Now replay `--test golden_sysinfo`. It must fail with exactly two mismatches, both for
    `os-release-quoted-version-id-keeps-its-quotes` (`result.json` and `text.json`). Any other failing case means the
    rule moved a case this plan did not account for. Stop and report it; do not add a delta for it.

    GREEN (harness + golden). In `golden_sysinfo.rs`, add `const OS_RELEASE_UNQUOTED: &str = "os-release-unquoted";`
    with a doc comment beside the other kind consts. It is the kind for an os-release case whose TS answer kept
    enclosing quotes; the Rust answer is the entry's `rust.OS` and `rust.osLine`. Add the const to the allowed list in
    `Deltas::load`, and keep every kind already there, adp's included.

    In `Deltas::expected`, add an arm `Some(d) if d.kind == OS_RELEASE_UNQUOTED` BEFORE the generic `Some(d)`
    (env-inherited) arm. It replaces the recorded `want["systemInfo"]["OS"]` with the entry's `rust["OS"]` and keeps
    every other key as recorded. It panics with a clear message if the recorded value has no `systemInfo.OS` (a delta
    on a read that failed as a whole) or if the entry has no `rust.OS` object.

    Add a method `Deltas::expected_os_line(&self, id: &str, text: String) -> String`. It looks up the case's
    `OS_RELEASE_UNQUOTED` entry by `id`. With none, it returns `text` unchanged. With one, it replaces the single line
    starting with `OS: ` with the entry's `rust["osLine"]` string. It panics if the text has no such line or more than
    one, or if the recorded line already equals `osLine` (a stale delta that rewrites nothing). In `run_case`, pass
    the `expected_text` result through `expected_os_line(id, ..)` before comparing. Do not change `run_sequence` or
    `run_filesize`.

    In `deltas.json`, append one entry. Hand-match the file's 2-space indent and inline `rust` objects, because it is
    prettier-ignored. The entry: `id` `os-release-quoted-version-id-keeps-its-quotes`, `file` `result.json`, `kind`
    `os-release-unquoted`, `rust` with `OS` = `{ "platform": "linux", "version": "22.04 jammy", "name": "Quoted" }`
    and `osLine` = `OS: Quoted 22.04 jammy (linux)`. Its `reason` says the following:
    - The TS built the version from VERSION_ID and VERSION_CODENAME without unquoting them, so `VERSION_ID="22.04"`
      printed `"22.04" jammy` in the text a user pastes into a bug report (todo 2026-11-25, a D-20 quirk recorded by
      88.1-05).
    - The Rust unquotes every os-release field, then treats an empty one as absent.
    - The case id names the TS behaviour and stays as recorded.
    - The golden files stay as the TS recorded them, and the harness swaps the OS object and the `OS:` line before it
      compares.

    Replay `--test golden_sysinfo` green, then run the rest of `<verify>`. Do not edit any file under
    `golden/sysinfo/expected/`, `cases.json` or `MANIFEST.json`. Commit exactly the three files as
    `fix(quick-261129-adv): a quoted VERSION_ID or VERSION_CODENAME reads unquoted in the System Information OS line`.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-info --lib sysinfo::os_info   # passed count [HEAD=4 @d4db04823; PRE=measured at task start after adp; EXPECT==PRE+2 GUARD MUTATION: move the empty filter back before strip_quotes in the field closure -> os_release_field_empty_after_unquoting_is_absent fails]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-info --lib   # passed count [HEAD=196 @d4db04823; EXPECT==PRE_LIB+2, where PRE_LIB is measured at task start]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-info --test golden_sysinfo   # passed count, 94 cases inside 3 tests [HEAD=3 EXPECT==3 @d4db04823 GUARD MUTATION: delete the new deltas.json entry -> result.json and text.json mismatches for os-release-quoted-version-id-keeps-its-quotes only; set its osLine to the recorded TS line -> the stale-delta panic]</automated>
    <automated>grep -c '"kind": "os-release-unquoted"' src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json   # count [HEAD=0 EXPECT==1 @d4db04823]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-info -- --check   # exit status; rustfmt, because prettier has no parser for .rs [HEAD=0 EXPECT==0 @d4db04823]</automated>
    <automated>cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-info --all-targets -- -D warnings   # exit status [HEAD=0 EXPECT==0]</automated>
    <automated>git diff --quiet HEAD -- src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/cases.json src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/MANIFEST.json   # exit status, run before the commit: the TS recording is untouched [EXPECT==0]</automated>
    <automated>for p in src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"inferredParser":[[:space:]]*null' || { echo "prettier now sees $p: add npx prettier --check for it"; exit 1; }; done   # exit status. This is the formatter convention: measured at d4db04823, both .rs paths report ignored:false with inferredParser null, and deltas.json reports ignored:true, so prettier matches none of them and a --check would be vacuous. It is omitted for that reason, and this line fails if that ever stops holding [EXPECT==0]</automated>
    <automated>FILES="$(git show --no-renames --name-only --format= HEAD)" && test "$(printf '%s\n' "$FILES" | sort | tr '\n' ' ')" = "src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs "   # exit status, run after the commit: it holds exactly the three files [EXPECT==0]</automated>
  </verify>
  <done>
    The double-quoted `VERSION_ID` case reads `22.04 jammy` and `OS: Quoted 22.04 jammy (linux)`. The parser unquotes
    every field before its empty check. `golden_sysinfo` is green over 94 cases, with exactly one
    `os-release-unquoted` entry, and that entry is used. adp's entries and kinds are unchanged. The tracer commit holds
    exactly the three files.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: single-quoted os-release values read unquoted, and every read's OS is guarded against enclosing quotes</name>
  <files>src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs, src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs, src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json</files>
  <behavior>
    - `strip_quotes`: `"Ubuntu"` -> `Ubuntu`. `'Ubuntu'` -> `Ubuntu`. `'Quoted OS'` -> `Quoted OS`. `""` -> empty. `''` -> empty. A lone `"` -> empty. A lone `'` -> empty.
    - `strip_quotes` keeps one-ended and mismatched values: `"open` -> `"open`, `'open` -> `'open`, `"mixed'` -> `"mixed'`, `'mixed"` -> `'mixed"`.
    - `strip_quotes` removes one pair only and leaves the inside alone: `""x""` -> `"x"`, `"'x'"` -> `'x'`, `'it"s'` -> `it"s`.
    - `parse_os_release("NAME='Quoted OS'\nVERSION='9'\n")` gives name `Quoted OS` and version `Some("9")`. `PRETTY_NAME='Arch'` alone gives `Arch`. `NAME=A\nVERSION_ID='3.5.7'\nVERSION_CODENAME='holo'` gives `Some("3.5.7 holo")`. `NAME=''` alone gives `Linux`. `NAME=A\nVERSION=''\n` gives version `None`.
  </behavior>
  <action>
    This implements rule 2 of the objective for the single-quote style. Re-read the three files, because Task 1 just
    changed them.

    RED. Replace the test `strip_quotes_removes_one_pair_of_double_quotes_only` with
    `strip_quotes_removes_one_matching_pair_of_double_or_single_quotes`, covering the three `strip_quotes` bullets.
    Its old single-quote assertion inverts, so the rename is honest. Add `os_release_unquotes_single_quoted_fields`
    with the `parse_os_release` bullet. Run the `sysinfo::os_info` filter and confirm both fail.

    GREEN (parser). `strip_quotes` removes the first and last character when the text starts and ends with the same
    quote character, `"` or `'`. A lone quote is both, and unquotes to nothing, as before. Otherwise the text is
    returned as written. Rewrite its doc comment to say that, and drop the word "specifically". Filter green.

    Replay `--test golden_sysinfo`. It must now fail for `os-release-single-quotes-are-kept` only (`result.json` and
    `text.json`). Anything else: stop and report.

    GREEN (golden). Append a second `os-release-unquoted` entry to `deltas.json`: `id`
    `os-release-single-quotes-are-kept`, `file` `result.json`, `rust` with `OS` =
    `{ "platform": "linux", "version": "9", "name": "Quoted OS" }` and `osLine` = `OS: Quoted OS 9 (linux)`. Its
    `reason` says the following:
    - The TS stripQuotes knew only double quotes, so `NAME='Quoted OS'` and `VERSION='9'` printed with their single
      quotes, although the os-release spec allows both styles.
    - The Rust removes one matching enclosing pair of either.
    - The case id names the TS behaviour and stays as recorded.

    GUARD. In `run_case`, for a read that succeeded, add a failure when the Rust `systemInfo.OS.name` or
    `systemInfo.OS.version` (each when it is a string) starts or ends with `"` or `'`. Phrase it like the existing
    `undefined` guard, naming the case and the value. This makes rule 2 an invariant over all 94 cases, not just the
    two with deltas. The guard checks the Rust answer, never the recorded one.

    Replay green, run the rest of `<verify>`, then run `graphify update .` (CLAUDE.md, after modifying code;
    `graphify-out/` is gitignored, so this touches no tracked file). Commit exactly the three files as
    `fix(quick-261129-adv): os-release values in single quotes read unquoted`.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-info --lib sysinfo::os_info   # passed count [EXPECT==PRE+3, PRE from Task 1 (one renamed test, one new) GUARD MUTATION: make strip_quotes check only '"' again -> strip_quotes_removes_one_matching_pair_of_double_or_single_quotes and os_release_unquotes_single_quoted_fields fail]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-info --lib   # passed count [EXPECT==PRE_LIB+3]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-info --test golden_sysinfo   # passed count, 94 cases inside 3 tests [EXPECT==3 GUARD MUTATION: make strip_quotes check only '"' again -> a result.json mismatch for os-release-single-quotes-are-kept plus the enclosing-quote guard naming 'Quoted OS'; delete the second entry -> result.json and text.json mismatches for that case only]</automated>
    <automated>grep -c '"kind": "os-release-unquoted"' src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json   # count [EXPECT==2]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-info -- --check   # exit status [EXPECT==0]</automated>
    <automated>cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-info --all-targets -- -D warnings   # exit status [EXPECT==0]</automated>
    <automated>git diff --quiet HEAD -- src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/cases.json src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/MANIFEST.json   # exit status, run before the commit [EXPECT==0]</automated>
    <automated>for p in src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"inferredParser":[[:space:]]*null' || { echo "prettier now sees $p: add npx prettier --check for it"; exit 1; }; done   # exit status; the same reasoning as Task 1: prettier matches none of these paths, so the --check is omitted [EXPECT==0]</automated>
    <automated>FILES="$(git show --no-renames --name-only --format= HEAD)" && test "$(printf '%s\n' "$FILES" | sort | tr '\n' ' ')" = "src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs "   # exit status, run after the commit [EXPECT==0]</automated>
  </verify>
  <done>
    `NAME='Quoted OS'` + `VERSION='9'` reads `OS: Quoted OS 9 (linux)`. `strip_quotes` handles both styles and keeps
    one-ended and mismatched values. `golden_sysinfo` is green over 94 cases, with two used `os-release-unquoted`
    entries and a guard that fails any read whose OS name or version keeps an enclosing quote. The commit holds exactly
    the three files.
  </done>
</task>

<task type="auto">
  <name>Task 3: close the todo with its Resolution</name>
  <files>.planning/todos/pending/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md, .planning/todos/completed/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md</files>
  <action>
    Move the todo with `git mv` from `pending/` to `completed/`, keeping its frontmatter byte for byte (`severity:
    minor`, `platform: any`, `ready: code` stay in that order). Append a `## Resolution` section, shaped like the
    completed `2026-11-25-format-system-info-prints-the-word-undefined-for-a-gpu-without-sub-ids-or-driver.md`. It
    should say:
    - It was fixed on 2026-11-29. Name both commit hashes from Tasks 1 and 2.
    - The TS half has no target: `src/backend/utils/systeminfo/osInfo/linux.ts` no longer exists, so the fix is in
      `os_info.rs` only.
    - The three rules, as in the objective, each with one reason.
    - Exactly two golden cases changed. Each goes through its own `os-release-unquoted` entry in `deltas.json`, and
      the `expected/` files stay as the TS recorded them.
    - `golden_sysinfo` fails any read whose OS name or version keeps an enclosing quote.
    - The counts: the `sysinfo::os_info` and `gamelib-info` lib passed counts, and `golden_sysinfo` as 3 tests over 94
      cases.

    Hand-match the file's wrap (about 120 columns) and voice, because the path is prettier-ignored. Run `pnpm
    planning-gates` and commit the rename alone as `docs(todo): close the os-release quotes todo`.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md && test ! -e .planning/todos/pending/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md   # exit status [HEAD=1 EXPECT==0 @d4db04823]</automated>
    <automated>grep -c '^## Resolution' .planning/todos/completed/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md   # count; the file is absent at HEAD [HEAD=error:2 EXPECT==1]</automated>
    <automated>grep -c '^ready: code$' .planning/todos/completed/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md   # count; the frontmatter survived the move [EXPECT==1]</automated>
    <automated>pnpm planning-gates   # gates passed [EXPECT: every gate passes, the same count as before the move GUARD MUTATION: leave a copy of the todo in pending/ without its ready: key]</automated>
    <automated>FILES="$(git show --no-renames --name-only --format= HEAD)" && test "$(printf '%s\n' "$FILES" | sort | tr '\n' ' ')" = ".planning/todos/completed/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md .planning/todos/pending/2026-11-25-os-release-quoted-version-id-and-single-quoted-values-keep-their-quotes.md "   # exit status, run after the commit: it holds exactly the rename [EXPECT==0]</automated>
  </verify>
  <done>
    The todo is in `completed/` with its frontmatter intact and a Resolution naming both fix commits. `pending/` has no
    copy, and `pnpm planning-gates` passes. Prettier: both paths are under `.planning`, which prettier ignores, so no
    `--check` is run. One would match zero files and prove nothing.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| host os-release file -> System Information | The text of `/run/host/os-release`, `/var/lib/snapd/hostfs/etc/os-release` or `/etc/os-release` is host-controlled. It flows into the Settings clipboard text and the launch log's System Information block. |
| TS golden recording -> Rust replay | `deltas.json` is the only sanctioned place where the Rust answer may differ from the recording. |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261129-adv-01 | Information disclosure | `parse_os_release` -> `format_system_info` text | low | mitigate | The change only removes enclosing quote characters from values the os-release file already supplies, and turns empty values into the existing fallbacks. No field, path or env value is added to the clipboard or launch-log text. Exact outputs are pinned by the new `os_info.rs` unit cases. |
| T-261129-adv-02 | Tampering | `Deltas::expected` / `Deltas::expected_os_line` (golden harness) | low | mitigate | The delta replaces only `systemInfo.OS` and the single `OS: ` line, and only for the two case ids its entries name. It panics on a missing OS object, a missing or duplicated `OS: ` line, or a stale entry that rewrites nothing. `assert_all_used` fails a dead entry. `run_case` independently fails any Rust OS name or version that keeps an enclosing quote. `git diff --quiet` proves `expected/`, `cases.json` and `MANIFEST.json` are untouched. |
| T-261129-adv-03 | Repudiation | `deltas.json` | low | mitigate | Each difference from the TS is an entry with its own reason (`Deltas::load` rejects a reason of 20 characters or fewer), and the todo's Resolution names both commits. |
| T-261129-adv-04 | Tampering | sibling adp's edits in the same three files | low | mitigate | The plan depends on 261129-adp, re-reads all three files at task start, keeps adp's kinds and entries as they are, and does not touch `os_info_windows` or `parse_windows_os`. The exact-file-set check after each commit catches a stray edit outside the three files. |
| T-261129-adv-SC | Tampering | npm/pip/cargo installs | low | accept | No dependency is added. `Cargo.toml`, `Cargo.lock` and `package.json` are untouched, so no package-legitimacy gate applies. |
</threat_model>

<verification>
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-info --lib` is green, and `sysinfo::os_info` gains 3 tests (two in Task 1, one in Task 2; one renamed).
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-info --test golden_sysinfo` is 3 tests over 94 cases, with two used `os-release-unquoted` entries.
- `cargo fmt -- --check` and `cargo clippy --all-targets -- -D warnings` are clean for `gamelib-info`.
- No golden recording file changed, and each fix commit holds exactly `os_info.rs`, `golden_sysinfo.rs` and `deltas.json`.
- These tests ran green on this Windows machine at `d4db04823` (`sysinfo::os_info` 4, `golden_sysinfo` 3), so local results are meaningful. CI's ubuntu leg is the backstop.
</verification>

<success_criteria>
- The System Information OS line never shows the enclosing quotes of an os-release value, double or single, in any field the parser reads.
- A quoted-empty os-release field behaves exactly like an unquoted-empty one.
- The change is recorded in `deltas.json`, once per changed case, with reasons. The TS recording is untouched, and a suite-wide guard keeps the rule.
- The todo is in `completed/` with a Resolution.
</success_criteria>

<output>
Create `.planning/quick/261129-adv-fix-the-todo-at-planning-todos-pending-2026-11-25-os-release/261129-adv-SUMMARY.md` when done
</output>
