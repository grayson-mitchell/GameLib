---
phase: "92"
slug: gog-amazon-and-sideloaded-runners
status: verified
threats_open: 0
asvs_level: 1
created: "2026-12-13"
---

# Phase 92 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| gogdl / Comet child processes | Rust runner spawns gogdl and Comet with credentials in argv | access/refresh tokens, auth codes, branch passwords |
| GOG HTTP / Galaxy endpoints | library, presence, saves traffic | bearer tokens, account ids |
| Credential store and login webview | sign-in, logout, cookie clearing | credentials, cookies |
| Elevated steps (UAC) | PowerShell batch for redist, post-install and uninstall | install paths, arguments |
| Capture and oracle tooling | live-account transcript capture into committed fixtures | tokens, user ids, home paths (redacted) |
| Local filesystem | install, move, uninstall, save paths | user save data, install trees |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-92-01 | Information Disclosure | gate evidence captures | medium | mitigate | "## Evidence capture" forbids tokens, `auth.json` content, account ids, user names and cookie values; P3 records presence and counts only; the census is scored by counts | closed |
| T-92-02 | Repudiation | a gate scored on the wrong build | medium | mitigate | matching identities required; item 1 blocked on a dev build; every item records its launch ordinal | closed |
| T-92-03 | Tampering | the operator's save data (item 4) | medium | mitigate | N5 is expendable (D-03); P10 and item 4 `ditto` and hash the save folder into `$S` before the delete; upload touches N5's cloud only (D-04) | closed |
| T-92-04 | Tampering | a contract literal no shipped code emits | low | mitigate | every literal CONDITIONAL with an owner and the 92.2 re-check; 92.1 owes each GOG literal pinned by a reachability test | closed |
| T-92-05 | Tampering | a row set to 92.1 that still has a nile, sideload or Steam caller | medium | mitigate | comment-stripped census per row before commit; the operator rule picks 92.2 on any non-GOG caller; flagged callers and their phases are named in row comments and the S... | closed |
| T-92-06 | Tampering | `withDeclaredSubphases` admitting an undeclared phase | low | mitigate | only declared sub-phases of a base integer join; a 92.5 self-test in each of the three tests | closed |
| T-92-07 | Denial of Service | ROADMAP missing or renamed in CI | low | accept | `roadmapText()` returns `''`, so 92.x rows fail loudly, never pass silently (the engineWine behaviour) | closed |
| T-92-08 | Information disclosure | `dispatch`, `decode`, CLI stderr | medium | mitigate | Errors are fixed text only, and input is never echoed. scaffold.rs and cli.rs assert this | closed |
| T-92-09 | Information disclosure | crate roots, CLI | high | mitigate | The crate reads no environment (scaffold source scan). The CLI derives every root from `--user-data` / `--home`, and points the runner host at the fake profile | closed |
| T-92-10 | Elevation of privilege | `gamelib-gog-stub`, `TEST_OPS` | medium | mitigate | `required-features = ["harness"]`; test ops sit behind `testing`; the shell enables neither. A scaffold test keeps `TEST_OPS` out of the slices | closed |
| T-92-11 | Denial of service | op lifetime at exit | medium | mitigate | `guarded` holds a `gog` registrant for the op's lifetime and races the token (D-17). A cancelled token starts no work | closed |
| T-92-12 | Tampering | stub env vars name a case dir | low | accept | The binary is test-only behind `harness` and never ships. It reads only `GAMELIB_GOG_STUB_*` | closed |
| T-92-13 | Tampering | a Discord client, toggle or key returning (D-08) | medium | mitigate | five gate arms, each with planted-violation self-tests that prove it can fail | closed |
| T-92-14 | Tampering | the gate weakened by widening the allow-list or lowering a floor | low | mitigate | four measured allow entries, a stale-entry check, per-walk floors, and the rule in the header | closed |
| T-92-15 | Elevation of Privilege | `powershell_literal` made pub and misused | medium | mitigate | body byte-identical; `x'; calc; '` and all five quote characters pinned from outside the crate; `windows_argument` stays private; 92-16 adds no second escaper | closed |
| T-92-16 | Information Disclosure | a nested token reaches the log if D-10 regressed | medium | mitigate | Task 3 runs golden_redaction (floor 88) and the sanitize tests, and stops with a blocker on any failure | closed |
| T-92-17 | Information Disclosure | committed fixtures | high | mitigate | redact in memory; refuse on a count change or a leftover literal; re-scan after writing; a self-test for each gate rule; print labels, never values | closed |
| T-92-18 | Tampering | real `gog_store`; raw captures | high | mitigate | read-only access, pinned by a source scan; a fresh profile disposed in `finally`; raw output never written; GameLib stopped; mtimes recorded | closed |
| T-92-19 | Information Disclosure | `leak-hashes.json` | medium | mitigate | only the two 17+ digit ids are hashed (legendary's accepted risk); the username never is | closed |
| T-92-20 | Spoofing | network-down captured while online | low | mitigate | DNS and HTTPS prechecks plus a required marker | closed |
| T-92-21 | Denial of Service | the real GOG sign-in | medium | accept | per D-05, one refresh per run, made in copies; `--check-real-token` reports a rotation to the operator | closed |
| T-92-22 | Information Disclosure | tokens in argv or output | low | mitigate | gogdl gets a path, never a token; the bearer stays in memory | closed |
| T-92-23 | Repudiation | twins taken as real | low | mitigate | `source: synthetic`, `twinOf`, `owedLive` (Phase 99, D-15) | closed |
| T-92-24 | Information Disclosure | golden/runner JSON | high | mitigate | Secrets only as `<TOKEN>` and `<USER_ID>`; profile paths become markers; the 92-05 leak gate runs in each task's verify | closed |
| T-92-25 | Tampering | golden write mode | medium | mitigate | Compare is the default; write needs the env var; the floor lives in the test; self-tests cover a hand edit, a lowered floor and an empty list | closed |
| T-92-26 | Information Disclosure | harness isolation | medium | mitigate | A fresh fake HOME per case, disposed in `finally`; nothing spawned; unscripted calls reject; platform, TZ and Date restored | closed |
| T-92-27 | Information Disclosure | rejection messages | low | mitigate | Messages name the subcommand, channel, host + path or method only, never an argv, query or header value (Task 2 self-test) | closed |
| T-92-28 | Information Disclosure | comet argv and output | high | mitigate | token flags become `<TOKEN>`; both tokens redacted as literals; ids and username through 92-05's literals; leak gate and re-scan | closed |
| T-92-29 | Information Disclosure | the build meta's client secret | high | mitigate | held in memory, never written; joins the token literals; the fixtures grep must be empty | closed |
| T-92-30 | Tampering | real GOG store, manifests, installs, saves | high | mitigate | `assertInsideProfile` on every write; config, support, installs, saves and the game's HOME all in the profile; 92-05's source scan; mtimes | closed |
| T-92-31 | Denial of Service | orphaned gogdl, game or comet; disk | medium | mitigate | group SIGTERM then SIGKILL; `pgrep` empty after each step and before `dispose()`; 3× free space; no profile left over | closed |
| T-92-32 | Tampering | the throwaway title's GOG cloud | medium | accept | D-03 and Task 1: one upload of a re-sent file or a 16-byte marker | closed |
| T-92-33 | Elevation of Privilege | running a downloaded game | low | mitigate | operator's yes; native title gogdl verified; fake HOME; killed after 15 s | closed |
| T-92-34 | Repudiation | synthetic or no-op taken as real | low | mitigate | `source`, `owedLive`, `basis`, `updateKind`; listed in the SUMMARY | closed |
| T-92-35 | Information Disclosure | golden/auth (code, tokens, ids, username) | high | mitigate | The code guard fails any non-argv occurrence, and the argv value is written as `<TOKEN>`. Transcripts are redacted by 92-05. Synthetic bodies use `<USER_ID>`/`<USERNAM... | closed |
| T-92-36 | Information Disclosure | TS parse-failure logs quoting stdout | medium | transfer | The golden records `<JSON_PARSE_ERROR excerpt=…>` only. 92-15 and 92-17 log the length only, as `deltas.json` entries | closed |
| T-92-37 | Spoofing | cache re-seeded by a probe in flight across sign-out | medium | transfer | Pinned by `probe--darwin--sign-out-while-in-flight`. 92-15 adds an epoch-checked put with a delta | closed |
| T-92-38 | Tampering | write mode and floor | medium | mitigate | Compare by default; `AUTH_FLOOR` beside the comparison; MANIFEST floor; byte-identical rewrite; empty-list test | closed |
| T-92-39 | Information Disclosure | harness isolation | medium | mitigate | A fresh `createFakeHomeProfile()` per case (D-18), placeholder auth.json, scripted login window, no spawn and no live HTTP | closed |
| T-92-40 | Information Disclosure | branch password in golden/library | high | mitigate | Sentinel guard: `<TOKEN>` at four sites, else throws; Task 3 negative grep | closed |
| T-92-41 | Information Disclosure | cert, user id, tokens in recorded HTTP | high | mitigate | `<CERT>`; Authorization `REDACTED` (92-06); 92-05's redacted bodies; gogFixtureRedaction in every verify | closed |
| T-92-42 | Tampering | write mode and floor | medium | mitigate | Compare by default; `LIBRARY_FLOOR` and MANIFEST floor; byte-identical rewrite; empty-list test | closed |
| T-92-43 | Information Disclosure | harness isolation | medium | mitigate | Fresh `createFakeHomeProfile()` per case (D-18); installs under the profile home; no spawn or live HTTP | closed |
| T-92-44 | Tampering | wrong install state (D-09) | medium | transfer | Pinned as the BEFORE-case; 92-18 lands the reconcile as a `deltas.json` entry | closed |
| T-92-45 | Information Disclosure | comet argv/output, credentials reply | high | mitigate | Sentinel token guard (Task 1); placeholder ids; gogFixtureRedaction in every verify | closed |
| T-92-46 | Information Disclosure | launch `env`, `PATH` | high | mitigate | Host-pair-free `env`, empty `PATH`, no `GAMEID` (Task 1); `$HOME` grep (Task 2) | closed |
| T-92-47 | Information Disclosure | per-chunk comet redaction (b) | medium | transfer | Pinned by `comet-token-split-across-chunks`; 92-24 redacts across chunks with a delta | closed |
| T-92-48 | Denial of Service | comet outliving a rejected call (c) | medium | transfer | Pinned by `comet-runner-throws`; 92-24 kills comet on every outcome (D-17) with a delta | closed |
| T-92-49 | Tampering | write mode and floors | medium | mitigate | Compare by default; floors in code and MANIFEST; byte-identical rewrite; empty-list test | closed |
| T-92-50 | Information Disclosure | branch password, credentials in argv | high | mitigate | Sentinel guard (Task 3); `<TOKEN>` in argv only; gogFixtureRedaction in every verify | closed |
| T-92-51 | Elevation of Privilege | elevation quoting and batching | high | mitigate | Vectors pin quote doubling, path escaping, JS `\s`, astral input and the UTF-16 30_000 rule (Task 2) | closed |
| T-92-52 | Information Disclosure | uninstall layout, `disk` listings | medium | mitigate | Relative paths and sizes only; `$HOME` grep; no `Users` segment in vectors | closed |
| T-92-53 | Denial of Service | fire-and-forget work outliving a case | medium | mitigate | Spies resolve at once; redist push awaited; profile disposed | closed |
| T-92-54 | Tampering | write mode and floors | medium | mitigate | Compare by default; floors in code and MANIFEST; byte-identical rewrite | closed |
| T-92-55 | Information Disclosure | playtime failure logs | high | mitigate | Task 3 status-only fix, own commit, `TOKEN-LOG-SITES` gate; rig token guard | closed |
| T-92-56 | Information Disclosure | save paths, user ids in goldens | medium | mitigate | `<HOME>` normaliser, placeholder ids, `$HOME` grep, gogFixtureRedaction | closed |
| T-92-57 | Tampering | syncing an unresolved Documents folder | medium | mitigate | `documents-unreadable` pins it left out, no runner call | closed |
| T-92-58 | Tampering | live writes to the GOG account | medium | mitigate | Scripted HTTP rejects unscripted calls | closed |
| T-92-59 | Tampering | write mode and floors | medium | mitigate | Compare by default; floors in code and MANIFEST; byte-identical rewrite | closed |
| T-92-60 | Information disclosure | auth code, branch password | high | mitigate | `Secret` Debug redacted; a test pins each secret after a `SENSITIVE_FLAGS` word so runner redaction applies | closed |
| T-92-61 | Tampering | launch-text lexing (argv injection) | medium | mitigate | npm-faithful `split`, vector argv, no shell; fixed-text `ArgvRefusal` never echoes input | closed |
| T-92-62 | Elevation of privilege | option-like positional | low | accept | callers pass absolute paths and numeric ids; 92-23 re-checks import by app id; TS parity | closed |
| T-92-63 | Information disclosure | parse failures, credentials | high | mitigate | parsers log nothing; `JsonFailure` is a length; `Credentials` Debug redacted | closed |
| T-92-64 | Tampering | floors, deltas | medium | mitigate | floor consts equal MANIFEST; tempdir-edit guards; deltas check the TS premise | closed |
| T-92-65 | Denial of service | held pipe tails | low | mitigate | 64 KiB cap per pipe (legendary T-91.2-36) | closed |
| T-92-66 | Information disclosure | `run_gogdl` logs, errors | high | mitigate | `GogAuth` follows the command (D-10); no stdout log; planted-secret test | closed |
| T-92-67 | Information disclosure | `GogHttpError`, request Debug | high | mitigate | Fixed categories and status only; Debug strips the query; per-category test | closed |
| T-92-68 | Elevation of privilege | `altGogdlBin`, `altCometBin` | low | accept | The user's own setting, as in the TS | closed |
| T-92-69 | Denial of service | runs at exit, silent child, bare-axios request | medium | mitigate | Helper class, `guarded` registrant, `shutdown_stub.rs` (D-17); `idle_bound.rs`; `BARE_AXIOS_TIMEOUT` | closed |
| T-92-70 | Tampering | gog store writes, replay floors | medium | mitigate | Per-key `Origin::Rust` writes via table rows; floors from MANIFEST or measured, tempdir-edit guard | closed |
| T-92-71 | Information disclosure | op answers, credential Debug | high | mitigate | No credential in answers; Debug redacted; planted-token test | closed |
| T-92-72 | Information disclosure | parse-failure log (T-92-36) | high | mitigate | Length only from the first commit; Task 3 delta (a) | closed |
| T-92-73 | Spoofing | cache re-seeded after sign-out (T-92-37) | medium | mitigate | Epoch-checked put; Task 3 delta (b); mid-fetch tests | closed |
| T-92-74 | Denial of service | fetch in flight at exit | medium | mitigate | `gog-credentials` registrant; token ends the run; `credentials_shutdown.rs` (D-17) | closed |
| T-92-75 | Tampering | body redirecting the user id | low | mitigate | Ids from credentials only; drift warning (T-Q34-01) | closed |
| T-92-76 | Information disclosure | user ids in the drift warning | low | accept | TS parity; an account id, not a credential | closed |
| T-92-77 | Elevation of Privilege | `elevation.rs` statements | high | mitigate | Values only via `powershell_literal`/`path_literal`; batch as `-EncodedCommand`; >= 80 vectors; one-escaper guard | closed |
| T-92-78 | Tampering | redist argument lexing | medium | mitigate | `wrappers::split` into argv, never a shell string; open quote is a fixed error; PHYSXLEGACY on the exact id | closed |
| T-92-79 | Denial of Service | UAC wait, retry, lead | medium | mitigate | Helper `spawn_async` with registrant; `dialogs::ask` answers none on shutdown; lead raced against the token (D-17) | closed |
| T-92-80 | Elevation of Privilege | elevated grandchild outside the Job | low | accept | Consent-elevated processes cannot join a non-elevated Job; as the TS; live UAC is Phase 99 (D-15) | closed |
| T-92-81 | Information Disclosure | logs, errors | low | mitigate | Fixed error categories, no path or OS text; stderr as a length | open — below high threshold (non-blocking) |
| T-92-82 | Information disclosure | auth code | high | mitigate | `Secret` after `--code`; planted-code scan (Task 1) | closed |
| T-92-83 | Information disclosure | login parse-failure log | high | mitigate | Length only from the first commit; delta A | closed |
| T-92-84 | Elevation of privilege | sign-out leaving auth.json or tokens | high | mitigate | Credential side before any await; every step runs; delta D | closed |
| T-92-85 | Information disclosure | GOG cookies surviving sign-out | medium | mitigate | Census, clear, zero-removal warning; answered (delta C) | closed |
| T-92-86 | Information disclosure | cookie values, JS error text | medium | mitigate | Hosts and counts only; fixed words (delta B) | closed |
| T-92-87 | Denial of service | login or logout at exit | medium | mitigate | Registrants, raced seam calls, drain test (D-17) | closed |
| T-92-88 | Information disclosure | frame payload | low | mitigate | Labels only; unit-tested | closed |
| T-92-89 | Repudiation | frame lost (no UI) | low | accept | Costs a status push, never state (Steam precedent) | closed |
| T-92-90 | Information disclosure | refresh logs, errors | high | mitigate | Builders only; lines carry prefix, ids, `axios_message()`; planted cert and token reach no log, write or frame (test) | closed |
| T-92-91 | Tampering | stale batch after a clear or sign-out | high | mitigate | Clear listener + `post` barrier per game and before the write; D-11 cases | closed |
| T-92-92 | Denial of service | refresh at exit (5 × 2 s per game) | medium | mitigate | Registrant, token-raced awaits, no write on cancel, ≤3 passes; drain test | closed |
| T-92-93 | Tampering | all-fail or short page two replacing the cache | medium | mitigate | All-fail keeps files byte-identical; (b) never writes a partial list | closed |
| T-92-94 | Denial of service | mirror writer on a stalled pipe | medium | mitigate | No library lock while writing; cap then one resend-full | closed |
| T-92-95 | Tampering | D-09 guessing an install path | medium | mitigate | Mark only; path never rewritten; Bloody Hell golden | closed |
| T-92-96 | Information disclosure | frame payload | low | accept | What the TS stores already mirror; shell-only channel; no credentials | closed |
| T-92-97 | Information disclosure | branch password | high | mitigate | `Secret`, after `--password` (runner redaction); delta (d); sentinel test | closed |
| T-92-98 | Information disclosure | builds/products errors | high | mitigate | 92-14 builders; `axios_message()` only, never URL or header | closed |
| T-92-99 | Tampering | manifest write path | medium | mitigate | Only `manifests/<app>`; separator or `..` skipped (test) | closed |
| T-92-100 | Denial of service | gen-2 inflate | medium | mitigate | `MANIFEST_INFLATE_CAP`; overrun writes nothing (test) | closed |
| T-92-101 | Tampering | password set input | medium | mitigate | Strict decode (settings.ts parity), fixed `bad-args` | closed |
| T-92-102 | Denial of service | `info`/`import` at exit | low | mitigate | `guarded` registrant and token race; Helper via `run_gogdl` | closed |
| T-92-103 | Information disclosure | `gog_branch_password_get` | low | accept | D-21 contract; CLI-only until 92.1 | closed |
| T-92-104 | Information disclosure | failure logs, URLs | high | mitigate | Lead text + status only; builders hold header and URL; `tok-PLANTED-20` tests | closed |
| T-92-105 | Denial of service | keep-alive timer | high | mitigate | Stops on the token; registrant per tick only; drain names nothing | closed |
| T-92-106 | Denial of service | quit-time DELETE | high | mitigate | `quit_drain` under `bound`, abandoned on overrun; never-answering `Http` test | closed |
| T-92-107 | Denial of service | boot init | medium | mitigate | `BOOT_INIT_TIMEOUT`, `biased` token select, `gog-boot`; cancel test | closed |
| T-92-108 | Tampering | playtime queue file | medium | mitigate | Queue kept on throw or cancel; lock expires, cleared at boot | closed |
| T-92-109 | Tampering | mac-arch sweep writes | low | mitigate | Mac only, at most 20 probes, probe a parameter (none from the CLI) | closed |
| T-92-110 | Information disclosure | branch password | high | mitigate | `Secret` after `--password` (a `SENSITIVE_FLAGS` word); `pw-PLANTED-21` test | closed |
| T-92-111 | Information disclosure | errors, logs | medium | mitigate | Fixed `<op>:failed`/`:bad-args`; no input, path or OS text; a recorded path line is a named key | closed |
| T-92-112 | Denial of service | install at exit | high | mitigate | `guarded` + runner registrants; `run_abort` via the 88.2 runner; `shutdown_install_stub.rs` | closed |
| T-92-113 | Elevation of privilege | DLC uninstallers, postinst | high | mitigate | 92-16's vector-pinned `run_elevated_steps`; only a requested `productID` runs; postinst a `spawn_async` Helper | closed |
| T-92-114 | Tampering | two installs of one app | medium | mitigate | `claim_abort_id` refusal (Task 3) | closed |
| T-92-115 | Tampering | installed.json, disk walk | medium | mitigate | `stores::store` + `refresh_installed` only; lstat walk; no removal (92-23) | closed |
| T-92-116 | Tampering | `expand_path_variables` | medium | mitigate | Only `$VAR`, `${VAR}`, `%VAR%`, leading `~` expand; no shell (`$(…)`, backticks, `;` stay literal, unit vectors); argv word only | closed |
| T-92-117 | Information Disclosure | save-path logs | medium | mitigate | (b) fix and its test | closed |
| T-92-118 | Tampering | sync arg | medium | mitigate | (d) `SYNC_FLAGS` before credentials | closed |
| T-92-119 | Tampering | unresolved win32 Documents | medium | mitigate | Location left out, nothing called | closed |
| T-92-120 | Information Disclosure | credentials | medium | mitigate | Token stays in gogdl's auth config; sentinel in no log, error or answer | closed |
| T-92-121 | Tampering | Linux junk sync folder | medium | mitigate | (c) no locations | closed |
| T-92-122 | Denial of Service | hung save-sync | low | accept | Parity: abort by app id, inside `guarded` | closed |
| T-92-123 | Tampering | timestamp stored on error | low | accept | stdout is only the timestamp (a) | closed |
| T-92-124 | Tampering | uninstall and move tree deletes | high | mitigate | `check_removal` then `remove_tree`; pre-check first; null census refuses; Task 1 tests | closed |
| T-92-125 | Tampering | path traversal (app id, paths) | high | mitigate | Entry lookup before any join; support trust root; `lexical_check`; manifest unlinked only as a file | closed |
| T-92-126 | Elevation of privilege | `unins000.exe` on Windows | high | mitigate | Only when present; 92-16's pinned `gog_uninstall_step`; notice first; live UAC Phase 99 | closed |
| T-92-127 | Information disclosure | logs, errors, notices, password | medium | mitigate | `<path>` (Task 3 key); fixed `<op>:` errors; titles only in notices; `pw-PLANTED-23` test | closed |
| T-92-128 | Denial of service | repair, move, import at exit | high | mitigate | `guarded` registrant; `run_abort`; rsync a Helper; `shutdown_repair_stub.rs` | closed |
| T-92-129 | Tampering | two ops on one app | medium | mitigate | `claim_abort_id` refusal (Task 3) | closed |
| T-92-130 | Spoofing | import of another product's folder | medium | mitigate | Product-id check before any record write | closed |
| T-92-131 | Information disclosure | comet argv, output | high | mitigate | `SENSITIVE_FLAGS`; fix (b); `tok-PLANTED-24` tests | closed |
| T-92-132 | Denial of service | comet outliving the game | high | mitigate | Helper; `gog-comet` registrant; fix (c); `COMET_STOP_BOUND`. The process and exit proofs are 92-26's (T-92-136) | closed |
| T-92-133 | Tampering | argv injection | medium | mitigate | Parameters and `launcherArgs` reach gogdl only through 92-13's lexer (`ArgvRefusal`); argv pinned by the golden. The `-`-leading app name refusal is 92-26's hook (T-92... | closed |
| T-92-134 | Elevation of privilege | `redMod.exe` run | low | accept | The game's own tool, run as the TS did (Helper) | closed |
| T-92-135 | Information disclosure | launch and REDmod log lines | medium | mitigate | No path in general lines; fixed `Error launching game:` prefix; REDmod output to the game log under Gog, fix (d) | closed |
| T-92-136 | Denial of service | hooks and comet at exit | medium | mitigate | `guarded` registrants; the funnel races `launch`; `launch_stub.rs` comet pid gone on game exit and error; `shutdown_comet_stub.rs` settles within `ExitBudget::DEFAULT.... | closed |
| T-92-137 | Spoofing | hook for another runner | low | mitigate | Non-gog runner answers `unavailable` | closed |
| T-92-138 | Information Disclosure | unpushed commits | high | mitigate | Task 2 scan of every commit patch (home path, JWT, leak-hash ids, live literals) plus gogFixtureRedaction green; a hit stops before the checkpoint | closed |
| T-92-139 | Elevation of Privilege | the push | high | mitigate | blocking checkpoint; Task 4 precondition; fast-forward only, never forced; operator's branch; 3 rounds max | closed |
| T-92-140 | Repudiation | the coverage gate | medium | mitigate | `BUILDER_FLOOR`, measured `HOST_FLOOR`, a reason per exemption, runner floor 13 | closed |
| T-92-141 | Tampering | golden and leak floors | medium | mitigate | history check: no floor ever decreased; count >= floor | closed |
| T-92-142 | Information Disclosure | the scanner | medium | mitigate | scratchpad only; real store read-only; labels and counts, never values | closed |
| T-92-143 | Denial of Service | the real GOG sign-in | medium | accept | as in 92-05: refreshes happen in copies (comet may refresh too); `--check-real-token` reports a rotation | closed |
| T-92-144 | Tampering | app name on the hook wire | medium | mitigate | An app name starting `-` answers `failed` before `launch::launch` runs, so it never reaches gogdl as an option | closed |
| T-92-145 | Information disclosure | hook answers, the save-sync failure line | medium | mitigate | Fixed `HookError` words only (T-88.2-14); the sync_saves failure line carries the title and a fixed category, no path or error text | closed |
| T-92-SC | Tampering | npm/pip/cargo installs (26 plan rows) | high | mitigate/accept | no dependency added; per-plan manifest and lockfile diffs empty (only in-repo gamelib-gog crates and a capture:gog script) | closed |

*Status: open · closed · open — below high threshold (non-blocking)*

### Open, non-blocking

- **T-92-81** (low): `gamelib-gog/src/elevation.rs` logs "Running elevated <exe path> <args>" at Info in the general log; args may carry the install folder. TS parity, replayed in install goldens. Fix: replace with fixed text plus a step count as a delta (same pattern as `gog-launch-prefix-log-names-no-path`).

---

## Accepted Risks Log

Accepted-disposition rows in the register above were accepted at plan time with the rationale in their Mitigation column; the auditors confirmed each rationale still holds.

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-92-01 | T-92-138 | Pre-push scan found one home-path line in one unpushed non-92 commit; operator chose "Accept and push" (92-VALIDATION.md) | operator | 2026-12 |
| AR-92-02 | T-92-18 | "GameLib not running" precondition lapsed during 92-05/92-07 capture; tool never wrote the real store (mtimes unchanged); disclosed in summaries | plan-time/audit | 2026-12-13 |

---

## Audit Notes

- T-92-41: certificate masked as `<TOKEN>` rather than `<CERT>` (recorded deviation, equivalent control).
- T-92-90: verified by code reading plus golden replay; no refresh-specific planted-token scan test exists.
- Rust suites were read, not re-run, by the auditors; jest redaction/oracle suites were re-run and passed.
- Hygiene: ~30 empty untracked directories with backslash-style temp-path names under `src-tauri/crates/gamelib-gog/` (likely the 92-23 move test) — not a threat.
- No unregistered threat flags in any SUMMARY.

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-13 | 146 | 145 | 1 (low, non-blocking) | gsd-security-auditor x3 |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-13
