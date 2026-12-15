---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 05
subsystem: testing
tags: [capture-tool, redaction, gogdl, fixtures, leak-gate, transcripts, replay, twins]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-03 (the gamelib-gog crate: testing.rs loaders, the gamelib-gog-stub harness binary, the gamelib-testutil and tempfile dev-dependencies)"
provides:
  - "pnpm capture:gog (--list, --case, --read-only, --synthetic-network-down, --check-real-token): the D-05 real-profile capture arm"
  - "meta/gogRedact.ts: redactChunks, redactArgv, parserMatchCounts, leftoverLiterals, twinFor, redactExchange"
  - "tests/fixtures/transcripts/: 10 real gogdl cases with 20 synthetic win32/linux twins, plus MANIFEST.json and leak-hashes.json"
  - "tests/fixtures/recorded/real/library-refresh/: the galaxy-library and two gamesdb GETs in Replay format"
  - "gogFixtureRedaction.test.ts: the permanent leak gate over the whole gamelib-gog fixtures tree, with a floor"
  - "captures.rs: every transcript replayed through gamelib-gog-stub, twin labelling checks, Replay load and replay"
affects: [92-07, 92-13, 92-14, 92-25, 92.1, 92.2]

actuals:
  tokens: 61000   # chars/4 over the three task commits' diff (245446 chars), fixtures included
  tasks: 3
  # MEASURED: the three task commits b1f98227d4, 78c2a16718, 269a6b0b2b. `git rev-list --count
  # plan_head_before..HEAD` reads 16 because other sessions (91 UAT, 91.2, quick 261212-9us, 92-06) committed on
  # main in between; the commits that are this plan's are those three.
  commits: 3
plan_head_before: dad12c8c1e739b5c273d4124f9324643963533c4
plan_head_after: 269a6b0b2be93b11ad0edcdc89fc38b88033c52d

tech-stack:
  added: []
  patterns:
    - "Capture from a populated real profile through a fresh createFakeHomeProfile() per case; redact in memory; refuse on a parser-count change or a leftover literal; re-scan the tree after the write"
    - "A source scan pins that every use of the real store path is a read or the cpSync source"
    - "Leak gate: one rule per finding, a planted violation and a clean twin per rule, and a files floor"

key-files:
  created:
    - meta/gogRedact.ts
    - meta/captureGogTranscripts.ts
    - meta/__tests__/gogRedact.test.ts
    - src/backend/__tests__/gogFixtureRedaction.test.ts
    - src-tauri/crates/gamelib-gog/tests/captures.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/leak-hashes.json
    - src-tauri/crates/gamelib-gog/tests/fixtures/transcripts/
    - src-tauri/crates/gamelib-gog/tests/fixtures/recorded/real/library-refresh/
  modified:
    - package.json
    - knip.jsonc
    - .prettierignore

key-decisions:
  - "The library `certificate` field and the `X-GOG-Library-Cert` header are masked as <TOKEN> and the gate has a rule for the field: the certificate is a per-user licence credential"
  - "The replay check is proved able to fail by comparing a one-byte-changed tempdir copy with the committed original, so no hash and no Cargo.toml change is needed"
  - "Floors equal the measured tree: 30 transcripts, 20 twins, 1 recorded case, 101 fixture files (the last includes 92-06's 34 golden/runner files)"

requirements-completed: [STO-02]

duration: ~3h
completed: 2026-12-12
---

# Phase 92 Plan 05: D-05 read-only gogdl capture arm Summary

**Real gogdl transcripts and library GETs are captured from scratch copies of the operator's GOG profile, redacted in memory, twinned for win32 and linux, leak-gated over the whole fixtures tree and replayed through the stub.**

## Performance

- **Tasks:** 3 (1 tracer, 1 tdd auto, 1 human-action checkpoint)
- **Commits:** 3 (`b1f98227d4`, `78c2a16718`, `269a6b0b2b`)

## Accomplishments

- **Tracer (Task 1).** `gogdl --version` goes capture, redaction, committed fixture, leak gate, stub replay. `.prettierignore` gained `src-tauri/crates/gamelib-gog/tests/fixtures`, which covers 92-06's `golden/`.
- **Redaction.** `meta/gogRedact.ts` replaces user id, galaxy id, user name, emails, token, session and certificate values, JWT runs, the values of `--code`, `--password`, `--access-token`, `--refresh-token` and `--token` (spaced, joined, percent-encoded, and as a `code`/`token` query parameter), and the home, user, scratch and repo roots. `parserMatchCounts` covers the five `games.ts` regexes, `PROGRESS_RE`, the `Failed to refresh credentials` marker and a bare `null` line; the regex sources are compared with the TypeScript text, and the marker is pinned to `classify.ts`.
- **Capture tool.** Each case runs in a fresh `createFakeHomeProfile()`, `cpSync`s only `auth.json`, only reads `config.json` and `installed.json`, and disposes the profile in `finally`. A source scan in `gogRedact.test.ts` pins that the real-store path only feeds reads and the `cpSync` source. Output names labels only.
- **Twins (D-15).** Every real case has `<id>--win32` and `<id>--linux` made by `twinFor`, labelled `source: synthetic` with `twinOf`, `platform` and `owedLive`. A twin is refused if its parser counts differ.
- **Library GETs.** `recorded/real/library-refresh/` holds the galaxy-library GET (all pages merged, trimmed to the two picked ids, no `next_page_token`, 2 of 12 kept) and one gamesdb GET per picked id, GET only, through `redactExchange`. It loads in `Replay::from_case`, every request replays and every exchange is consumed.
- **Gate.** `gogFixtureRedaction.test.ts` (no gog import) has 16 `self-test:` cases, a planted violation and a clean twin per rule, `FILES_FLOOR` 101, and an optional literal scan from `GAMELIB_GOG_LEAK_*`. It passed with the operator's real user name and ids supplied, and a grep for the account and OS user names over the tree finds nothing.
- **Replay tests.** `captures.rs` replays all 30 transcripts through `gamelib-gog-stub` via `call_runner` (`RunnerName::Gog`, Helper) under a `FakeHome`: per-pipe text equals the joined chunks, exit equals `meta.exit.code`, the MANIFEST equals `TRANSCRIPT_FLOOR`, and a one-byte-changed copy of `version` is rejected. It prints `transcripts compared 30 floor 30`, `twins compared 20 floor 20` and `recorded compared 1 floor 1`.
- **Network-down (Task 3).** The operator ran `pnpm capture:gog -- --case auth-network-down` with the network off. The tool's DNS and HTTPS prechecks passed, and the run printed the marker twice (`stderr.refreshFailure` 2) and `null` on stdout, exit 0. It is a real case with real-derived twins.

