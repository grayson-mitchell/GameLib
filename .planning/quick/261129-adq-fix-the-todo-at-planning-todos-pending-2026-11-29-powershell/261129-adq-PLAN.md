---
phase: quick-261129-adq
plan: 01
type: execute
wave: 1
depends_on: ["261129-adr", "261129-adt"]
files_modified:
  - src/backend/utils/powershellLiteral.ts
  - src/backend/utils/__tests__/powershellLiteral.test.ts
  - src/backend/storeManagers/gog/windowsElevation.ts
  - src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts
  - src/backend/storeManagers/steam/clientSetup.ts
  - src/backend/storeManagers/steam/__tests__/clientSetup.test.ts
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-launch/tests/windows_quoting.rs
  - src-tauri/crates/gamelib-launch/tests/golden_runner.rs
  - src-tauri/crates/gamelib-launch/tests/ps_oracle/mod.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json
  - .planning/todos/pending/2026-11-29-powershell-literal-builders-do-not-double-smart-quotes.md
  - .planning/todos/completed/2026-11-29-powershell-literal-builders-do-not-double-smart-quotes.md
  - .planning/todos/pending/2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes.md
  - .planning/todos/completed/2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes.md
  - .planning/todos/pending/2026-11-29-nile-setup-hands-powershell-its-post-install-command-unquoted.md
files_deleted:
  - .planning/todos/pending/2026-11-29-powershell-literal-builders-do-not-double-smart-quotes.md
  - .planning/todos/pending/2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes.md
autonomous: true
requirements:
  - "quick:261129-adq"
  - "todo:2026-11-29-powershell-literal-builders-do-not-double-smart-quotes"
  - "todo:2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes"

must_haves:
  truths:
    - "A value holding any of U+0027, U+2018, U+2019, U+201A or U+201B reaches a PowerShell statement built by the GOG elevation builders (windowsElevation.ts) or the Steam installer launch (clientSetup.ts) as ONE literal: every such character is doubled, U+201C is left alone. One jest case per character proves the builder; a real Windows PowerShell 5.1 round trip on win32 proves that a U+2019 payload ending in `; #` neither runs New-Item nor changes the argv the program receives, and that a working directory and argument holding all four typographic quotes arrive verbatim"
    - "There is one TS implementation of the literal: `toPowerShellLiteral` lives in `src/backend/utils/powershellLiteral.ts`, windowsElevation.ts and clientSetup.ts both import it, no production copy of the ASCII-only doubling is left under src/backend, and `pnpm boundaries` still passes (no steam -> gog import)"
    - "On the Rust PowerShell runner branch every argument is quoted by the CommandLineToArgvW rules (each `\"` backslash-escaped, the backslashes before a `\"` or the closing quote doubled, always wrapped in double quotes) inside the verbatim single-quoted literal, so `C:\\dir\\x`, `C:\\my dir\\`, `\\\\server\\share\\`, `a\"b` followed by `c`, `say \"hi\"` and `a\\\"b` reach the runner exactly. Proved end to end through the real powershell.exe by a new windows_quoting.rs test that fails at HEAD"
    - "For a part holding neither a backslash nor a double quote the word is byte for byte the old one, so no recorded golden changes: the delta `powershell-windows-quoted-arguments` is named in `golden/runner/deltas.json`, and a guard test pins that the 236 recorded PowerShell words in the runner goldens (in 55 strings, measured at planning through `git show`) hold no backslash and no double quote"
    - "The credential redaction is unchanged and still complete: the `'\"`...`\"'` frame `redact_wrapped` matches is kept, a composed unit test shows `--password` values holding backslashes and double quotes leave no fragment on the credential-free line, and golden_redaction stays green with no file of it edited"
    - "Both todos are in `.planning/todos/completed/` with a Resolution, the follow-up Nile todo is filed in `pending/` with the three triage keys, and `pnpm planning-gates` is 12/12"
  artifacts:
    - path: src/backend/utils/powershellLiteral.ts
      provides: "The one TS PowerShell single-quoted literal builder, doubling all five single-quote characters"
      contains: "export function toPowerShellLiteral"
    - path: src/backend/utils/__tests__/powershellLiteral.test.ts
      provides: "One jest case per single-quote character, plus U+201C and `$`/backtick left alone"
    - path: src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts
      provides: "The real-PowerShell round trips with typographic quotes (win32 only)"
    - path: src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
      provides: "`powershell_command` Windows-quoting each argument through a private `windows_argument`, with unit tests"
      contains: "fn windows_argument"
    - path: src-tauri/crates/gamelib-launch/tests/windows_quoting.rs
      provides: "The end-to-end test of backslashes and double quotes through call_runner and the real powershell.exe"
      contains: "fn the_powershell_form_hands_the_runner_backslashes_and_double_quotes_intact"
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json
      provides: "The delta's reason"
      contains: "powershell-windows-quoted-arguments"
  key_links:
    - from: src/backend/storeManagers/gog/windowsElevation.ts
      to: src/backend/utils/powershellLiteral.ts
      via: "`toPowerShellPathLiteral` and `toStartProcessArgumentList` call the imported `toPowerShellLiteral`, so every elevated statement (single step and the -EncodedCommand batch) gets the five-character doubling"
    - from: src/backend/storeManagers/steam/clientSetup.ts
      to: src/backend/utils/powershellLiteral.ts
      via: "`startGuidedClientInstall` builds the `-FilePath` argv element with the imported `toPowerShellLiteral` (its private copy is deleted)"
    - from: src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
      to: src-tauri/crates/gamelib-launch/src/runner/redact.rs
      via: "`call_runner` hands `powershell_command`'s argv to `get_runner_call_without_credentials(.., \"powershell\")`; `redact_wrapped` needs the `'\"<flag>\"','\"` opening and the `\"'` closing, which the always-wrapped quoting keeps"
    - from: src-tauri/crates/gamelib-launch/tests/golden_runner.rs
      to: src-tauri/crates/gamelib-launch/tests/ps_oracle/mod.rs
      via: "the new guard reads every recorded word through `ps_oracle::recorded_inner_values` and pins the count, so the oracle's keep-the-value-as-recorded rule stays valid only while no recorded word holds a backslash or a double quote"
