---
created: 2026-12-03T18:46:31.000Z
title: "A known-fix '32' seed writes over a Mach-O verdict that landed after the TS read the metadata"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
  - src/backend/storeManagers/steam/macArchKnownFix.ts
found_by: 'quick 261204-9na planning'
---

## Problem

The TS computes `saysMac32` from its own metadata read: `knownFixSaysMac32` (`macArchKnownFix.ts`) returns false when
the entry is already `mac_arch_verified`. It then calls the seed op, and `seed_known_fix(app_id, true)` (`mac_arch.rs`,
the `says_mac32` branch) checks only whether the app is already seeded (`mac_arch: '32'` with
`mac_arch_source: 'known-fix'`), never `mac_arch_verified`. So a Mach-O verdict that lands between the TS read and the
op is overwritten with `mac_arch: '32'` and `mac_arch_source: 'known-fix'`, `mac_arch_verified: true` is kept, and
`'32'` is propagated to the library entry. The check gate then never asks again, because the arch reads as verified.

Quick 261204-9na closed the verdict-side race (`apply_mac_arch_verdict` refuses a verdict for a settled arch under
`Inner::mac_arch_op`), but the seed op does not take that lock and does not re-check.

## Fix

Refuse `says_mac32` in the Rust op when the metadata is verified, re-read under `mac_arch_op`, so the seed and a
verdict cannot interleave. Record a golden case first.

## Resolution (2026-12-04)

Closed by quick 261204-bjv (commits 4cac15269 for the RED golden expectation, c4b70aa59 for the fix and 09bb3224c
for the pins).

- The fix. `seed_known_fix` takes `Inner::mac_arch_op` (9na's lock) into a named guard as its first statement and
  holds it from before its metadata read to its return, on both the hint and the retraction branch. It refuses a hint
  when `steam_metadata` holds `mac_arch_verified: true`: nothing is written or pushed, one line containing
  `known-fix seed was refused` is logged, and the reply is the current `rev` and the entry as held. The verified check
  runs before the seeded check, so a verified known-fix '32' (the shape this bug left behind) is refused with the log
  line too. Only the verified term is re-read, not the verdict side's `arch_settled`, because it is the one metadata
  term of the TS's `knownFixSaysMac32`: the op now answers exactly as a fresh TS read would. Holding the lock on the
  retraction branch also closes that branch's own read-to-write window (a verdict landing between its `!verified`
  read and its writes would have left a verified flag over `'unknown'`). The no-reentry grep lists only `sink.rs`,
  `dispatch.rs`, `steamsvc_dispatch.rs`, `mac_arch.rs` and the `lib.rs` doc line, none inside an `impl OwnerHost`,
  so holding the lock while `edit_existing` delivers the effects cannot re-enter it. The `mac_arch_op` doc comment in
  `owner.rs` now names both holders.
- The golden. No recording, MANIFEST or `deltas.json` changed, and golden/mac_arch has no `deltas.json`. A second
  replay of every golden/mac_arch case gives the seed the TS's answer without its verified term, as a read taken
  before a verdict would, and expects every recording unchanged. `STALE_SEED_CASES` names
  `mac_arch--seed-known-fix-verified-no-write`, whose verified '64'/macho before-state is the race's, and the replay
  fails if the set of cases whose stale answer differs is anything else. RED at ec35e9c87:
  `mac_arch--seed-known-fix-verified-no-write (stale seed read): step 0: entry` (the owner pushed `mac_arch: "32"`),
  and the `field_groups` Mac arch property at `round 10 op 2: a seed over a verified arch changed mac_arch`. After
  the fix the stale replay reports `compared 31, raced 1`, and the fresh-read replay (31 cases) and golden/poll_events
  (62) replay unchanged.
- The pins. `a_known_fix_seed_for_a_verified_arch_is_refused` (three refused rows: verified '64'/macho, '32'/macho
  and '32'/known-fix; and two controls: an absent entry seeds, no hint over a verified arch retracts nothing),
  `a_seed_and_a_verdict_released_together_end_on_the_verdicts_arch` (64 rounds on one Barrier, alternating the hint
  arm and the retraction arm against a '64' verdict), a wire step in `the_mac_arch_ops_check_judge_and_seed`, and the
  property's seed arm with a counter proving it met a verified arch. Mutation M2 (the refusal deleted) failed all five:
  the stale replay, the refusal table, the race pin (round 0, a hint arm), the dispatch test and the property.
  Mutation M1 (the guard dropped at once) failed the race pin in 4 of 5 runs, once on the hint arm (round 20: the
  entry held '32' over '64' metadata) and three times on the retraction arm (rounds 7, 15, 15: metadata `'unknown'`
  with `macho`, verified).
- No TS change. `seedMacArchFromKnownFix` awaits the op through `callAndApplyMacArch`, which applies the reply entry
  to its mirror, so a refusal leaves the verdict's arch there. `macArchKnownFix.ts` was read, not edited.
- What remains. The two related `ready: blocked` todos are unchanged:
  `2026-11-29-steam-metadata-read-modify-write-by-the-ts-can-erase-a-mac-arch-verdict` and
  `2026-11-29-mac-arch-32-verdict-prompts-i386-recovery-for-an-app-with-no-library-entry`.
