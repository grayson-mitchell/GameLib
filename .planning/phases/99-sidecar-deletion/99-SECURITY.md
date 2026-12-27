---
phase: "99"
slug: sidecar-deletion
status: blocked
threats_open: 2
asvs_level: 1
created: "2026-12-27"
---

# Phase 99 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.

Register authored at plan time (27 plans). Audited by gsd-security-auditor on 2026-12-27; `block_on: high`. 62 of 65 closed, two open threats
block, one open threat is below the block threshold.

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| Update feed to app | Feed and package fetched from GitHub releases, package checked with minisign | version, package bytes |
| Release job to published package | Inspection for Node, code signature checks | build output |
| Renderer to updater | No capability and no channel | none |
| Live gate to operator machines | Copies of the data folder, evidence lines | settings, sign-in data |
| Local repository to GitHub | Pushes, tags and workflow starts on the operator's word | commits |

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Evidence | Status |
|-----------|----------|-----------|----------|-------------|----------|--------|
| T-99-01 | Information Disclosure | first push of 958 commits | high | mitigate | 99-CI-LOG.md:73 operator yes; 99-TEST-BASELINE.md:3 jest at START, none failed; 99-02-SUMMARY.md:150 planning-gates 12/12. Note 1. | closed |
| T-99-02 | Information Disclosure | CI log excerpts in `99-CI-LOG.md` | medium | mitigate | 99-CI-LOG.md holds names and first failure lines; pattern scan found no token, e-mail or secret assignment. | closed |
| T-99-03 | Tampering | `origin/main` | medium | mitigate | 99-CI-LOG.md:86 fast-forward, hook active; git confirms 26050b1473 is an ancestor of 7856dbca72. | closed |
| T-99-04 | Information Disclosure | `fakeHomeProfile.ts` after the move | high | mitigate | meta/testUtils/fakeHomeProfile.ts:86 eight keys; meta/__tests__/fakeHomeIsolation.test.ts; plant failed (99-05-SUMMARY). | closed |
| T-99-05 | Tampering | source censuses that build a wrong root after the depth change | medium | mitigate | fakeHomeIsolation.test.ts:52 floor; 99-05-SUMMARY 15912 tests, none failed; no floor lowered by the move. | closed |
| T-99-06 | Tampering | `SURVIVORS` loosened to one direction | low | mitigate | meta/__tests__/nodeRetired.test.ts:461 refuses any tracked file under src/backend; none tracked. | closed |
| T-99-07 | Denial of Service | `run_offer` ordering | high | mitigate | src-tauri/crates/gamelib-app/src/app_update.rs:239 run_offer: Stayed or Err returns before install; call-list tests. | closed |
| T-99-08 | Spoofing | version text in the box | low | mitigate | app_update.rs:148 offer_from accepts only a well-formed version; the box takes only that. | closed |
| T-99-09 | Elevation of Privilege | install without consent | high | mitigate | app_update.rs:240 anything but Ok(Install) declines; app_update_native.rs maps only the Install button. | closed |
| T-99-10 | Information Disclosure | captured legendary, gogdl and nile output | high | mitigate | 99-UAT.md:52 and item log lines allow names, exit codes, redacted lines only; pattern scan clean. | closed |
| T-99-11 | Denial of Service | live checks that move or uninstall games | medium | mitigate | 99-UAT.md:49 disposable games the operator chooses; touch no other installed game. | closed |
| T-99-12 | Tampering | bridge allowlist path | medium | mitigate | meta/__tests__/bridgeAllowlist.test.ts:141; gamelib-steamlaunch/src/route.rs:328 include_str fails the build without the file. | closed |
| T-99-13 | Tampering | `settingsSchema.ts` brand removal | low | mitigate | f9ce2d58af drops only the brand; settingsSchema.ts:45 keeps str(); 99-CI-LOG.md Round 4 check:ipc-contract exit 0. | closed |
| T-99-14 | Information Disclosure | renderer log calls | high | mitigate | meta/logSecretGate.ts:424 three roots; cloudSync.ts:102 logs a fixed sentence. | closed |
| T-99-15 | Tampering | a live ratchet deleted by mistake | medium | mitigate | 14 ceiling shards moved unchanged; .husky/pre-push:7; planted jest.mock exit 1 (99-02-SUMMARY). | closed |
| T-99-16 | Tampering | downloaded package | critical | mitigate | tauri.conf.json:71 pubkey; plugin 2.10.1 updater.rs:712 verifies in download(); app_update_native.rs:1077 pins no override. | closed |
| T-99-17 | Elevation of Privilege | renderer reaching the updater | high | mitigate | app_update_native.rs:1059 no updater permission; only capability file is default.json; no renderer channel found. | closed |
| T-99-18 | Spoofing | feed text in the question | medium | mitigate | Only offer_from's version is shown; release notes never read; error detail goes to stderr only. | closed |
| T-99-19 | Denial of Service | a slow feed or download holding start or exit | medium | mitigate | 30 s check bound; download ends after 120 s without data or 6 h in all (`702e6998b5`); token cancels; no registrant while a box is open | closed |
| T-99-20 | Elevation of Privilege | `capabilitiesDefault`, `tauriShellSource` | high | mitigate | 99-08-SUMMARY 12/12 and 307/307 cases; plant failed both guards; tauriShellSource.test.ts:4378. | closed |
| T-99-21 | Tampering | a gate that scans nothing after the depth change | medium | mitigate | 99-08-SUMMARY case table, 825 to 824 with one named removal; no floor lowered. | closed |
| T-99-22 | Information Disclosure | eight redaction gates | high | mitigate | 99-09-SUMMARY 204/204 cases; invented id and username failed the GOG gate. | closed |
| T-99-23 | Tampering | absence censuses reading an empty tree | medium | mitigate | 99-09-SUMMARY no floor changed; diff gate in 99-09-PLAN; my comparison agrees. | closed |
| T-99-24 | Elevation of Privilege | renderer channel allow-list tests | high | mitigate | 99-10-SUMMARY equal counts; ipcDomainCensus.test.ts:281 (288, was 290, 383c0ef21e) and :310 (56). | closed |
| T-99-25 | Information Disclosure | spawn sites in seven moved tests | high | mitigate | Moved spawn sites pass profile.childEnv(); planted HOME turned fakeHomeIsolation red (99-11-SUMMARY:133). | closed |
| T-99-26 | Tampering | the `remove_dir_all` and spawn rules of the Steam bridge crate | high | mitigate | meta/__tests__/rustSourceRules.test.ts:211 floor 47, remove_dir_all and spawn needles; plants went red (99-12-SUMMARY). | closed |
| T-99-27 | Information Disclosure | refresh token in the wire contract | high | mitigate | rustSourceRules.test.ts:420 rule with floor and mustRead; second check with anchors at :547. | closed |
| T-99-28 | Tampering | live tests lost in a bulk delete | high | mitigate | All 124 baseline test files have a ledger row; c7f5fde286 deleted 17 non-test files; totals add up. | closed |
| T-99-29 | Tampering | ratchets scanning less without notice | medium | mitigate | meta/gameInfoNarrowingCeiling.cjs:39 floor 525 to 512, counts in the comment. | closed |
| T-99-30 | Tampering | path code in `maintenance::remove_all` and `install::root` | high | mitigate | has_root equals is_absolute on unix; remove_all.rs changed in tests only; 99-24-SUMMARY macOS unchanged. | closed |
| T-99-31 | Repudiation | a test switched off to turn CI green | medium | mitigate | No test switched off by 99-24; its one new cfg(windows), in backdate, is listed as deviation 3. | closed |
| T-99-32 | Tampering | `serde_json` advisories | high | mitigate | src-tauri/Cargo.lock:5326 serde_json 1.0.157; no serde_json ignore in deny.toml. | closed |
| T-99-33 | Information Disclosure | second push | medium | mitigate | 99-CI-LOG.md:168 operator choice, commit and range listed; redaction gates green in 99-13 and CI. Note 2. | closed |
| T-99-34 | Elevation of Privilege | a second program in the package, signed as ours | high | mitigate | externalBin gone from tauri.conf.json; nodeRetired.test.ts:486; release-tauri.yml:743 inspects the packages. | closed |
| T-99-35 | Information Disclosure | `ITAD_API_KEY` handling while its step's neighbours are edited | medium | mitigate | meta/__tests__/releaseItadKey.test.ts:108 step env only, no echo, fail-fast first; passed today. | closed |
| T-99-36 | Tampering | a stale 112 MB binary committed after its `.gitignore` is gone | low | mitigate | No src-tauri/binaries on disk or in git; nodeRetired refuses that root and gamelib-sidecar* names. | closed |
| T-99-37 | Tampering | an unexpected runtime in the installer or in the updater archive | high | mitigate | release-tauri.yml:743-813 unpacks dmg, archive, AppImage, setup; dry run 51495888576 control showed all needles. | closed |
| T-99-38 | Spoofing | nested code with a broken or missing signature | high | mitigate | release-tauri.yml:833-835 codesign, spctl, stapler; verdicts in 99-RELEASE.md. Note 4. | closed |
| T-99-39 | Information Disclosure | the baked ITAD key in a printed match | medium | mitigate | meta/noNodeInPackage.cjs:136 prints needle, count, path; test asserts planted neighbour bytes never print. | closed |
| T-99-40 | Tampering | a rule lost or weakened while the conventions are edited | medium | mitigate | 3e9c754bde changes the conventions region and one bullet; Rust row unchanged; nodeRetired conventions test. | closed |
| T-99-41 | Repudiation | public privacy and signing statements that are not true | medium | mitigate | `readmeDisclosure` 2/2; the link-start statement in `PRIVACY.md` is true since `f4c17ecdcd` | closed |
| T-99-42 | Information Disclosure | signing secrets in the dry-run log | high | mitigate | New steps map no secret and set no -x (job env still holds pre-existing secrets); record holds counts. | closed |
| T-99-43 | Tampering | a release candidate that is not the commit that was tested | high | mitigate | 99-CI-LOG.md:479 names 4bde43d01e; gh shows its five workflows successful. | closed |
| T-99-44 | Repudiation | a red hidden by a skip or a retry | medium | mitigate | 99-CI-LOG.md:481 Round 6 red has cause and fix commit; runnerless re-runs recorded. | closed |
| T-99-45 | Tampering | a tag on an untested commit | high | mitigate | gh: published d89a33d213 and c4d3c20f92 release builds started after Rust tests passed; both on main. Note 3. | closed |
| T-99-46 | Tampering | a manifest with a wrong link, key or version | high | mitigate | 99-RELEASE.md:35-37 release-check.cjs passes a good case, fails wrong version and missing key. | closed |
| T-99-47 | Elevation of Privilege | publishing by accident | medium | mitigate | 99-RELEASE.md:71 release still a draft, feed still 0.8.0. | closed |
| T-99-48 | Information Disclosure | account data in results or in the copied data folder | high | mitigate | Mac copies deleted 2026-12-27 on the operator's word, only two `feed-before-*.json` files kept; Windows and Linux copies still to be deleted by the operator | open |
| T-99-49 | Tampering | loss of the operator's settings or credentials by the new build | high | mitigate | 99-UAT.md:60 copy made before first start; 0.15.6 installer is the way back. | closed |
| T-99-50 | Spoofing | a wrong or altered installer is tested | medium | mitigate | Mac dmgs (99-RELEASE.md:131) and published AppImage (UAT #91) compared; none recorded for Windows setup file. | open (non-blocking) |
| T-99-51 | Tampering | feed content other than the release's manifest | high | mitigate | 99-RELEASE.md:200 feed bytes equal release manifest, anonymously; likewise 0.16.1; plugin verifies signature. | closed |
| T-99-52 | Elevation of Privilege | publishing without the operator | high | mitigate | 99-RELEASE.md:195 published by operator, 0.16.1 too; promote runs 51845262453, 51997969805 succeeded. | closed |
| T-99-53 | Repudiation | a failed live check that disappears | medium | mitigate | 99-RELEASE.md:142 every non-pass item has a row; all named todos exist. | closed |
| T-99-54 | Tampering | the package between GitHub and the app | critical | mitigate | updater.rs:712 verifies before install; UAT #15 updated app passes codesign, notarized, stapled. | closed |
| T-99-55 | Denial of Service | an update that leaves no working app | high | mitigate | 99-UPDATE-REHEARSAL.md:6 pass; interrupted download UAT #14, #54, #92; previous feed file kept. | closed |
| T-99-56 | Information Disclosure | copies of the data folder after the test | high | mitigate | Mac copies deleted 2026-12-27 on the operator's word, only two `feed-before-*.json` files kept; Windows and Linux copies still to be deleted by the operator | open |
| T-99-57 | Repudiation | a criterion called met without proof | medium | mitigate | 99-RELEASE.md:254 every row has proof and verdict; run 52013020459 green on three systems. | closed |
| T-99-58 | Information Disclosure | account names in evidence lines | low | mitigate | Success table cites item numbers and log words; pattern scan found no account data. | closed |
| T-99-59 | Tampering | a crate left out of the test command | medium | mitigate | .github/workflows/rust-test.yml:146; rustTestWorkflow.test.ts:17 with planted mutations. Note 5. | closed |
| T-99-60 | Elevation of Privilege | a grant changed together with its description | low | mitigate | Phase diff changes only the description line of capabilities/default.json; capabilitiesDefault passed today. | closed |
| T-99-61 | Tampering | the package that is installed in the test | high | mitigate | 99-UPDATE-REHEARSAL.md package SHA-256 noted beforehand; result passes codesign --strict and spctl. | closed |
| T-99-62 | Tampering | the operator's own data | medium | mitigate | Rehearsal record: own HOME, no Keychain box, real folders 0 differences, test folder deleted. | closed |
| T-99-63 | Denial of Service | a public 0.16.0 that cannot update itself | high | mitigate | Rehearsal pass at 7b41e0fe09; the three update source files are identical at d89a33d213. | closed |
| T-99-64 | Elevation of Privilege | a push, a branch or a workflow start nobody asked for | medium | mitigate | 99-RELEASE.md:222 each push and re-run named with the operator's yes. | closed |
| T-99-SC | Tampering | npm/pip/cargo installs | high | accept (99-14: mitigate) | No new package name in Cargo.lock or pnpm-lock.yaml since c471612b20. Note 6. | closed |

## Open Threats

- **T-99-48, T-99-56 (high, blocking):** the copies of the data folder made for the live gate. The operator decided on 2026-12-27 to delete them.
  Mac: done. Windows `C:\Users\grays\GameLib-gate-99` and Linux `~/GameLib-gate-99`: the operator deletes them; both threats close on that word.
- **T-99-50 (medium):** no digest comparison is recorded for the Windows setup file used in the sittings.

## Outside the Register

- `src-tauri/deny.toml` ignored six `zip` advisories for a reason that was false since 99-06. Each was judged again: all six stay ignored, with
  true reasons (`56e433dee9`). The Windows update package is a plain setup program, and its signature is checked before anything is unpacked.
- 99-REVIEW.md WR-06: packages still reach the draft before they are inspected. A release without all three passed-checks marks cannot reach the
  updater feed (`5a7914d76a`); not yet run in a real release.

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-99-01 | T-99-SC | Only locked installs run; no new package name in either lockfile | plan disposition | 2026-12-23 |

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-27 | 65 | 61 | 4 | gsd-security-auditor, orchestrator |
| 2026-12-27, after the review fixes | 65 | 62 | 3 | orchestrator |
