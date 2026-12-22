# Phase 99: Sidecar deletion - Context

**Gathered:** 2026-12-23
**Status:** Ready for planning

<domain>
## Phase Boundary

GameLib ships and updates with no Node runtime, and a gate keeps it that way. Success criteria are ROADMAP §
"Phase 99: Sidecar deletion". Requirements: RET-02, RET-03.
Also stale, per research: `promote-updater-feed.yml` has run once (v0.8.0), and 91-UAT test 5 (91.2 D-44) passed
on 2026-12-08. Where this file and 99-RESEARCH.md differ on current code, the research is newer.

Node stays a developer tool (vite, jest, `meta/` scripts). "No Node" is about what ships, plus the deleted
backend, SEA build, backend jest project, `smoke:sidecar` and sidecar CI steps.

Out of scope: new features, Phase 100 (game page) and Phase 101 (Steam Verify & Move).

</domain>

<decisions>
## Implementation Decisions

### Update test
Amended 2026-12-23 after research: neither v0.15.6 nor `main` calls the updater (the plugin is only registered,
and the renderer has no `updater` permission), so no v0.15.6 install can update itself. Operator decision.
- **D-09 (update check is built here):** Phase 99 adds the code that checks for and installs an update, shipped in
  **0.16.0**. It is in scope despite "no new features".
- **D-01 (carry-over, amended):** Install 0.16.0 by hand **over the v0.15.6 draft** (the last build with the
  sidecar) and check that credentials and settings carry over. It does not start from the published v0.8.0.
- **D-02 (real feed, amended):** **0.16.0 and then 0.16.1 are both published for real**. The auto-update proven is
  0.16.0 → 0.16.1 through the `updater` release's `latest.json`, moved by `promote-updater-feed.yml`. No separate
  test feed. An update from a sidecar build is not proven, by choice. — **Reversibility:** costly — published
  releases and a moved feed are public; undoing means unpublishing and re-uploading the old manifest.
- **D-03 (all three OSes):** The operator runs the live update by hand on macOS (signed and notarized), Windows
  (installer updater) and Linux (AppImage). The finished-download-list check (98 D-12) runs on the same builds.

### Windows and Linux live checks
- **D-04 (pass bar, triage like 98.5):** The update test and the packaging criteria must pass. Any other failed
  live check becomes a todo accepted as an open gap, unless it loses data or blocks launching.
- **D-05 (cannot be run):** A check that needs something not to hand (for example gamescope or umu-run, a GOG
  version 1 title, an EA or Ubisoft installer title) is recorded as not run, keeps a todo saying what it needs,
  and does not block the phase.

### Test gates
- **D-06 (move live gates):** Tests under `src/backend` that guard something that still exists (for example the
  release workflow, fake-HOME isolation, the IPC contract) move to `meta/` or the frontend project.
  Port-tracking tests are deleted. The plan lists every one, with its fate and why.
- **D-07 (return gate covers packages):** `nodeRetired.test.ts` checks the source tree and config, **and** each
  release job inspects its built package and fails on a Node runtime or sidecar binary.

### Extra debt
- **D-08:** Only the EA/Ubisoft installer signature check is folded in (below). The Windows move progress and
  GOG version 1 `/ProductId` bugs stay as todos.

### Claude's Discretion
- Plan split and deletion order; where each surviving gate lands; how the release jobs inspect each package
  format; how the package size delta is measured and recorded.
- The new release's version number and release branch mechanics (it must be higher than 0.15.6, see code
  context).
- The wording that replaces the CLAUDE.md sidecar convention with the Rust shutdown contract (SC5), including
  the `gamelib-conventions` skill text.

### Folded Todos
- `.planning/todos/completed/2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md`
  Research (2026-12-23): the signature check and stale-installer delete are **already implemented** (quick
  261220-gst). Do not plan implementation; only the Windows verification remains.
- `.planning/todos/pending/2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-windows.md` and
  `...-on-linux.md`: real-title launches.
- `.planning/todos/pending/2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md` and
  `.planning/todos/pending/2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md`.
- `.planning/todos/pending/2026-12-11-live-check-move-over-a-folder-holding-another-stores-install.md`.
- `.planning/todos/pending/2026-12-17-phase-99-finished-list-survives-an-upgrade.md`: runs inside the update test.

The live checks in this list follow D-04 and D-05.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Phase scope
- `.planning/ROADMAP.md` § "Phase 99: Sidecar deletion": goal, success criteria, research flag.
- `.planning/REQUIREMENTS-v0.11.md`: RET-02, RET-03.

