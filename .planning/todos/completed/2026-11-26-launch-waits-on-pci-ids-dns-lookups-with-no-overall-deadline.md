---
created: 2026-11-26T13:00:00.000Z
title: "A launch waits on the pci.ids DNS lookups with no overall deadline"
area: launch
files:
  - src-tauri/crates/gamelib-info/src/sysinfo/dns.rs:325-340,371-395 (LOOKUP_TIMEOUT and PER_SERVER_TIMEOUT, no overall bound)
  - src-tauri/crates/gamelib-info/src/sysinfo/pci_ids.rs:136-168 (the serial per-name lookups)
  - src-tauri/crates/gamelib-launch/src/prepare/deps.rs:246-251 (system_info_text awaits get_system_info)
severity: medium
platform: any
ready: code
---

## Problem

`prepare_launch` awaits `system_info_text()` before it returns, and that read runs one lookup per name serially: with
sub-ids a GPU costs a sub-key lookup, a plain-key lookup and a vendor lookup. Each is bounded at `LOOKUP_TIMEOUT` (5 s),
and a black-holed resolver (a firewall dropping UDP/53, a captive network) reaches the bound every time, so one GPU can
hold the launch for about 15 s and two GPUs for 30 s. The per-server 2 s across three servers is 6 s, so the third
server never gets its slot. `ServerFailed` results are not remembered, so every fresh process repeats this. After the
read the GPU list is cached in memory for the life of the process, so a first read with no network leaves the GPU list
empty and `steamDeckInfo` at `isDeck:false` until restart.

Found by 88.1-REVIEW.md WR-03, confirmed by 88.1-VERIFICATION.md (by reading the code: a black-holed resolver can hold a
launch for several seconds per GPU; a warning, not a correctness gap).

## Solution

Put one deadline over the whole GPU naming step (for example 5 s total in `populate_device_and_vendor_name`, falling
back to the names already cached), and do not cache a `SystemInformation` whose GPU list was emptied by a resolver
failure (return it, but skip `cached = Some(...)` so the next read retries).

## Resolution (quick 261129-21s, 2026-11-29)

**Cause:** each serial `pci.ids` lookup had only its own 5 s bound (`dns::LOOKUP_TIMEOUT`), so a black-holed resolver
held a launch about 15 s per GPU, and `SystemInfoCache` kept every read, including one whose GPU list a resolver
failure had emptied.

**Change:** `pci_ids::NAMING_TIMEOUT` (5 s) is taken once at the start of the GPU naming step and bounds every GPU's
device and vendor lookups together. After it nothing is sent to DNS, and names already in the two 7-day caches still
name their GPU. `TxtResolver::lookup_answer` (`TxtAnswer::Found | NoAnswer | Failed`) tells a failed resolver from a
definite no-answer; `lookup` keeps its contract, and the default `lookup_answer` maps `None` to `NoAnswer`, so the
golden's `ScriptedTxt` is untouched. `NamedGpus.complete` flows through `ProbeParts::gpu_names_complete` to
`SystemInfoCache::get_keeping`, which answers an incomplete read (to its caller and every waiter) but does not keep it,
so the next `cache=true` read retries. `get` keeps its signature and always keeps. The `pci.ids` sub-id write-back is
guarded. A lookup that answers at its first poll needs no timer, because the sysinfo golden runs on a current-thread
runtime built without a time driver.

**Decisions:** "incomplete" means at least one GPU was dropped because a name `Failed` and neither of its names was a
definite `NoAnswer`. A GPU `pci.ids` has no name for (NXDOMAIN, no TXT, an empty answer) is dropped whatever the
network does, so that read is still kept: being offline or owning a GPU `pci.ids` does not know must not re-probe on
every launch (that would undo debug/gog-spawn-reduction fix 3). The plain name is saved under the sub-id key only after
a definite no-answer for the sub-id key, because the deadline makes cut-off sub-id lookups common for the second and
later GPUs. Deliberately left alone: `PER_SERVER_TIMEOUT`, `MAX_SERVERS`, not saving a `Failed` result across
processes, and no new log line (a failed lookup logs nothing, prohibition 1). No `deltas.json` entry, because no golden
case scripts a resolver failure.

**Verification:** unit tests `a_resolver_that_never_answers_holds_the_naming_step_for_one_bound`,
`a_failed_lookup_drops_the_gpu_and_marks_the_naming_incomplete`,
`a_failed_sub_id_lookup_is_not_written_back_but_a_missing_one_is`, `cached_names_still_name_a_gpu_after_the_deadline`,
`a_definite_no_answer_keeps_the_naming_complete_beside_a_failed_lookup` (`pci_ids.rs`), `a_read_that_is_not_kept_is_answered_and_the_next_read_fetches_again`,
`a_forced_read_that_is_not_kept_does_not_replace_the_kept_value`, `a_waiter_on_a_read_that_is_not_kept_gets_its_value`
(`cache.rs`) and `lookup_answer_tells_a_failed_resolver_from_a_definite_no_answer` (`dns.rs`). Windows `gamelib-info
--lib sysinfo`: 56 passed before, 65 after. `--test golden_sysinfo`: 3 passed before and after, with no fixture,
`deltas.json` or `tests/` change. `cargo check --workspace --all-targets` green, rustfmt clean, clippy cites no
sysinfo file. Commits `df22856ab` (deadline, `lookup_answer`, not-kept read) and `7ec80808b` (write-back guard and edge
tests). No live launch behind a firewall that drops UDP/53 was run: the bound is proved by the unit tests with a short
bound and a resolver that never answers, not on a firewalled machine. The `rust-test.yml` run of
`cargo test -p gamelib-info` on its other OS legs is owed to CI.
