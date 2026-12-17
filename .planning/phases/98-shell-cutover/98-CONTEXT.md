# Phase 98: Shell cutover - Context

**Gathered:** 2026-12-17
**Status:** Ready for planning

<domain>
## Phase Boundary

GameLib runs with no Node sidecar (RET-01, RET-04). `gamelib://` links, single-instance handling, quit and
boot move to Rust, every remaining `src/backend/sidecar/` registration is replaced or deleted, and dev
builds stop prompting for the Keychain with the dev-vault compiled out of release builds.

Success criteria are ROADMAP § "Phase 98: Shell cutover" (SC1 to SC4), read with D-04 (what "opens the
right screen" means) and D-12 (which live checks are owed where).

Out of scope:
- Phase 99: deleting `src/backend`, the SEA build, the backend jest project and the sidecar CI steps;
  packaged builds without Node; the update-from-previous-release test (which now also takes D-12).
- Phase 101: Steam Verify & Move install (see D-13).
- New link types (D-04).

</domain>

<decisions>
## Implementation Decisions

### Quit
- **D-01 (download prompt stays, text becomes true):** Quitting while a download is running still asks
  first, but the sentence says the download resumes on the next start (Phase 93 made that true), for
  example "A download is in progress. It will pick up where it left off next time." The current
  `gamelib:box.quit.download` text ("Quitting GameLib stops it") is replaced.
- **D-02 (running game: two choices, as today):** With a game running, the dialog offers stay, or quit and
  end the game. The named / several / unnamed sentences from `quitHandler.ts` carry over. No "quit, keep
  playing" button and no hide-until-the-game-exits behaviour.
- **D-03 (one quit path):** The app menu, window close (when exit-to-tray does not apply), tray Quit and
  Ctrl+Q all go through the same Rust quit path. Bridge hosting asks with its existing text. The
  fail-closed reads stay: a failed game-running or hosting read asks, `cancelId` is the safe "No", and a
  dismissal is "No".

### Links
- **D-04 (launch links only):** No new link type. SC1's "opens the right screen" means today's outcomes: an
  installed game launches, and an uninstalled one gets the "Install it?" prompt leading to the install
  dialog, both warm and cold start. There is no `gamelib://game` or other navigation link.
- **D-05 (unknown game is visible):** A link to a game that is not in the library brings GameLib forward
  with a message along the lines of "Couldn't find that game in your library". Today it only logs. A
  `--no-gui` (Steam shortcut) launch shows the message too and exits when it is dismissed.
- **D-06 (link-supplied args and altExe kept, with the confirm):** Same rules as `protocol.ts` today: `altExe`
  must resolve inside the game's install folder, `-`-prefixed args are dropped for gog, the dialog shows
  the exact executable and arguments with unsafe characters escaped, and the default, Escape and dismissal
  answer is "Don't launch". Declining means no launch at all. A Steam title never receives them.
- **D-07 (the rest of link behaviour is unchanged):** `gui=false`, `hideWindowOnProtocolLaunch` applying to
  cold-start links only, loading installed state before a cold-start lookup, and the `--no-gui` auto-exit
  when a launch ends with no game session (but not while an in-app dialog is on screen) all carry over.

### Features only the sidecar serves
- **D-08 (these four are ported):** The startup release check and changelog modal, the user-selectable
  login background artwork, the Linux Snap warning, and the Reset GameLib action are ported to Rust as
  they work today. None is dropped.
- **D-09 (drop rule for anything else):** Port by default. If some other minor feature proves
  disproportionately hard to port, the planner may drop it without asking first, and lists every such
  drop in the plan and in the phase summary. This does not reach the four in D-08, anything in the
  success criteria, or core flows (sign-in, library, install, launch, settings).
- **D-10 (dead surface is deleted):** Electron-only leftovers with no behaviour (for example
  `getWebviewPreloadPath`, which returns `''`) are deleted, not ported, as are the SC4 leftovers.

### Live gate
- **D-11 (one gate at the end, Mac by hand):** One operator live gate on the final tree, after the last
  sub-phase. Sub-phases close on tests and CI, with no early smoke. The operator tests on the Mac only,
  on `pnpm tauri:dev` plus one local packaged build. Windows and Linux link, single-instance and quit
  paths are covered by CI, and their live checks are added to the existing Phase 99 Windows/Linux live
  checks.
- **D-12 (upgrade check moves to Phase 99):** Check 4 of the Phase 93 live-checks todo ("the finished list
  survives an upgrade", which needs two signed builds) is not run at the 98 gate. It joins Phase 99's
  signed update-from-previous-release test. Checks 1, 2, 3, 5, 6 and the todo's "Also check" items stay at
  the 98 gate. A plan in this phase re-homes check 4 in the todo so it is not lost.

### Split and scope (operator, 2026-12-17, at plan time)
- **Split approved:** the phase runs as 98 / 98.1 / 98.2 / 98.3 / 98.4 / 98.5 in strict sequence, per the
  table in `98-RESEARCH.md`; ROADMAP holds each sub-phase's goal and success criteria. The sidecar keeps
  running until 98.5.
- **D-13 (Steam Move and Verify are ported as they are):** 98.3 ports today's Move stub and bridge-DLL-only
  Verify unchanged. Phase 101 replaces them with the real Verify and Move. They are not dropped or hidden.

### Carried forward (locked in earlier phases; not re-asked)
- **Measure, then split** (96 D-01, 97 D-01): the first planner pass sizes the phase. Over about 15 plans,
  the planner proposes a 98 family (98, 98.1, ...) in strict sequence sharing this CONTEXT.md, and the
  operator approves the split before execution. Retired schedule rows are dated by the sub-phase that
  deletes them.
- **Deletion discipline** (97 D-03): a raw importer pass and a row census before each deletion plan; rows
  follow their last caller.
- **Record, then port, then delete**, with goldens recorded from the real TS before each port. Rust never
  calls TS (95 D-03).
- **The bridge install and maintenance drivers are deleted here** (96.4 D-964-01, 97 D-03), with the
  download hand-off (93-14).
- **`processShortcut` (ctrl+q/k/j/l) goes with the quit path in this phase** (94 D-27).
- Standing rules: fix quirks during the port; no back-compat or migration code (no users yet).

### Claude's Discretion
- Crate and module layout for the Rust router, link handler, quit path and boot sequence, and the order in
  which registrations are cut over.
- How the dev vault is cfg-gated out of release builds. Rust already gates it at runtime (env var plus
  `tauri::is_dev()`); SC3 needs it absent from the release binary, and the TS `devSecretVault` currently
  owns creating the 0600 file.
- What replaces `processGuards` and the dead-sidecar dialog (panic and boot-failure handling in a
  single-process app).
- How `processShortcut`'s four hotkeys are served (renderer-side or a Rust command), behaviour unchanged.
- Exact wording of the D-01 and D-05 strings, through the existing i18n catalogues.

### Folded Todos
- `.planning/todos/pending/2026-12-17-phase-93-download-queue-live-checks.md`: the Rust download queue's live
  checks, parked for this gate (minus check 4, see D-12). It also carries code this phase inherits: delete
  `downloads_handoff.rs`, `downloadHandOff.ts`, both hand-off frames, the `downloads_run_settled` op and the
  `BridgeHandOff` port; keep serving the queue's 32-bit reinstall offer (`gogMacArchVerdict`) from whatever
  replaces its sidecar listener; retire the 14 channels it lists from both sides.
- `.planning/todos/pending/2026-12-17-retire-fifteen-orphaned-sidecar-to-rust-channels.md`: 15 sidecar-to-Rust
  channels with no TS caller since 92.3. Delete the wire; keep the in-process function where a Rust caller
  uses it.
- `.planning/todos/pending/2026-12-17-retire-the-dead-sidecar-presence-hooks.md`: presence hooks no runner
  defines; every Play and game exit still round-trips to the sidecar to be answered `false`.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Phase scope
- `.planning/ROADMAP.md` § "Phase 98: Shell cutover" and § "Phase 99: Sidecar deletion": goal, success
  criteria, and the boundary with 99.
- `.planning/REQUIREMENTS-v0.11.md`: RET-01, RET-04 (and RET-02, RET-03 for what is left to 99).

### Prior decisions that hand work to this phase
- `.planning/phases/93-download-manager/93-CONTEXT.md`: D-08/D-09 (live checks parked here), D-01/D-02 (queue
  state across quit and restart).
- `.planning/phases/94-humble-bundle-and-shortcuts/94-CONTEXT.md`: D-18 (Rust owns the Humble secrets), D-27
  (`processShortcut` deleted here with the quit path).
- `.planning/phases/96.4-bridge-launch-cutover-ts-deletion-and-live-gate/96.4-CONTEXT.md`: D-964-01 (drivers
  dated 98), D-964-07 (`wineserver -k` quit drain).
- `.planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-CONTEXT.md`: D-01, D-03 (split and
  dating rules), D-14, D-15 (TS pre-step and prefetch edits that land in the 98 router and drivers).

### Project skills
- `Skill("gamelib-conventions")`: the Rust shutdown contract (`gamelib-proc`, Registrant,
  `ExitBudget::DEFAULT`), the sidecar exit contract, fake-HOME isolation, UAT item shape.
- `Skill("spike-findings-gamelib")`: the Rust/Tauri rearchitecture references (sidecar, preload seam, login
  webview, store embed, SEA addons).

</canonical_refs>

<code_context>
## Existing Code Insights

### Scale
- About 61k lines of non-test TS remain under `src/backend/` (2026-12-17), and `src/backend/sidecar/` has 15
  `*Registration.ts` files. SC4's "all remaining `sidecar/` registrations" covers far more than links, quit
  and boot: settings, dialogs, shell/files, clipboard, game details, install/launch entry points, store
  embed, OAuth/login seams and app-shell. Size from the registrations, not from the phase title.

### What exists in Rust
- `src-tauri/src/single_instance.rs`: deep-link validation, single-instance socket (Unix) and mutex + named
  pipe (Windows), payload building. Today it forwards to the sidecar.
- `src-tauri/src/tray.rs`: quit routing and the close-hides-to-tray decision.
- `src-tauri/src/sidecar.rs`, `rust_dispatch.rs`, `shell_state.rs`: the spawn, the RPC wire and the hooks that go
  away or shrink.
- `src-tauri/src/info_secrets.rs`, `steam_secrets.rs`, `humble_secrets.rs`: keyring and dev-vault secret
  sources, gated at runtime.
- `gamelib_core::shutdown::global()` and `ExitBudget::DEFAULT`: the exit contract the Rust quit path uses.

### TS that defines today's behaviour
- `src/backend/protocol.ts` (461 lines): link parsing, cold-start detection, confirm dialog, `--no-gui` exit.
- `src/backend/quitHandler.ts` (313 lines): what is read before asking, the sentences, the teardown order
  (queue told it is quitting before anything is killed).
- `src/backend/sidecar/bootstrap.ts` (2,136 lines): the TS boot sequence.
- `src/backend/sidecar/processGuards.ts`, `devSecretVault.ts`.
- `src/backend/sidecar/appShellFlowRegistration.ts`: `processShortcut`, release check, changelog, login
  background and other app-shell handlers.

### Established patterns
- Per-domain crates with dispatch files in `src-tauri/src/*_dispatch.rs`, each op holding a Registrant.
- Schedule tests in `src/backend/__tests__/` date every surviving shim and channel; IPC changes run
  `pnpm gen:ipc-contract` and `pnpm check:ipc-contract`.
- `tauri dev` does not rebuild the sidecar; dev launch is `pnpm tauri:dev`.

</code_context>

<specifics>
## Specific Ideas

- Quit during a download: "A download is in progress. It will pick up where it left off next time."
- Unknown-game link: "Couldn't find that game in your library."

</specifics>

<deferred>
## Deferred Ideas

- A `gamelib://game` link that opens a game's page without launching it. Offered and declined for this phase
  (D-04).

### Reviewed Todos (not folded)
- `2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-{linux,windows}.md` and
  `2026-12-11-live-check-move-over-a-folder-holding-another-stores-install.md`: Phase 99 live checks.
- The remaining `todo.match-phase` hits matched on generic keywords (launch, app, window, phase) and are
  store, launch or test bugs outside the shell cutover.

</deferred>

---

*Phase: 98-shell-cutover*
*Context gathered: 2026-12-17*