---

<objective>
Close two todos that cover the same PowerShell quoting surface.

1. `2026-11-29-powershell-literal-builders-do-not-double-smart-quotes` (medium, any, code). The TS builders double only
   U+0027. Windows PowerShell 5.1 also ends a single-quoted string at U+2018, U+2019, U+201A and U+201B (measured
   2026-11-29). So an install path or a GOG-supplied string holding a typographic apostrophe closes the literal. At best
   the elevated statement fails to parse. At worst the text after it runs in an elevated PowerShell. The copies are
   `toPowerShellLiteral` in `src/backend/storeManagers/gog/windowsElevation.ts` and in
   `src/backend/storeManagers/steam/clientSetup.ts`.
2. `2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes` (minor, windows, code). Rust
   `powershell_command` (`call_runner.rs`) wraps each argument in double quotes with every backslash doubled. That is
   not CommandLineToArgvW quoting, so `C:\dir\x` reaches the runner as `C:\\dir\\x`, and an argument `a"b` followed by
   `c` arrives as one argument.

Purpose: whatever a value holds, PowerShell reads it as one literal, and the program at the far end receives exactly the
argument sent.

Output:
- one shared TS literal builder, with a case per character and real-PowerShell round trips;
- Windows-quoted arguments in the Rust runner form, with an end-to-end test through the real powershell.exe;
- the delta `powershell-windows-quoted-arguments` and a guard that pins it rewrites nothing recorded;
- both todos moved to `completed/`, and one follow-up todo filed.