## Cases

| id | source | exit |
| -- | ------ | ---- |
| `version` | real | 0 |
| `auth-refresh` | real | 0 |
| `auth-cached` | real | 0 |
| `info-1769415595-osx` | real | 0 |
| `info-1542190742-windows` | real | 0 |
| `info-unknown-app` | real | 1 |
| `import-scratch-copy` | real | 0 |
| `import-empty-folder` | real | 1 |
| `auth-expired` | real | 0 |
| `auth-network-down` | real | 0 |

Each has `--win32` and `--linux` twins (synthetic, owed live on that OS in Phase 99). `recorded/real/library-refresh` is real, three GET exchanges. `info-unknown-app` and `import-empty-folder` exit 1 as real gogdl does (the second is a Python traceback).

## Real store untouched

The tool prints `real store mtimes unchanged: yes` for every run (the `version` tracer, `--read-only`, `--check-real-token`, the network-down capture). It only reads the real `gog_store`; the sole use that is not a read is the `cpSync` source.

Caveat for the record: GameLib.app (started 06:58 on 2026-12-12) was running during the `--read-only` and `--check-real-token` runs, against the plan's "GameLib not running". The real `auth.json` mtime is 1797011902, later than this session's first baseline (1796977422); that change is the app's own boot-time refresh, which happened before the tool's first before-snapshot of that run. `config.json`, `installed.json` and the backups are unchanged.

## Token check

`pnpm capture:gog -- --check-real-token` printed `real token: survived`: a forced refresh on a fresh copy of the real `auth.json`, run after `--read-only` had already refreshed once from it, still succeeded. GameLib is not expected to ask for a GOG sign-in.

## Deviations from Plan

**1. [Rule 2 - secret hygiene] Library certificate masked.** The galaxy-library `certificate` field and the `X-GOG-Library-Cert` request header are masked as `<TOKEN>`, and the gate rule `token field` covers `certificate`. The plan named only tokens; the certificate is a per-user licence credential. Replay stays consistent because Rust sends the header from the redacted body.
- **Files:** `meta/gogRedact.ts`, `gogFixtureRedaction.test.ts`. **Commit:** `78c2a16718`.

**2. [Rule 3 - blocking] Replay-check mutation guard without a hash.** The plan's "one changed byte must be rejected" has no independent reference inside a copied case. The copy is replayed and compared with the committed original, which fails on the changed byte and keeps `Cargo.toml` (92-03's) untouched.
- **File:** `captures.rs`. **Commit:** `b1f98227d4`.

**3. [Rule 1 - tooling] Un-exported two helpers.** knip flagged `SENSITIVE_FLAGS` and `redactText` as dead exports; both are module-private.
- **Commit:** `b1f98227d4`.

**4. [Scope] Recorded-case meta rule.** The gate also checks `recorded/<kind>/<case>/meta.json` for a `source` of real or synthetic (no `gogdlVersion` needed), covering the library-refresh case.

**5. [Interleaving] `FILES_FLOOR` is 101, not 67.** 92-06 had added 34 `golden/runner` files to the same tree, so the floor was raised to the real count rather than by the plan's three new directories.

## Auth gates

None. The one human action (the network-off capture) was the planned Task 3 checkpoint, resolved with `captured`.

## Known Stubs

None. The twins are synthetic by design (D-15) and labelled so.

## Threat Flags

None. The capture tool adds no network endpoint of its own beyond `auth.gog.com` reachability probing and the GOG GETs the plan names.

## Owed forward

- 92-13 … 92-24: replay every real transcript; 92-25 keeps the leak-test floor; 92.2 reuses `meta/gogRedact.ts` for nile or forks it.
- 92.1: when it deletes `games.ts` and `resumeProgress.ts`, it drops or re-points the regex-source check in `meta/__tests__/gogRedact.test.ts` in the same commit.
- The win32 and linux twins, and nothing else, are owed a live capture on their OS (Phase 99).
- 92-07 extends `pnpm capture:gog` with the install lifecycle cases.

## Self-Check: PASSED

- Commits `b1f98227d4`, `78c2a16718` and `269a6b0b2b` are ancestors of HEAD.
- `meta/gogRedact.ts`, `meta/captureGogTranscripts.ts`, `meta/__tests__/gogRedact.test.ts`, `src/backend/__tests__/gogFixtureRedaction.test.ts` and `src-tauri/crates/gamelib-gog/tests/captures.rs` exist, as do `transcripts/auth-network-down{,--win32,--linux}` and `recorded/real/library-refresh/exchanges.json`.
