---
created: 2026-11-29T18:00:00.000Z
title: "A 32 Mach-O verdict overwrites an entry already verified as 64 because the handler does not re-run the check-needed gate"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
  - src-tauri/crates/gamelib-steamlib/src/sink.rs
found_by: '89-01 recorded it (`poll_events--macArchVerdict-32-already-verified`); 89-21 filed it.'
---

## Problem

The poll's `macArchVerdict` event applies its verdict without asking `macArchCheckNeeded` again, so a `32` verdict for an entry whose `steam_metadata` already says `mac_arch: '64'` and `mac_arch_verified: true` replaces it. Only a race between two probes reaches this, because the check-needed gate runs before the probe starts.

## Copied, not fixed (D-20)

`Owner::apply_mac_arch_verdict` applies the verdict unconditionally, as the golden records.

## Fix

Re-evaluate `mac_arch_check_needed` inside the verdict op (under the same lock) and refuse a verdict for a verified entry. Record a golden case first.

## Resolution (2026-12-04)

Closed by quick 261204-9na (commits e4438acc3 for the RED golden expectation, 0005945b3 for the fix and 281fdf15b
for the pins).

- The fix. `apply_mac_arch_verdict` takes `Inner::mac_arch_op` (a new `Mutex<()>`, taken before `state` and never
  while it is held) into a named guard and holds it from its metadata read to its return. It refuses a verdict when
  the arch is already settled (verified, or a Mach-O '32'): nothing is written, pushed, reported or framed, one line
  containing `was refused` is logged, and the reply is the current `rev` and the entry as held. The gate's metadata
  half is now one private helper (`arch_settled`) shared with `mac_arch_check_needed`, whose truth table is
  unchanged. The source/platform half is not re-read, because a verdict carries no source and the host cannot change.
- The refusal lives in the op, so all three callers get it: the poll sink's `MacArchVerdict` arm, the
  `steamlib_mac_arch` verdict op the TS calls, and the shell's `verify_flipped_native`. `sink.rs` is unchanged although
  this todo named it. A grep confirmed no `OwnerHost` callback calls a Mac arch op, so holding the lock while
  `edit_existing` delivers the effects cannot re-enter it.
- The golden. `poll_events--macArchVerdict-32-already-verified` is untouched, as are the other 61 recordings,
  `cases.json` and both MANIFESTs. Its changed expectation is the named refusal delta in
  `golden/poll_events/deltas.json`, recorded and committed RED before the fix: for an applied `macArchVerdict` step
  whose recorded metadata before it is settled, the replay expects the recorded entry before the step, no emits, no
  frames, no reports, the same `rev` and persist count, and unchanged library and metadata bytes. The guard pins
  `deltas.json` to `TRUNCATION_DELTAS`, `REPLY_DELTAS` and `REFUSAL_DELTAS`, disjoint. golden/mac_arch (31 cases) and
  the 9 other recorded verdicts replay unchanged, and a curated known-fix '32' still does not settle the arch.
- RED at HEAD: `poll_events--macArchVerdict-32-already-verified: step 0: entry` (the owner held `mac_arch: "32"`), and
  the `field_groups` Mac arch property at `round 5 op 0: a verdict for a settled arch changed mac_arch`.
- The pins. `a_verdict_for_an_arch_already_settled_is_refused` (four refused rows and a known-fix control),
  `racing_verdicts_for_one_app_apply_exactly_once_under_the_verdict_lock` (eight threads on one Barrier, one winner,
  seven refusals), and a wire step in `the_mac_arch_ops_check_judge_and_seed`. Mutation M2 (the early return deleted)
  failed all three. Mutation M1 (the guard dropped at once) failed the race pin in 5 of 5 runs.
- No TS twin. 89-19 deleted the TS gate and verdict write, and `steamLibPortComplete.test.ts` forbids both TS names.
  The TS caller `verifyMacArchGroundTruth` ignores the verdict op's reply, so no TS file changed.
- What remains. The seed-side race is filed as
  `2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md`. The two related `ready: blocked` todos are
  unchanged: `2026-11-29-mac-arch-32-verdict-prompts-i386-recovery-for-an-app-with-no-library-entry` (an absent-entry
  verdict whose metadata is already settled is now refused as well) and
  `2026-11-29-steam-metadata-read-modify-write-by-the-ts-can-erase-a-mac-arch-verdict`.
