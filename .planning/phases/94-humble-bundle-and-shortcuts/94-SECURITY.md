---
phase: "94"
slug: "humble-bundle-and-shortcuts"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-12-08"
---

# Phase 94 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.

The register is taken verbatim from the 37 PLAN.md `<threat_model>` blocks (94 unique IDs; T-94-SC is one row per plan, 130 rows). Every row was verified by gsd-security-auditor on 2026-12-08 against the code, the live gate record (94-HUMAN-UAT.md, 94-VALIDATION.md) and test runs: jest, 13 guard and redaction suites with 428 tests passing; `cargo test -p gamelib-humble -p gamelib-shortcuts`, 706 tests passing. Rows whose oracle, recorder or HAR code was deleted by 94-24 and 94-30 were verified at the parent of the deleting commit (`92ab71110^`, `b269e6874^`).

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| gate -> operator's Humble account, Steam userdata and home folders | the run reveals a real key and writes real shortcuts | see 94-01-PLAN.md threat model |
| session captures | logs and copies hold account-adjacent data | see 94-01-PLAN.md threat model |
| crates.io -> Cargo.lock | one new crate (`icns`) enters the build | see 94-02-PLAN.md threat model |
| dispatch args -> crate ops | JSON args are untrusted | see 94-02-PLAN.md threat model |
| gate scans -> repo tree | a scan that reads nothing would pass vacuously | see 94-03-PLAN.md threat model |
| login webview -> cookie reads | the seam carries session cookies for four stores | see 94-04-PLAN.md threat model |
| oracle runs -> the operator's profile | a TS run could write real shortcuts | see 94-05-PLAN.md threat model |
| fixtures -> git | recorded paths could carry the operator's user name | see 94-05-PLAN.md threat model |
| recorder -> real Humble (forward mode) | a recording could capture session secrets and key values | see 94-06-PLAN.md threat model |
| oracle runs -> real Steam userdata and home folders | a TS run could edit a real shortcuts.vdf or delete a real `.app` | see 94-07-PLAN.md threat model |
| synthetic fixtures -> git | a fixture could carry a real key or cookie | see 94-08-PLAN.md threat model |
| oracle -> keyring | a secrets case could reach the real Keychain | see 94-09-PLAN.md threat model |
| i18n params -> dialogs | an unescaped param reaches a rendered dialog | see 94-09-PLAN.md threat model |
| operator Keychain -> capture env | a real session cookie was used for the one forward command (landed) | see 94-10-PLAN.md threat model |
| operator browser HAR -> converter | a file holding cookies and account data is read once, outside the repository | see 94-10-PLAN.md threat model |
| real Humble responses -> git | account data could be committed | see 94-10-PLAN.md threat model |
| renderer -> sidecar resolver -> rustInvoke | appName and runner are untrusted; the title comes from TS game data | see 94-11-PLAN.md threat model |
| crate -> reg.exe | a child process on Windows | see 94-11-PLAN.md threat model |
| Humble order data -> classifier | server-supplied strings drive regex and date parsing | see 94-12-PLAN.md threat model |
| renderer -> native humble channel | args are untrusted and validated in Rust (Phase 72 boundary) | see 94-13-PLAN.md threat model |
| game title, appName, runner -> run.sh and .desktop | untrusted text becomes shell-executed content | see 94-14-PLAN.md threat model |
| icon file -> image decoder | a downloaded image is decoded | see 94-14-PLAN.md threat model |
| crate -> store.steampowered.com and www.humblebundle.com | outbound HTTPS with untrusted responses | see 94-15-PLAN.md threat model |
| game data -> PowerShell | titles, paths and URLs reach a script interpreter | see 94-16-PLAN.md threat model |
| crate -> image CDNs | downloads write files into the icon folder | see 94-16-PLAN.md threat model |
| key titles -> OS notification | server-supplied titles appear in a system notification | see 94-17-PLAN.md threat model |
| op -> user's home folders | removal deletes files under ~/Applications, ~/Desktop, the Start Menu and the XDG folders | see 94-18-PLAN.md threat model |
| Rust writer -> non-refetchable user state | revealed keys, overrides, audit and redemption records | see 94-19-PLAN.md threat model |
| crate -> Steam userdata shortcuts.vdf | a binary file Steam reads at startup | see 94-20-PLAN.md threat model |
| crate -> Steam CDN | grid art downloads | see 94-20-PLAN.md threat model |
| Rust shell -> macOS Keychain | signed-binary ACL on `humble-session`/`humble-csrf` | see 94-21-PLAN.md threat model |
| dev vault file in a shared temp dir | plaintext credentials in dev builds | see 94-21-PLAN.md threat model |
| crate -> www.humblebundle.com over Http (Cloudflare) | authenticated GETs carrying the session cookie | see 94-23-PLAN.md threat model |
| crate -> HumbleActionTransport -> the shell's hidden webview | server-action posts built by the crate, sent with the webview's own cookies | see 94-23-PLAN.md threat model |
| Humble responses -> flight parser | untrusted text | see 94-23-PLAN.md threat model |
| lockfile edits | removing packages changes the install graph | see 94-24-PLAN.md threat model |
| Humble responses -> user-state files | server data drives writes to non-refetchable state | see 94-25-PLAN.md threat model |
| renderer -> key actions | requests to reveal, override or record a gift are untrusted | see 94-26-PLAN.md threat model |
| crate -> Humble redeem | a reveal consumes a key server-side | see 94-26-PLAN.md threat model |
| crate -> shell transport -> hidden Humble webview | crate-built requests become an in-page fetch that carries the user's session cookie | see 94-26-PLAN.md threat model |
| crate -> sidecar frame | sign-in state is told to the TS pass | see 94-27-PLAN.md threat model |
| renderer -> Humble native handlers | args are untrusted | see 94-28-PLAN.md threat model |
| shell -> sidecar frame | a shell-originated frame is applied by TS | see 94-28-PLAN.md threat model |
| renderer -> seventeen native humble channels | untrusted args now validated in Rust | see 94-29-PLAN.md threat model |
| shell -> sidecar sign-in frame | applied by the TS pass | see 94-29-PLAN.md threat model |
| deletion -> remaining TS readers | a deleted mirror could strand a reader | see 94-30-PLAN.md threat model |
| local branch -> origin and CI | code leaves the machine | see 94-31-PLAN.md threat model |
| release workflow -> signing secrets | signed artifacts are produced | see 94-31-PLAN.md threat model |
| gate -> the operator's Humble account, Steam and home folders | a real key is revealed and real shortcuts are written | see 94-32-PLAN.md threat model |
| signed 94 build's hidden webview -> www.humblebundle.com | the operator's session cookie leaves the WebView jar with each server-action POST | see 94-32-PLAN.md threat model |
| www.humblebundle.com -> hidden action webview | Humble decides where the library page lands; a redirect URL can carry a return path and a flow token | see 94-33-PLAN.md threat model |
| Rust Humble owner -> renderer | `humbleAuthState` crosses to the renderer; it must stay display-safe (no cookie, no token) | see 94-33-PLAN.md threat model |
| concurrent sign-in or disconnect -> a running sync, reveal or probe | a verdict computed for an old session can land after a new one began | see 94-33-PLAN.md threat model |
| install path / user name -> run.sh text | the GameLib executable's path is spliced into a script the shell parses at every launch | see 94-34-PLAN.md threat model |
| store metadata (game title, app name) -> icon file name -> .desktop key file | a name from a store reaches a key file a desktop launcher parses | see 94-34-PLAN.md threat model |
| Rust humbleAuthState push -> renderer store | `expired` and `username` cross into the Keys screen; nothing else does | see 94-35-PLAN.md threat model |
| local repository -> public origin | commits, a release branch and a draft release leave the machine | see 94-36-PLAN.md threat model |
| CI release workflow -> signed artifact | Apple signing secrets sign whatever the release branch holds | see 94-36-PLAN.md threat model |
| planning docs -> public repo | the amended contract is committed and pushed | see 94-36-PLAN.md threat model |
| the operator's real Humble account and Keychain -> the run | the run signs in, syncs and disconnects a real account | see 94-37-PLAN.md threat model |
| captures under the session directory -> the committed record | only counts, hashes, `~` paths and status words may cross | see 94-37-PLAN.md threat model |
| a downloaded release asset -> /Applications | an archive is installed over the operator's app | see 94-37-PLAN.md threat model |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-94-01 | Information Disclosure | the revealed key and session captures | high | mitigate | the contract forbids writing the revealed value to any capture; captures stay under /tmp; results carry status words and counts only | closed |
| T-94-02 | Tampering | operator's Humble state, shortcuts.vdf, ~/Applications | high | mitigate | P3 ditto copies and P4 hashes before anything runs, a closing inventory that restores P3, only the named key and named games are touched | closed |
| T-94-03 | Repudiation | ownership amendment | low | mitigate | every changed cell has a reason row and the mirror test moves in the same commit | closed |
| T-94-SC (94-01) | Tampering | package installs | low | accept | this plan installs nothing | closed |
| T-94-04 | Tampering | dispatch args | low | mitigate | strict single-argument decode with deny_unknown_fields; fixed error literals that never echo input | closed |
| T-94-05 | Elevation of Privilege | Windows helper spawns | low | mitigate | hide_window only changes window creation; spawns stay in their kill-on-close Job (shutdown contract) | closed |
| T-94-SC (94-02) | Tampering | crates.io install of `icns` 0.5 | high | mitigate | package-legitimacy gate: 94-RESEARCH audit verdict OK (first published 2016, 17,875/wk, github.com/mdsteele/rust-icns); default features off so no JPEG 2000 decoder is linked; Cargo.lock pins the checksum; no [ASSUMED]/[SUS] package, so no blocking checkpoint | closed |
| T-94-06 | Repudiation | delete gates and schedule | medium | mitigate | floors on every walk, planted-violation self-tests per detector, both-direction set equality | closed |
| T-94-SC (94-03) | Tampering | package installs | low | accept | this plan installs nothing | closed |
| T-94-07 | Tampering | login seam install order | medium | mitigate | registerLoginWindowSeam runs before every registration that reads the slot; the unchanged OAuth and logout suites prove the flows still reach the Rust window | closed |
| T-94-SC (94-04) | Tampering | package installs | low | accept | this plan installs nothing | closed |
| T-94-08 | Tampering | operator's ~/Applications and ~/Desktop | high | mitigate | every case runs in a fresh createFakeHomeProfile(); paths come from the profile, never os.homedir() | closed |
| T-94-09 | Information Disclosure | committed fixtures | medium | mitigate | placeholder normalisation before write; shortcutsFixtureRedaction.test.ts fails on real-home patterns | closed |
| T-94-SC (94-05) | Tampering | package installs | low | accept | this plan installs nothing | closed |
| T-94-10 | Information Disclosure | recorded exchanges | high | mitigate | redaction before any write (cookies, CSRF, gamekeys, key values, email, account name); humbleFixtureRedaction.test.ts as a permanent gate; response headers reduced to an allow-list | closed |
| T-94-11 | Tampering | oracle traffic | low | mitigate | the recorder binds 127.0.0.1 only; forward mode is opt-in by env and used only by 94-10 | closed |
| T-94-SC (94-06) | Tampering | package installs | low | accept | this plan installs nothing | closed |
| T-94-12 | Tampering | real shortcuts.vdf and ~/Applications | high | mitigate | every case in a fresh fake profile with a fake Steam tree; steamfiles calls go to a recording fake, never the real crate | closed |
| T-94-13 | Information Disclosure | committed fixtures | medium | mitigate | placeholder normalisation; the redaction scan in every verify | closed |
| T-94-SC (94-07) | Tampering | package installs | low | accept | this plan installs nothing | closed |
| T-94-14 | Information Disclosure | synthetic fixtures | medium | mitigate | visibly fake values only; the redaction scan in every verify | closed |
| T-94-15 | Tampering | the D-07 reference bytes | high | mitigate | bytes come from the shipped TS writer through real flows, never typed by hand; compare mode fails on any drift | closed |
| T-94-SC (94-08) | Tampering | package installs | low | accept | this plan installs nothing | closed |
| T-94-16 | Information Disclosure | secrets oracle | high | mitigate | a fake requestRustInvoke keyring only; the golden asserts no warning carries a value | closed |
| T-94-17 | Tampering | unescaped dialog text | medium | mitigate | `t_unescaped` is used only for the rows the TS renders unescaped, pinned row by row by the golden; the renderer shows dialog text as text | closed |
| T-94-SC (94-09) | Tampering | package installs | low | accept | this plan installs nothing | closed |
| T-94-18 | Information Disclosure | the session cookie | high | mitigate | read only in the operator's terminal for one command and unset after; the recorder redacts the Cookie header before write; the agent never handles it; the HAR route needs no cookie in the environment at all | closed |
| T-94-19 | Information Disclosure | recorded/real fixtures | high | mitigate | redaction before write; the permanent scan plus literal account and email values at conversion time; operator review before resume | closed |
| T-94-66 | Information Disclosure | the raw HAR file | high | mitigate | the converter refuses a path inside the repository before reading it; it builds each exchange from named fields only (no cookie arrays, server IP, timings, initiators or pages); the operator runs it and deletes the HAR; the agent reads only the redacted output after both scans and the operator's confirmation | closed |
| T-94-67 | Information Disclosure | flight fields the recorder never named (`redemptionData.keyFormatted`, the result `id` that is the gamekey, key ids, the previous page's row in part `0`), and authenticated page HTML | high | mitigate | structural pseudonymisation of every flight `id` and part `0`, key value fields to REDACTED, document bodies reduced to script paths; the new `keyFormatted` and real-shaped `id` scan rules prove it on every commit | closed |
| T-94-SC (94-10) | Tampering | package installs | low | accept | this plan installs nothing | closed |
| T-94-20 | Tampering | path construction from a title | high | mitigate | every title goes through the sanitize port pinned to the npm vectors; paths are joined only under the shell-supplied roots | closed |
| T-94-21 | Denial of Service | reg.exe spawn | low | mitigate | a helper spawn through gamelib-proc with the TS timeout, hidden, killed on shutdown (D-21) | closed |
| T-94-SC (94-11) | Tampering | package installs | low | accept | no new dependency (declared in 94-02) | closed |
| T-94-22 | Denial of Service | regex over server strings | low | mitigate | the regex crate is linear-time; inputs are bounded by the server-action page size | closed |
| T-94-SC (94-12) | Tampering | package installs | low | accept | no new dependency (declared in 94-02) | closed |
| T-94-23 | Tampering | native channel args | medium | mitigate | manifest vectors (valid `[]`, invalid non-empty) and a strict decode; fixed `:bad-args` errors that never echo input | closed |
| T-94-24 | Information Disclosure | Humble log lines | medium | mitigate | `HumbleLog` takes fixed text; a test asserts no URL, cookie or key value reaches a line | closed |
| T-94-SC (94-13) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-25 | Elevation of Privilege | run.sh command injection | high | mitigate | the T-34.5-C6-17 quoting copied byte for byte (double-quoted exe, single-quoted percent-encoded URL); hostile-name goldens with `;`, `$()`, backticks and quotes must match exactly | closed |
| T-94-26 | Denial of Service | image decode of a downloaded icon | low | mitigate | `image` with only png and jpeg features; a decode error falls back to the iconless bundle | closed |
| T-94-SC (94-14) | Tampering | package installs | low | accept | no new dependency (icns and image declared in 94-02) | closed |
| T-94-27 | Information Disclosure | redirects carrying the cookie | high | mitigate | Humble requests never follow redirects; a redirect is a response the caller maps | closed |
| T-94-28 | Information Disclosure | HTTP error text in logs | medium | mitigate | the copied `map_error` keeps categories only; a test asserts no URL in Display | closed |
| T-94-SC (94-15) | Tampering | package installs | low | accept | no new dependency (declared in 94-02) | closed |
| T-94-29 | Elevation of Privilege | PowerShell script injection | high | mitigate | constant script on stdin; every value through `$env:GAMELIB_LNK_*` as data; the stdin golden proves the script never changes | closed |
| T-94-30 | Tampering | icon downloads | low | mitigate | files are written only under the shell-supplied icon folder with names from the sanitised app name; a failed download writes nothing | closed |
| T-94-SC (94-16) | Tampering | package installs | low | accept | no new dependency (declared in 94-02) | closed |
| T-94-31 | Tampering | notification text | low | mitigate | rendered through the escaping `Catalog::t`, matched to i18next by the golden; the notification API renders plain text | closed |
| T-94-SC (94-17) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-32 | Tampering | deleting a user's same-named app or file | high | mitigate | creation proof per OS, refuse on unknown, gamelib-safety trust root for the bundle tree, symlinks unlinked never followed (D-22, D-29) | closed |
| T-94-33 | Tampering | op args from the TS resolver | medium | mitigate | deny_unknown_fields structs; titles pass through the sanitize port before any path join | closed |
| T-94-SC (94-18) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-34 | Tampering | the eleven Humble files | critical | mitigate | writes only through the StoreHost by Op; byte round-trip test over the TS-written bytes; corrupt files copied aside, never reset | closed |
| T-94-35 | Information Disclosure | humble_revealed key values | medium | accept | the values stay where the TS kept them (same file, same permissions); no new copy is made except the corrupt-file aside copy beside the original | closed |
| T-94-SC (94-19) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-36 | Tampering | shortcuts.vdf | high | mitigate | only the gamelib-steamfiles atomic apply writes it (lossless binary KV, temp + rename); the golden pins every apply call | closed |
| T-94-37 | Tampering | grid art removal | medium | mitigate | removal deletes only the file names computed from the ids under the userdata grid folder | closed |
| T-94-SC (94-20) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-38 | Information Disclosure | secret values in logs or errors | high | mitigate | fixed-text warnings and categories only; the golden asserts no value in any warning | closed |
| T-94-39 | Spoofing | a new Keychain item or ACL prompt on upgrade | high | mitigate | same service, same accounts via `keyring_account`, same Entry calls; proven live by D-09 item 1 on a signed-over-signed build (D-10) | closed |
| T-94-40 | Tampering | dev vault link attack | medium | mitigate | shared O_NOFOLLOW read and exclusive-create-then-rename write from info_secrets.rs; gated on the env flag AND `tauri::is_dev()` | closed |
| T-94-SC (94-21) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-41 | Tampering | renderer args | medium | mitigate | the existing zod schemas in common/types/ipc/shortcuts.ts still validate renderer args at the sidecar; the Rust op re-decodes with deny_unknown_fields | closed |
| T-94-42 | Elevation of Privilege | resolver inputs | low | mitigate | inputs come from the TS library managers' game info, never from the renderer; the Rust op sanitises the title before any path | closed |
| T-94-63 | Tampering | guard suites edited with the deletion | medium | mitigate | each guard edit removes only the deleted file's own entries, every floor moves by the measured deletion with a comment naming 94-22, the reach ledger's 225 visited-files floor is untouched, and the acceptance greps pin each removed entry | closed |
| T-94-SC (94-22) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-43 | Information Disclosure | cookie leaked by a redirect | high | mitigate | no Humble GET follows redirects; fixed host constants; the cookie only in the explicit header; the POSTs use redirect manual and carry no crate cookie (the webview's jar sends it, and the shell opens only Humble pages) | closed |
| T-94-44 | Information Disclosure | secrets in logs or errors | high | mitigate | fixed-category errors; ActionError carries no URL, path, header or body; a test asserts no cookie, token, gamekey, key or query appears in any log line, error or variant rendering | closed |
| T-94-45 | Denial of Service | flight parser and page loop | low | mitigate | linear regexes, the 200-page cap, bounded timeouts, gaps that stop on shutdown | closed |
| T-94-68 | Denial of Service | Cloudflare's block of non-browser Next-Action POSTs | high | mitigate | both server actions go through HumbleActionTransport, a real browser stack (debug Evidence 06:42); the invariant test proves no next-action request reaches Http; the live discharge is 94-29's dev smoke and 94-32 items 1 and 2 | closed |
| T-94-69 | Tampering | humble_library emptied by a `success: false` reply read as a page | high | mitigate | the flight guard maps `not_authenticated` to session_expired and every other error to schema_error, so nothing is committed; a rust-only case built from the real WKWebView reply text pins it | closed |
| T-94-70 | Information Disclosure | an authenticated hidden window left open by the adapter | medium | mitigate | ActionSessionGuard closes the session on every path, including a dropped future; every replay asserts equal open and close counts; the shell's 120 s idle close and exit close are the backstop | closed |
| T-94-SC (94-23) | Tampering | reqwest compression features | low | accept | RE-RECORDED: commit 44da86af6 added 7 crates via reqwest gzip/brotli/deflate (see Accepted Risks Log) | closed |
| T-94-46 | Repudiation | the deletion | low | mitigate | the describe is committed red before the deletion and green after; the schedule proves every survivor | closed |
| T-94-SC (94-24) | Tampering | package removals | low | accept | removals only; `pnpm install --frozen-lockfile` proves the lockfile and package.json agree with no added package | closed |
| T-94-47 | Tampering | humble_library and the user-state files | high | mitigate | writes through the StoreHost by Op; the sync-level no-op round trip; a cancelled sync writes nothing partial | closed |
| T-94-48 | Denial of Service | sync fan-out | low | mitigate | concurrency 3, the 200-page cap, the fence, bounded timeouts, shutdown-aware gaps | closed |
| T-94-71 | Denial of Service | a leaked action session holding one of the shell's two (`ACTION_MAX_SESSIONS`), so a reveal or the next sync is refused as busy | low | mitigate | one session per sync behind ActionSessionGuard, closed on every path including cancellation; the open and close counts asserted over every golden case; the shell's 120 s idle close as the backstop | closed |
| T-94-SC (94-25) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-49 | Elevation of Privilege | override and gift-link actions | high | mitigate | server-side re-validation inside the ops (fuzzy-only; owned-elsewhere and UNREVEALED); goldens pin the refusals | closed |
| T-94-50 | Information Disclosure | revealed key values | high | mitigate | C4: one value-bearing op; an assertion over every log line, event and result; no logging in the reveal path; the transport's types carry the reply body without the formatting trait | closed |
| T-94-51 | Tampering | accidental reveal of an owned-elsewhere key | high | mitigate | C2 block before any transport call, pinned by a golden with zero opens and zero requests | closed |
| T-94-72 | Tampering | crate values reaching the in-page script | medium | mitigate | every crate request goes through the op's own `action_open_args` and `action_post_args` (https Humble pages only, the header allowlist, same-origin paths, size bounds); the op passes them to the page as one JSON value, never spliced into code | closed |
| T-94-73 | Information Disclosure | the humble_action lines now written to the uploadable gamelib.log | low | mitigate | the lines carry status codes, byte counts and fixed text only; engine error text stays on stderr through shell_log_detail; shellLogCategoryOnly.test.ts runs in the verify | closed |
| T-94-74 | Denial of Service | no fallback when the edge also blocks the webview | medium | accept | every non-browser stack is blocked (debug Probes A-G) and the old hidden-window arm cannot send a server action, so no fallback could pass; the live proof is 94-29's dev smoke (library POST) and 94-32 item 2 (the reveal), and a block there routes to /gsd-debug with the user-agent lever named | closed |
| T-94-SC (94-26) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-52 | Spoofing | a cookie from the wrong domain accepted as the session | high | mitigate | `cookies()` plus the dot-stripping suffix match; session-status validation before any store; never `cookies_for_url()` or `document.cookie` | closed |
| T-94-53 | Information Disclosure | cookies in the frame, events or logs | high | mitigate | the frame carries only `isLoggedIn` and a note; `humbleAuthState` keeps the cookie-free display shape; fixed-text logs | closed |
| T-94-54 | Denial of Service | a stuck login watch | low | mitigate | 10-minute deadline, liveness proof, per-watch cancel and the shutdown registrant | closed |
| T-94-SC (94-27) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-55 | Tampering | native arg decode | medium | mitigate | deny_unknown_fields structs mirroring the zod tuples; accepted and rejected examples per channel; fixed `:bad-args` | closed |
| T-94-SC (94-28) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-56 | Tampering | dual writers during the switch | high | mitigate | one commit for channels and the sign-in seam; nativeChannelOwnership and the censuses in the verify | closed |
| T-94-57 | Spoofing | a forged sign-in frame | low | mitigate | the frame is shell-originated, not in the renderer allow-list, and re-validated strictly before it is applied | closed |
| T-94-64 | Tampering | guard suites edited with the deletion | medium | mitigate | each guard edit removes only the two deleted registrations' and suites' own entries, the registration floor moves by exactly two to the measured count with a comment naming 94-29, the 225 visited-files floor is untouched, the one new SANCTIONED row is pinned at 1, and the acceptance greps pin each removed entry | closed |
| T-94-75 | Information Disclosure | the operator's live-smoke report | low | mitigate | the report carries grep counts and status/bytes pairs only, never a log line's other text, a cookie or a key; no key is revealed in the smoke | closed |
| T-94-SC (94-29) | Tampering | package installs | low | accept | no new dependency | closed |
| T-94-58 | Denial of Service | stranded TS readers | medium | mitigate | the describe is red before and green after; storeMirrorSchedule proves registered and deleted mirrors against the 82 table; codecheck catches every stale import | closed |
| T-94-65 | Tampering | guard suites edited with the deletion | medium | mitigate | each guard edit removes only the deleted files' own entries, OWNED_66_3 and the stores floor move by exactly the deletions with a comment naming 94-30, the 225 visited-files floor is untouched, and the acceptance greps pin each removed entry | closed |
| T-94-SC (94-30) | Tampering | package installs | low | accept | no package change | closed |
| T-94-59 | Tampering | push and release dispatch | high | mitigate | blocking-human checkpoint; pre-push hook never skipped; open-time diff check immediately before the push; draft releases only | closed |
| T-94-60 | Repudiation | build identity | medium | mitigate | both identities recorded with codesign, spctl and stapler output and compared field by field | closed |
| T-94-SC (94-31) | Tampering | package installs | low | accept | `pnpm install --frozen-lockfile` only; no new package | closed |
| T-94-61 | Information Disclosure | the revealed key | high | mitigate | only the named throwaway key; the value never enters a capture, a result or a commit; the humble_action lines carry status and byte counts only | closed |
| T-94-62 | Tampering | removing the old reveal post too early | medium | mitigate | deletion gated on item 2 passing on the action transport, proven by the reveal's `humble_action_post: status=200` line | closed |
| T-94-76 | Denial of Service | disconnect broken by the deletion (the clear-storage arm and the action op share `humble_reveal.rs`'s exfil host) | medium | mitigate | only the reveal-post half is deleted; acceptance greps keep the exfil host and the clear-storage arm; the shell's humble and login_window tests run in the verify | closed |
| T-94-SC (94-32) | Tampering | package installs | low | accept | no package change | closed |
| T-94-77 | Information Disclosure | humble_action.rs redirect log line | medium | mitigate | `landed_host_of` reads `host_str()` only; Task 1's shell test feeds a URL with user info, port, path, query and fragment and asserts none of them reaches the line | closed |
| T-94-78 | Tampering | flag_expired_and_push racing a sign-in or disconnect | medium | mitigate | the operation's epoch is captured before any network call and checked first; a not-signed-in config is never written; Task 2's SignInOnOpen test proves a fresh session is left unflagged | closed |
| T-94-79 | Denial of Service | the probe's action stage on a slow or challenged page | medium | mitigate | only `is_signed_out` errors read Expired; every transient error reads Unknown, which never latches or clears (Task 3 tests); the open is bounded by the shell's page timeout and settle window and cancelled by the shutdown token | closed |
| T-94-80 | Information Disclosure | humbleAuthState push and the new log lines | low | mitigate | the push is `auth_state_value` (username and two booleans); the log lines are fixed text plus fixed words; Task 3 asserts no line holds the cookie | closed |
| T-94-SC (94-33) | Tampering | package installs | low | accept | no dependency is added or changed | closed |
| T-94-81 | Elevation of Privilege | mac.rs run_sh, the executable path | medium | mitigate | `sh_single_quote` with the `'\''` escape; Task 1 runs a written bundle from a folder holding `$HOME`, backticks, `\`, `"`, `'` and `$(touch pwned)` and asserts the exact argv and no `pwned` file | closed |
| T-94-82 | Tampering | linux.rs desktop_entry Icon= line | medium | mitigate | control characters rejected in `is_plain_file_name`; `desktop_entry` omits `Icon=` for a path holding one; Task 2 asserts exactly the five expected keys and one `Exec=` | closed |
| T-94-83 | Repudiation | removal of bundles older GameLib builds wrote | low | mitigate | proof.rs untouched (Task 1 `git diff --quiet`); remove.rs replays the 6 darwin-created cases, which carry the double-quoted form, unchanged | closed |
| T-94-SC (94-34) | Tampering | package installs | low | accept | no dependency is added or changed | closed |
| T-94-84 | Spoofing | the Keys screen's Reconnect action | low | mitigate | the button navigates to the fixed in-app route `humbleLoginPath` only; no URL from the push or the store is followed (Task 1 asserts the navigate argument) | closed |
| T-94-85 | Information Disclosure | the warning text | low | accept | it names the store only (`Humble Bundle`), never the account name or any session value | closed |
| T-94-SC (94-35) | Tampering | package installs | low | accept | no dependency is added or changed | closed |
| T-94-86 | Elevation of Privilege | the push and the signed build | high | mitigate | Task 2 blocking checkpoint with the choice recorded before any push; pre-push hook runs; no `--no-verify`, no force-push; drafts only (Task 3 acceptance checks `isDraft`) | closed |
| T-94-87 | Spoofing | the re-run build's identity | high | mitigate | Identifier, TeamIdentifier, Authority chain, designated-requirement sha256, spctl and stapler compared field by field with v0.13.0; any difference records the gate blocked, so a different identity can never stand in for the Keychain ACL premise | closed |
| T-94-88 | Tampering | the bump commit | medium | mitigate | built with a temporary index from the five named files only; acceptance lists the commit's files; main's working tree untouched | closed |
| T-94-89 | Information Disclosure | the amended contract | medium | mitigate | item 6 and the R-steps record counts, hashes, `~` paths and status words only; P8 stays existence-only (no `-w`/`-g`); no key reveal is planned | closed |
| T-94-SC (94-36) | Tampering | package installs | low | accept | no dependency is added or changed; the bump changes the version string only | closed |
| T-94-90 | Information Disclosure | captures and the recorded result | high | mitigate | results carry counts, hashes, `~` paths and status words; the redaction counts (key-shaped pattern, machine name) run before the record (Task 2 step 8); P8 is existence-only, never `-w`/`-g` | closed |
| T-94-91 | Tampering | the installed apps | medium | mitigate | each archive's sha256 is checked against the recorded value before `ditto`; the re-run build's codesign and spctl are recorded after install; Task 1 proves the head carries the fix before any install | closed |
| T-94-92 | Repudiation | the gate verdict | medium | mitigate | the result opens with a status word and names the branch observed, the launch ordinal and the captures; the todo closes only on `pass` | closed |
| T-94-93 | Elevation of Privilege | an accidental key reveal | medium | mitigate | the run never opens the reveal or Activate path; no key is revealed, redeemed or marked (prohibition 1) | closed |
| T-94-SC (94-37) | Tampering | package installs | low | accept | no dependency is added or changed | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-94-01 | T-94-SC (94-01) | this plan installs nothing | plan author (94 threat model) | 2026-12-08 |
| AR-94-02 | T-94-SC (94-03) | this plan installs nothing | plan author (94 threat model) | 2026-12-08 |
| AR-94-03 | T-94-SC (94-04) | this plan installs nothing | plan author (94 threat model) | 2026-12-08 |
| AR-94-04 | T-94-SC (94-05) | this plan installs nothing | plan author (94 threat model) | 2026-12-08 |
| AR-94-05 | T-94-SC (94-06) | this plan installs nothing | plan author (94 threat model) | 2026-12-08 |
| AR-94-06 | T-94-SC (94-07) | this plan installs nothing | plan author (94 threat model) | 2026-12-08 |
| AR-94-07 | T-94-SC (94-08) | this plan installs nothing | plan author (94 threat model) | 2026-12-08 |
| AR-94-08 | T-94-SC (94-09) | this plan installs nothing | plan author (94 threat model) | 2026-12-08 |
| AR-94-09 | T-94-SC (94-10) | this plan installs nothing | plan author (94 threat model) | 2026-12-08 |
| AR-94-10 | T-94-SC (94-11) | no new dependency (declared in 94-02) | plan author (94 threat model) | 2026-12-08 |
| AR-94-11 | T-94-SC (94-12) | no new dependency (declared in 94-02) | plan author (94 threat model) | 2026-12-08 |
| AR-94-12 | T-94-SC (94-13) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-13 | T-94-SC (94-14) | no new dependency (icns and image declared in 94-02) | plan author (94 threat model) | 2026-12-08 |
| AR-94-14 | T-94-SC (94-15) | no new dependency (declared in 94-02) | plan author (94 threat model) | 2026-12-08 |
| AR-94-15 | T-94-SC (94-16) | no new dependency (declared in 94-02) | plan author (94 threat model) | 2026-12-08 |
| AR-94-16 | T-94-SC (94-17) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-17 | T-94-SC (94-18) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-18 | T-94-35 | the values stay where the TS kept them (same file, same permissions); no new copy is made except the corrupt-file aside copy beside the original | plan author (94 threat model) | 2026-12-08 |
| AR-94-19 | T-94-SC (94-19) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-20 | T-94-SC (94-20) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-21 | T-94-SC (94-21) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-22 | T-94-SC (94-22) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-23 | T-94-SC (94-23) | The plan claimed no new package entered Cargo.lock; commit 44da86af6 in fact added 7 crates transitively through reqwest gzip/brotli/deflate: async-compression 0.4.54, compression-codecs 0.4.49, compression-core 0.4.34, brotli 9.1.3, brotli-decompressor 6.4.0, alloc-stdlib 0.3.0, alloc-no-stdlib 3.0.0. All from the crates.io registry with checksums pinned in Cargo.lock; standard reqwest compression dependencies. Accepted with the real list. | user (secure-phase 2026-12-08) | 2026-12-08 |
| AR-94-24 | T-94-SC (94-24) | removals only; `pnpm install --frozen-lockfile` proves the lockfile and package.json agree with no added package | plan author (94 threat model) | 2026-12-08 |
| AR-94-25 | T-94-SC (94-25) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-26 | T-94-74 | every non-browser stack is blocked (debug Probes A-G) and the old hidden-window arm cannot send a server action, so no fallback could pass; the live proof is 94-29's dev smoke (library POST) and 94-32 item 2 (the reveal), and a block there routes to /gsd-debug with the user-agent lever named | plan author (94 threat model) | 2026-12-08 |
| AR-94-27 | T-94-SC (94-26) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-28 | T-94-SC (94-27) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-29 | T-94-SC (94-28) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-30 | T-94-SC (94-29) | no new dependency | plan author (94 threat model) | 2026-12-08 |
| AR-94-31 | T-94-SC (94-30) | no package change | plan author (94 threat model) | 2026-12-08 |
| AR-94-32 | T-94-SC (94-31) | `pnpm install --frozen-lockfile` only; no new package | plan author (94 threat model) | 2026-12-08 |
| AR-94-33 | T-94-SC (94-32) | no package change | plan author (94 threat model) | 2026-12-08 |
| AR-94-34 | T-94-SC (94-33) | no dependency is added or changed | plan author (94 threat model) | 2026-12-08 |
| AR-94-35 | T-94-SC (94-34) | no dependency is added or changed | plan author (94 threat model) | 2026-12-08 |
| AR-94-36 | T-94-85 | it names the store only (`Humble Bundle`), never the account name or any session value | plan author (94 threat model) | 2026-12-08 |
| AR-94-37 | T-94-SC (94-35) | no dependency is added or changed | plan author (94 threat model) | 2026-12-08 |
| AR-94-38 | T-94-SC (94-36) | no dependency is added or changed; the bump changes the version string only | plan author (94 threat model) | 2026-12-08 |
| AR-94-39 | T-94-SC (94-37) | no dependency is added or changed | plan author (94 threat model) | 2026-12-08 |

---

## Audit Notes (non-blocking, not registered threats)

- **T-94-31:** expiry notifications use `t_unescaped` instead of the escaping `t` the plan named. This was a later deliberate decision (quick 261128-3qh), pinned by a test in `expiration_alerts.rs`. The plain-text OS sink is shown only by doc comments and the choice of notification plugin. Closed at low severity.
- **T-94-40 / WR-06:** the Rust dev vault is protected (`O_NOFOLLOW`, exclusive create then rename). The TypeScript dev vault (`src/backend/sidecar/devSecretVault.ts`) still uses check-then-write. It is dev-only, and the WR-06 review finding is still open.
- **T-94-78 / IN-08:** the sign-in probe's `decide` latches Expired without the not-signed-in guard that `latch_expired` has. The declared component, `flag_expired_and_push`, does carry the guard.
- **Still-open review findings that touch threats, for context:** WR-07 (the per-order SessionExpired arm in the sync is dead code), WR-01 (the reveal stamp is kept after a pre-post failure) and WR-03 (sign-in commits even when a secret write fails). They are tracked in 94-REVIEW-DISPOSITION.md.

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-08 | 130 | 130 | 0 | gsd-security-auditor (129 closed) + user acceptance of T-94-SC (94-23) |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-08