### Boundary with Phase 98
- `.planning/phases/98-shell-cutover/98-CONTEXT.md`: D-11 (other-OS live checks land in 99), D-12 (upgrade
  check).
- `.planning/phases/98.5-shell-cutover-sidecar-off-ts-deletion-and-live-gate/98.5-CONTEXT.md`: what 98.5 left
  to 99.

### Checks and decisions handed to Phase 99
- `.planning/phases/88-launch-pipeline/88-VALIDATION.md` § "Phase 99 handoff (88.3)": launch items.
- `.planning/phases/85-store-host-config-and-versioned-migrations/85-CONTEXT.md` D-10: live Windows and Linux
  credential upgrade checks (RET-02).
- `.planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-CONTEXT.md` D-44 (91-UAT test 5,
  Windows legendary host check), D-54 (installer signature, `eos-overlay info` capture, declined-prefix check).
- `.planning/phases/92-gog-amazon-and-sideloaded-runners/92-CONTEXT.md` D-15: real Windows/Linux gogdl and nile
  output, GOG Windows UAC check.
- `.planning/phases/87-engine-wine-and-tools/87-CONTEXT.md` D-13: Linux wine-manager and runtimes downloads.
- Grep the other phase CONTEXT files (86, 89, 90, 91, 91.1, 94) for "Phase 99": they hand over more checks, and
  some may since be done. The planner builds one consolidated checklist from all of them.

### Release and conventions
- `.github/workflows/release-tauri.yml`, `.github/workflows/promote-updater-feed.yml`: build, draft and feed
  promotion.
- `Skill("gamelib-conventions")`: the sidecar exit contract (retired by SC5) and the Rust shutdown contract that
  replaces it.
- `Skill("spike-findings-gamelib")`: SEA build and Tauri rearchitecture references.

</canonical_refs>

<code_context>
## Existing Code Insights

Observed 2026-12-23.

- `src/backend` has 27 files outside `__tests__` (jest config and setup, `logger/`, `schemas.ts`, `testUtils/`,
  two small JSON/type files under `storeManagers/steam/`) and 150 files under test paths across the tree listed
  with it. Check importers in `src/common`, `src/frontend`, `src/preload` and `meta/` before deleting.
- Sidecar packaging still present: `externalBin: ["binaries/gamelib-sidecar"]` in `src-tauri/tauri.conf.json`,
  `build:sidecar`, `build:sidecar-sea`, `tauri:dev:packaged` and `smoke:sidecar` in `package.json`,
  `meta/buildSidecar.ts`, `meta/buildSidecarSea.ts`, `meta/sidecarStartupSmoke.cjs`, and steps in
  `release-tauri.yml` (including macOS signing of nested content), `test.yml` and `rust-test.yml`.
- `meta/releaseNeedles.cjs` is the existing "inspect the release binary and fail" pattern, a model for D-07.
- `src-tauri/src/sidecar_absent_proof.rs` holds the earlier sidecar-absent claims.
- **Versions:** `main` carries 0.11.0 in `tauri.conf.json`. v0.15.6 was built from `release/v0.15.6` with the
  version bumped there, so the new build must be versioned above 0.15.6 or the updater will not offer it.
- **Feed:** the `updater` release serves v0.8.0 (published 2026-10-01). v0.15.x releases are unpublished drafts.
- Releases are created with `prerelease: true`; publishing the draft is what triggers feed promotion.
- `.planning/todos/pending/2026-12-20-cargo-deny-fails-on-serde-json-advisories.md` may leave the supply-chain
  job red; SC4 is about `cargo test --workspace`.
- Windows releases are unsigned (`2026-09-14-windows-releases-ship-unsigned-...` todo); expect SmartScreen on
  the Windows run.

</code_context>

<specifics>
## Specific Ideas

No specific requirements beyond the decisions above.

</specifics>

<deferred>
## Deferred Ideas

### Reviewed Todos (not folded)
- `2026-12-12-windows-move-progress-bytes-and-eta-follow-one-file.md`: not chosen (D-08).
- `2026-12-12-gog-v1-setup-passes-the-language-as-productid.md`: not chosen (D-08).
- The other `todo.match-phase` hits matched on generic words and are unrelated to sidecar deletion.

</deferred>

---

*Phase: 99-sidecar-deletion*
*Context gathered: 2026-12-23*