Design choices (planner's discretion; record them in the SUMMARY):
- **TS: one shared module, not two patched copies.** The todo's defect exists because the literal was hand-copied
  twice. `.dependency-cruiser.cjs` rule `no-cross-store-manager` forbids steam importing gog, so the one implementation
  goes in the neutral `src/backend/utils/powershellLiteral.ts`, which imports nothing.
- **Rust: always wrap the argument in double quotes.** `toWindowsArgument` in windowsElevation.ts (the pattern the todo
  names) wraps only when the argument needs it. The Rust form wraps every argument, using the same escaping rules.
  Always wrapping is valid CommandLineToArgvW quoting. It keeps a part with no backslash and no double quote byte for
  byte the old word, so:
  - every recorded golden stays as it is (measured at planning: 0 of 236 recorded words hold either character);
  - the `'"`...`"'` frame that `redact_wrapped` matches does not move.

  Wrapping only when needed would change all 55 recorded strings and break the redaction matcher.
- **The runner word is not changed.** `-FilePath '"<runner path>"'` is a path, not an argument, and the todo does not
  name it.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-11-29-powershell-literal-builders-do-not-double-smart-quotes.md
@.planning/todos/pending/2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes.md
@.planning/quick/261129-21p-fix-the-todo-at-planning-todos-pending-2026-11-27-powershell/261129-21p-SUMMARY.md
@src/backend/storeManagers/gog/windowsElevation.ts
@src-tauri/crates/gamelib-launch/src/runner/call_runner.rs

Load `Skill("gamelib-conventions")` before writing a todo file or a `<verify>` block. The rules that apply here: the
todo triage frontmatter; the formatter check (prettier over the TS paths written; `.rs` files have no prettier parser,
and `.planning/**` and `tests/fixtures/golden/**` are prettier-ignored); fake-HOME isolation (the round trips use
`createRealRunner()`, which provides it); and the Rust spawn contract. This plan adds no Rust spawn: windows_quoting.rs
already spawns through `SpecProcRunner`.

Measured at planning (HEAD `d4db04823`, this Windows host):
- jest, Backend project: `windowsElevation.test.ts` + `clientSetup.test.ts` = 40 passed;
  `setupElevation.win32.test.ts` + `uninstallSafety.test.ts` = 18 passed. 58 total, 0 failed, nothing skipped.
- `pnpm -s planning-gates`: `12/12 planning gates passed.`
- Runner goldens, read through `git show HEAD:` because several case directories exceed MAX_PATH for Python: 236
  recorded PowerShell words (`` "`"value`"" ``) in 55 strings across 9 win32 cases. None holds a backslash or a double
  quote.
- Redaction vectors: 2 of 200 recorded words hold a backslash. One is the runner word `C:\Program Files\legendary.exe`.
  The other is the `--password` value `pw\\back\\slash` (two backslashes each), which is exactly the word the new
  quoting writes for that part. So the vectors stay reachable inputs, and no redaction fixture or redaction delta
  changes.

This plan runs after siblings 261129-adr and 261129-adt (`depends_on`). Both of their plans also edit `call_runner.rs`,
`golden_runner.rs` and `golden/runner/deltas.json`. Re-read those three files at execution time and measure the
baselines there, not from the numbers above. Keep every delta key and every test the siblings added, and put the new
code beside theirs.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: One TS PowerShell literal that doubles all five single-quote characters, proved through the real powershell.exe</name>
  <files>src/backend/utils/powershellLiteral.ts, src/backend/utils/__tests__/powershellLiteral.test.ts, src/backend/storeManagers/gog/windowsElevation.ts, src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts, src/backend/storeManagers/steam/clientSetup.ts, src/backend/storeManagers/steam/__tests__/clientSetup.test.ts</files>
  <behavior>
    - toPowerShellLiteral doubles each of U+0027, U+2018, U+2019, U+201A, U+201B: one jest case per character (for example via it.each), input `a<c>b` gives `'a<c><c>b'`
    - U+201C is left alone, and `$x`, `$(calc)` and backticks pass through unchanged (one case)
    - clientSetup: an installer path under a user folder holding U+2019 reaches the `-FilePath` argv element with that character doubled, and once every doubled pair of each of the five characters is removed, none of the five is left inside the outer quotes
    - Real Windows PowerShell 5.1 round trip (win32 only): an argument made of U+2019, then `; New-Item -ItemType File -Path `, U+2019, a marker path, U+2019, then `; #` does not create the marker, and the probe receives every argument verbatim
    - Real round trip (win32 only): a probe and working directory inside a folder whose name holds U+2019, U+2018, U+201A and U+201B, plus arguments holding each of them and U+201C, arrive verbatim (argv and cwd)
  </behavior>
  <action>
RED first (tracer): write the new test cases below before changing any production file. Run the verify jest command
and record in the SUMMARY which cases fail at HEAD and how. Expected: the per-character cases for U+2018 to U+201B fail.
The injection round trip either writes the marker or fails to parse. The smart-folder round trip exits non-zero or
receives a different argv. If any new round-trip case passes at HEAD, stop: the test is not measuring the defect, so
fix the test, not the code.

New module `src/backend/utils/powershellLiteral.ts`:
- It imports nothing, so that the jest suites that mock the logger and environment modules are unaffected.
- It exports `toPowerShellLiteral(value: string): string`. The function returns the value inside single quotes, with
  every character from the class U+0027 plus U+2018 through U+201B doubled. Use `replaceAll` with a global regex
  character class and the replacement `$&$&`, the same style as `toPowerShellPathLiteral`.
- Its doc comment states:
  - the measured fact: Windows PowerShell 5.1, 2026-11-29, `'a<U+2019>b'` fails with "The string is missing the
    terminator", and U+201C is not special;
  - that `POWERSHELL_SINGLE_QUOTES` in `src-tauri/crates/gamelib-launch/src/runner/call_runner.rs` is the Rust twin;
  - that it is shared because the store-manager boundary forbids one store importing another.
- Do not quote the old ASCII-only expression in any comment. The verify grep counts it.

`windowsElevation.ts`:
- Delete the local `toPowerShellLiteral` and import it from `backend/utils/powershellLiteral`.
- `toPowerShellPathLiteral` and `toStartProcessArgumentList` keep calling it unchanged.
- Add a fourth bullet to the header's "Three facts, measured" list (rename the list to "Four facts"): U+2018 to U+201B
  end a single-quoted string just as U+0027 does (measured 2026-11-29).

`clientSetup.ts`:
- Delete the private `toPowerShellLiteral` and import the shared one.
- Keep the reason from its doc comment (a Windows username may contain a space or an apostrophe) as a short comment at
  the `-FilePath` call site.
- Leave `hasLibraryFoldersVdf` unchanged. Its apostrophe stripping is unrelated to this todo.

Tests:
- `src/backend/utils/__tests__/powershellLiteral.test.ts`: the five per-character cases and the U+201C plus `$` and
  backtick case. Write the characters as `\u2018`-style escapes so the source stays ASCII.
- `windowsElevation.test.ts`:
  - Import `toPowerShellLiteral` from `backend/utils/powershellLiteral`. Keep the existing literal and path-literal cases
    where they are.
  - Add two `it` cases inside the existing winDescribe `261120-uzn real PowerShell round trip (not elevated)`, built like
    its current case: `startProcessStatement` with `elevate: false`, `powershellCommandArgs`, the describe's `spawnAsync`
    (createRealRunner, fake HOME), and `PROBE`.
  - Case 1, injection: the probe sits in the describe's existing folder. The marker sits in its own plain
    `mkdtempSync(join(tmpdir(), 'gl-marker-'))` folder with no quote characters. The probe arguments are the injection
    payload from the behavior list plus `it\u2019s`. Assert `existsSync(marker)` is false BEFORE reading out.json, so a
    RED names the injection rather than a missing file. Then assert exit code 0 and that the argv is verbatim.
  - Case 2, smart folder: `mkdtempSync(join(tmpdir(), 'gl o\u2019brien \u2018x\u2019 \u201Ay\u201B '))`, with the probe
    and out.json inside it and `workingDirectory` set to it. The probe arguments hold each typographic quote and U+201C.
    Assert exit code 0, the argv verbatim and the cwd equal to the folder.
  - Remove both new folders with `rmSync` in the describe's `afterAll`, or in a `finally` block.
- `clientSetup.test.ts`: one new case beside `D-UAT-17/T-0yc-01`. It calls `startGuidedClientInstall` with
  `{ ...setupDeps, paths: { steamSupportPath: '/Users/Jane O\u2019Brien/AppData/Roaming/gamelib/steam_store' } }` and
  asserts the `-FilePath` element as stated in the behavior list.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/utils/__tests__/powershellLiteral.test.ts src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts src/backend/storeManagers/steam/__tests__/clientSetup.test.ts src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts 2>&1 | grep -E '^Tests:'   # [HEAD: 58 passed over the four existing suites (the new file is missing); after RED: the new cases fail as recorded; EXPECT: 0 failed, no "skipped", at least 67 passed (58 + 6 literal cases + 2 round trips + 1 clientSetup case) on this win32 host]</automated>
    <automated>grep -rn --include=*.ts "replaceAll(\"'\", \"''\")" src/backend | grep -v '/__tests__/' | grep -c .   # [HEAD=2 (windowsElevation.ts:28, clientSetup.ts:54); EXPECT==0: no production copy of the ASCII-only doubling is left]</automated>
    <automated>pnpm -s codecheck && pnpm -s boundaries && npx eslint src/backend/utils/powershellLiteral.ts src/backend/utils/__tests__/powershellLiteral.test.ts src/backend/storeManagers/gog/windowsElevation.ts src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts src/backend/storeManagers/steam/clientSetup.ts src/backend/storeManagers/steam/__tests__/clientSetup.test.ts   # exit 0: types, the no-cross-store-manager import rule and lint all hold</automated>
    <automated>npx prettier --check src/backend/utils/powershellLiteral.ts src/backend/utils/__tests__/powershellLiteral.test.ts src/backend/storeManagers/gog/windowsElevation.ts src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts src/backend/storeManagers/steam/clientSetup.ts src/backend/storeManagers/steam/__tests__/clientSetup.test.ts   # exit 0. All six report `"ignored": false, "inferredParser": "typescript"` (measured for the two new paths at planning)</automated>
  </verify>
  <done>Both TS callers use the one shared builder. Every character PowerShell 5.1 reads as a single quote is doubled. The real-PowerShell round trips, RED at HEAD and recorded in the SUMMARY, pass on this Windows host. Codecheck, boundaries, eslint and prettier are clean, and the task is committed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The Rust PowerShell runner form Windows-quotes each argument (delta powershell-windows-quoted-arguments)</name>
  <files>src-tauri/crates/gamelib-launch/src/runner/call_runner.rs, src-tauri/crates/gamelib-launch/tests/windows_quoting.rs, src-tauri/crates/gamelib-launch/tests/golden_runner.rs, src-tauri/crates/gamelib-launch/tests/ps_oracle/mod.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json</files>
  <behavior>
    - windows_argument quotes by the CommandLineToArgvW rules and always wraps. These are runtime values, not Rust source escapes:
      - `C:\dir\x` gives `"C:\dir\x"`
      - `C:\my dir\` gives `"C:\my dir\\"`
      - a lone backslash gives `"\\"`
      - `a"b` gives `"a\"b"`
      - `a\"b` gives `"a\\\"b"`
      - `x y\\` gives `"x y\\\\"`
      - the empty part gives `""`
      - a lone `"` gives `"\""`
    - powershell_command's argument word is powershell_literal of that, so the five single-quote characters are still doubled. The runner word is unchanged (`'"<runner path>"'`, backslashes not doubled)
    - For every part holding no backslash and no double quote, the word equals the old form restated in the test: `'"`, the part with the five single-quote characters doubled, then `"'`. Cover at least `launch`, `two words`, `$HOME`, `it's`, a U+2019, `--flag=v` and the empty part
    - A `--password` value holding backslashes and double quotes is fully redacted on the credential-free PowerShell line, and `--keep` survives
    - End to end through the real powershell.exe, the runner's argv equals the parts exactly. The parts are: `C:\dir\x`, `C:\my dir\`, `\\server\share\`, a lone backslash, `a"b`, `c`, `say "hi"`, `a\"b`, `x y\\`, a lone `"`, `--password=a\"b`, and `pa$$"word'\`
  </behavior>
  <action>
Baseline first. Before editing, run the windows_quoting, `--lib runner::` and golden_runner commands from the verify
block and record their pass counts in the SUMMARY. The counts at 21p were 3, 57 and 16. Siblings may have moved them
since.

RED: add the new end-to-end test to `windows_quoting.rs` first. Name it
`the_powershell_form_hands_the_runner_backslashes_and_double_quotes_intact`.
- Build it like the existing `the_powershell_form_hands_the_runner_every_part_verbatim`: `powershell_dir()`, `Rig`, the
  echo stub copied under `rig.tools()`, and `powershell_call`.
- Use the parts from the behavior list, and include no empty part, because call_runner drops empty arguments.
- Run it at HEAD and record the failing argv in the SUMMARY. Expected: doubled backslashes, and `a"b` merged with `c`.
- Then rewrite the comment in the existing test that says no part holds a backslash or a double quote, and also its
  instruction never to add such a row. Instead, point to the new test.
- Extend the module doc's PowerShell paragraph with one sentence for quick 261129-adq.

`call_runner.rs`:
- Add a private `fn windows_argument(part: &str) -> String`, implementing CommandLineToArgvW quoting that always
  wraps:
  - open with `"`;
  - count consecutive backslashes;
  - on a `"`, write 2n+1 backslashes and then the `"`;
  - on any other character, write the n backslashes and then the character;
  - at the end, write 2n backslashes and the closing `"`.
- Its doc comment says three things:
  - it follows `toWindowsArgument` (`src/backend/storeManagers/gog/windowsElevation.ts`) and libuv's quote_cmd_arg;
  - it always wraps, unlike either of those;
  - why: a part with no backslash and no `"` keeps the old word byte for byte, and so keeps the frame `redact_wrapped`
    matches.
- In `powershell_command`, replace the backslash-doubling map and the format-with-quotes step for arguments with
  `powershell_literal(&windows_argument(part))`. Leave the runner word exactly as it is.
- Rewrite `powershell_command`'s doc comment so it states:
  - each argument is Windows-quoted and then made a verbatim literal;
  - Start-Process joins `-ArgumentList` with spaces, so CommandLineToArgvW quoting is what makes each part arrive as one
    argument (measured 2026-11-29);
  - a part with no backslash and no double quote is byte for byte the TS word;
  - name the delta `powershell-windows-quoted-arguments`.
- Update the unit tests. `the_powershell_form_writes_each_word_as_a_verbatim_literal` now expects the part `C:\dir` to
  come out as `'"C:\dir"'`, with no doubling.
- Add these tests:
  - `each_argument_is_quoted_by_the_command_line_rules` (the table in the behavior list);
  - `a_part_with_no_backslash_or_double_quote_keeps_the_old_word`.
- Extend `a_hostile_password_never_reaches_the_credential_free_powershell_line` with passwords holding backslashes and
  double quotes, for example `q\z9\`, `k"j\"m` and `v\\"w`. Pick values none of whose 3-character windows occur
  elsewhere on the line, such as in the runner path `C:\r\x.exe`; 21p hit exactly this test artefact. Change a sample
  rather than the assertion.
- Do not edit `redact.rs`. Its matcher and tests must pass unchanged, and that is the evidence that the frame did not
  move.

`ps_oracle/mod.rs`:
- Add `pub fn recorded_inner_values(text: &str) -> Vec<String>`. It returns each recorded word's inner value, between
  `OPEN` and `CLOSE`, in order. Share the reading with `read_run` rather than duplicating the scan.
- Add one unit test for a single word and a `,`-joined run.
- Add a sentence to the module doc. The oracle keeps a recorded value byte for byte, which is correct only while no
  recorded word holds a backslash or a double quote. golden_runner pins that. Production arguments are Windows-quoted
  since `powershell-windows-quoted-arguments`.

`golden_runner.rs`:
- Add `"powershell-windows-quoted-arguments"` to the key list in `deltas_json_names_each_delta_with_a_reason`. Keep
  every existing key, including any a sibling added.
- Add a test `no_recorded_powershell_word_holds_a_backslash_or_a_double_quote`. It walks the same
  `golden/runner/expected` directories and the same four files as
  `the_powershell_delta_rewrites_the_recorded_wrapper`, reusing `all_strings`. For every string it collects
  `ps_oracle::recorded_inner_values`. It asserts that no value contains a backslash or a double quote, and that the
  word count equals a new pinned `const RECORDED_POWERSHELL_WORDS: usize`.
- The planning measurement for that count is 236 words in 55 strings. If the Rust count differs, find out why before
  pinning, and record the reason in the SUMMARY.
- The doc comment on the const says that a recorded word holding either character needs the oracle to learn the
  Windows quoting rule first.

`golden/runner/deltas.json`:
- Add the key `powershell-windows-quoted-arguments`. Its reason says, in the file's existing prose style:
  - this is not part of the port; cite this todo and quick 261129-adq;
  - the TS form and the `powershell-verbatim-literals` form wrapped each argument in double quotes with every backslash
    doubled, which is not CommandLineToArgvW quoting;
  - Start-Process joins `-ArgumentList` with spaces, so `C:\dir\x` reached the runner with doubled backslashes and `a"b`
    followed by `c` arrived as one argument (measured through the real powershell.exe, 2026-11-29);
  - the Rust runner now Windows-quotes each argument, always wrapped, inside the same verbatim literal;
  - a part with no backslash and no double quote is byte for byte the old word, so the redaction frame is unchanged;
  - no recorded runner word holds either character (pinned: 236 words), so the replay rewrites nothing;
  - the runner word is unchanged;
  - the one recorded redaction argument holding backslashes is the word the new quoting writes for that part, so the
    redaction replay is unaffected.
- Append one sentence to the existing `powershell-verbatim-literals` reason: its clause about keeping the doubled
  backslashes is superseded for arguments by `powershell-windows-quoted-arguments`.
- Edit no other key and no recorded fixture file.

If the new end-to-end test still fails after the change for a part holding `"`, do not remove the row. Capture the
stub's printed command line, which the test prints with `--nocapture`, and stop and report. It means powershell.exe's
own argv handling differs from what this plan assumes.
  </action>
  <verify>
    <automated>out=$(cd src-tauri && cargo test -p gamelib-launch --test windows_quoting -- --nocapture 2>&1); printf '%s\n' "$out" | grep -E '^test result:'; printf '%s\n' "$out" | grep -c 'SKIP'   # [HEAD: 3 passed; RED: the new test fails at HEAD with its argv recorded in the SUMMARY; EXPECT: `test result: ok. 4 passed`, then 0, so a skipped PowerShell or Node test cannot pass as green on this Windows host]</automated>
    <automated>cd src-tauri && cargo test -p gamelib-launch --lib runner:: 2>&1 | grep -E '^test result:'   # [HEAD: measured baseline (57 at 21p); EXPECT: ok, 0 failed, baseline + 2 or more (the two new quoting tests; the hostile-password test is extended, not added); redact.rs unchanged and green]</automated>
    <automated>cd src-tauri && cargo test -p gamelib-launch --test golden_runner --test golden_redaction 2>&1 | grep -E '^test result: ok\.' | grep -c .   # [EXPECT==2: golden_runner gains the guard test and ps_oracle's new unit test; golden_redaction unchanged. GUARD MUTATION: a backslash added to one recorded spawns.json word fails no_recorded_powershell_word_holds_a_backslash_or_a_double_quote]</automated>
    <automated>out=$(cd src-tauri && cargo test -p gamelib-launch 2>&1); printf '%s\n' "$out" | grep -cE '^test result: FAILED|^error'; printf '%s\n' "$out" | grep -c '^test result: ok'   # [EXPECT: 0, then above 20: the whole crate built and green on this Windows host. A compile error prints `error` and no `test result: ok`, so it cannot pass as 0 failures]</automated>
    <automated>grep -c '"powershell-windows-quoted-arguments"' src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json   # [HEAD=0 EXPECT==1]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets --message-format=short 2>&1 | grep -c warning   # [EXPECT==0 on the CI-pinned toolchain]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit 0. This is the formatter check: every .rs path reports `"ignored": false, "inferredParser": null` (no prettier parser, measured for call_runner.rs), and deltas.json is under prettier-ignored tests/fixtures/golden/** (`"ignored": true`, measured), so no prettier check is carried</automated>
  </verify>
  <done>Through the real powershell.exe, the runner receives backslashes and double quotes exactly (RED at HEAD, recorded). No recorded golden or redaction file is edited. The new delta is named and its rewrite count is pinned at zero by the guard. The whole crate, clippy and fmt are clean, and the task is committed.</done>
</task>

<task type="auto">
  <name>Task 3: Move both todos to completed with a Resolution, and file the Nile setup follow-up</name>
  <files>.planning/todos/pending/2026-11-29-powershell-literal-builders-do-not-double-smart-quotes.md, .planning/todos/completed/2026-11-29-powershell-literal-builders-do-not-double-smart-quotes.md, .planning/todos/pending/2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes.md, .planning/todos/completed/2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes.md, .planning/todos/pending/2026-11-29-nile-setup-hands-powershell-its-post-install-command-unquoted.md</files>
  <action>
Move both todos with `git mv` from `.planning/todos/pending/` to `.planning/todos/completed/`. Leave the frontmatter and
the Problem and Solution text as they are. Append a `## Resolution (2026-11-29)` section to each, in the shape of
`.planning/todos/completed/2026-11-27-powershell-argument-wrapper-expands-dollar-and-backtick.md`: "Closed by quick
261129-adq (commits ...)", then bullets.

Smart-quote todo. The bullets cover:
- the shared `src/backend/utils/powershellLiteral.ts`, and why it is shared (the no-cross-store-manager rule);
- the per-character jest cases;
- the two real-PowerShell round trips, with the RED observed at HEAD and the GREEN counts;
- that it was checked on this Windows host only. CI is ubuntu-only, so the win32 round trips are skipped there, and the
  pure cases run everywhere.

Runner-form todo. The bullets cover:
- `windows_argument`, and the always-wrap choice with its reason;
- the end-to-end test, with its RED argv at HEAD;
- the delta `powershell-windows-quoted-arguments` and the pinned `RECORDED_POWERSHELL_WORDS`;
- the redaction left unchanged, and why;
- that the windows-latest leg of `rust-test.yml` runs `windows_quoting.rs` on the next push and that run was not
  observed.

Do not run `git checkout --` on any file. A Husky post-checkout hook runs `pnpm i`. To revert a file, use
`git show HEAD:path > path`.

File one follow-up todo, found while planning this item:
`.planning/todos/pending/2026-11-29-nile-setup-hands-powershell-its-post-install-command-unquoted.md`.
- Frontmatter:
  - `created: 2026-11-29T12:00:00.000Z`;
  - a quoted `title:`;
  - `area: windows`;
  - `files:` listing `src/backend/storeManagers/nile/setup.ts:184-197 (runNileSetup Windows branch)`;
  - then `severity: minor`, `platform: any` and `ready: code`, bare, lowercase and in that order (the triage gate).
- Problem: on Windows, `runNileSetup` spawns powershell with `Start-Process -FilePath <action.Command>
  -ArgumentList <action.Args...>` as bare argv words. powershell.exe rebuilds its script from argv without quotes
  (measured 2026-11-20 and recorded in the windowsElevation.ts header). So a fuel.json Command or Arg holding a space
  splits, and `$`, `;`, a backtick or a parenthesis in one is read as PowerShell syntax. No failure has been reported,
  and the values are publisher-supplied.
- Solution: build the statement with literal-safe quoting. Use `toPowerShellLiteral` from
  `backend/utils/powershellLiteral` (quick 261129-adq). Move `toPowerShellPathLiteral` and `toWindowsArgument` beside
  it, because nile cannot import gog. Add a jest case on any OS and a win32 real-PowerShell round trip.

Then run `graphify update .`. It is AST-only and graphify-out/ is never committed. Commit the moves and the new todo.
  </action>
  <verify>
    <automated>test ! -e .planning/todos/pending/2026-11-29-powershell-literal-builders-do-not-double-smart-quotes.md && test ! -e .planning/todos/pending/2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes.md && grep -c '^## Resolution (2026-11-29)' .planning/todos/completed/2026-11-29-powershell-literal-builders-do-not-double-smart-quotes.md .planning/todos/completed/2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes.md   # [HEAD: both pending present, both completed missing; EXPECT: each completed file prints 1]</automated>
    <automated>grep -A2 '^severity: ' .planning/todos/pending/2026-11-29-nile-setup-hands-powershell-its-post-install-command-unquoted.md | tr '\n' ' ' | grep -cE '^severity: minor platform: any ready: code'   # [HEAD: file missing; EXPECT==1: the three triage keys, bare and in order]</automated>
    <automated>pnpm -s planning-gates 2>&1 | grep -c '^12/12 planning gates passed.$'   # [HEAD=1 EXPECT==1. GUARD MUTATION: dropping `ready:` from the new todo turns todo-frontmatter-gate.py red and this prints 0]</automated>
    <automated>out=$(git status --porcelain -- .planning/todos/pending/2026-11-29-powershell-literal-builders-do-not-double-smart-quotes.md .planning/todos/completed/2026-11-29-powershell-literal-builders-do-not-double-smart-quotes.md .planning/todos/pending/2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes.md .planning/todos/completed/2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes.md .planning/todos/pending/2026-11-29-nile-setup-hands-powershell-its-post-install-command-unquoted.md) && printf '%s' "$out" | grep -c .   # [EXPECT==0 after the commit: both sides of both moves and the new todo are committed]. All five paths are under prettier-ignored `.planning/` (`"ignored": true`), so no prettier check is carried</automated>
  </verify>
  <done>Both todos are in completed/ with Resolutions that cite commits and measured RED/GREEN. The Nile follow-up todo is filed with the triage keys, planning-gates is 12/12, and everything is committed.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| GOG metadata / install path -> elevated PowerShell statement | GOG-supplied versions, languages, product ids and user-chosen install paths become literals in a `-Verb RunAs` statement (windowsElevation.ts) |
| Windows user profile path -> PowerShell -FilePath | The Steam installer path under the user's profile is a literal in an elevated Start-Process (clientSetup.ts) |
| Runner arguments -> PowerShell -> runner command line | Paths, branch passwords and tokens in call_runner parts cross PowerShell and Start-Process to legendary, gogdl or nile |
| Runner command -> gamelib.log / per-game log | The credential-free line is uploadable, so the PowerShell-branch redaction must see the new quoting |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261129-adq-01 | Elevation of privilege | `toPowerShellLiteral` (both TS copies) -> elevated statement | high | mitigate | One shared builder doubles U+0027 and U+2018 to U+201B (Task 1). Proved by a jest case per character and a win32 real-PowerShell round trip whose U+2019 `; New-Item ...; #` payload must not create its marker. RED at HEAD is recorded |
| T-261129-adq-02 | Tampering | `powershell_command` argument quoting | medium | mitigate | `windows_argument` implements CommandLineToArgvW quoting, so a value holding `"` can no longer close its argument and add runner arguments (`a"b` + `c` stayed merged before). Proved by the end-to-end windows_quoting test through the real powershell.exe (Task 2) |
| T-261129-adq-03 | Information disclosure | `redact_wrapped` on the new quoting | high | mitigate | Always-wrap keeps the `'"<flag>"','"` opening and `"'` closing. `redact.rs` is not edited and its tests must pass unchanged, and the composed hostile-password test gains backslash and double-quote values with a no-fragment check (Task 2) |
| T-261129-adq-04 | Tampering | golden replay oracle (ps_oracle keeps recorded values verbatim) | low | mitigate | The guard test pins RECORDED_POWERSHELL_WORDS and asserts no recorded word holds `\` or `"`, so a future recording cannot pass against an oracle that does not know the Windows quoting rule |
| T-261129-adq-05 | Tampering | `runNileSetup` Windows branch (bare Start-Process words) | low | transfer | Out of this todo's scope, and the values are publisher-supplied and run anyway. Filed as `2026-11-29-nile-setup-hands-powershell-its-post-install-command-unquoted` (Task 3) |
| T-261129-adq-06 | Information disclosure | real-PowerShell round trips and the windows_quoting e2e | low | mitigate | jest spawns go through `createRealRunner()` (fresh fake HOME, disposed). Rust children run with the Rig's fake-profile variables plus `SystemRoot`/`windir` only. Marker and probe folders are removed after the test |
| T-261129-adq-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or added by this plan. No dependency manifest is in files_modified |
</threat_model>

<verification>
- Task 1's jest run on this win32 host shows 0 failed and at least 67 passed, with the round trips executed, not
  skipped. Its RED at HEAD is recorded in the SUMMARY.
- Task 2's windows_quoting run shows `ok. 4 passed` and 0 SKIP lines. Its RED at HEAD is recorded. The whole
  gamelib-launch crate is green, and clippy (1.99.1) and `cargo fmt --check` are clean.
- This plan changed no file under `golden/runner/expected/`, `golden/runner/cases.json`, `golden/redaction/` or
  `redact.rs`. Record HEAD before Task 1 as `START` (siblings adr/adt may have changed goldens before this plan runs,
  so do not diff against the planning HEAD). Then
  `git diff --stat "$START" -- src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/expected src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/cases.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction src-tauri/crates/gamelib-launch/src/runner/redact.rs`
  prints nothing.
- `pnpm -s planning-gates` prints `12/12 planning gates passed.`
- CI is ubuntu-only for jest, so the win32 round trips run on this machine only. The windows-latest leg of
  `rust-test.yml` runs windows_quoting.rs on the next push. Claim no CI result; nothing is pushed.
</verification>

<success_criteria>
- A typographic apostrophe in a GOG elevation value or the Steam installer path can no longer close a PowerShell
  literal. There is one TS builder, and both callers use it.
- Every argument on the Rust PowerShell runner branch reaches the runner exactly, backslashes and double quotes
  included, and recorded goldens and redaction are unchanged.
- Both todos are closed in `completed/` with measured Resolutions, and the Nile follow-up is filed.
</success_criteria>

<output>
Create `.planning/quick/261129-adq-fix-the-todo-at-planning-todos-pending-2026-11-29-powershell/261129-adq-SUMMARY.md`
when done. Include:
- the measured baselines;
- both RED outputs at HEAD;
- the GREEN counts;
- the pinned RECORDED_POWERSHELL_WORDS, and why it differs from 236 if it does;
- the two design choices (shared TS module, always-wrap) with their reasons;
- the follow-up todo filed.
</output>
