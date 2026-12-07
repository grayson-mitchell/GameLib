---
phase: quick-261204-7jg
plan: 01
subsystem: sysinfo
tags: [dns, pci-ids, resolv-conf, ipv6, nix]
status: complete
requires: []
provides:
  - "Nameservers (Unconfigured / Unusable / Listed) and Nameservers::into_servers"
  - "zone-aware parse_resolv_conf(text, interface_index)"
  - "SystemTxtResolver::with_nameservers"
  - "unix interface_index over nix's safe if_nametoindex"
affects: [gamelib-info sysinfo GPU naming]
tech-stack:
  added: ["nix 0.31 (unix-only, feature net; already locked at 0.31.3)"]
  patterns: ["configuration outcome enum separating unconfigured from configured-but-unusable"]
key-files:
  created:
    - .planning/todos/completed/2026-11-26-a-scoped-ipv6-only-resolver-sends-pci-ids-lookups-to-loopback.md
  modified:
    - src-tauri/crates/gamelib-info/src/sysinfo/dns.rs
    - src-tauri/crates/gamelib-info/Cargo.toml
    - src-tauri/Cargo.lock
  deleted:
    - .planning/todos/pending/2026-11-26-a-scoped-ipv6-only-resolver-sends-pci-ids-lookups-to-loopback.md
decisions:
  - "A resolv.conf that lists nameservers of which none is usable answers TxtAnswer::Failed with no query; only an unconfigured system asks 127.0.0.1:53"
  - "A nameserver zone is the scope id: digits as written, an interface name through nix's safe if_nametoindex (unix only)"
metrics:
  completed: 2026-12-04
commits: 3
plan_head_before: 37a22d504
plan_head_after: f5615f87c479b644c590bbbb84b9c21352fdc8df
actuals:
  tokens: 6400
  tasks: 3
  commits: 3
---

# Quick 261204-7jg: zone-scoped resolver Summary

`parse_resolv_conf` now applies a `%zone` as the IPv6 scope id (digits as written, interface names through nix's
safe `if_nametoindex` on unix) and answers a three-way `Nameservers`, so a zone-scoped-only machine asks its real
resolver and a configuration with no usable resolver answers `Failed` instead of querying loopback.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 (tracer) | `eb4c54e4e` | fix(quick-261204-7jg): nameservers listed but unusable no longer send pci.ids lookups to loopback |
| 2 | `fe3c0949b` | feat(quick-261204-7jg): a zone-scoped nameserver is asked on its interface |
| 3 | `f5615f87c` | docs(quick-261204-7jg): close the zone-scoped resolver todo |

Base: `37a22d504` (siblings 7jd/7je/7jf had landed; the plan was measured at `f0fcd3993`). `git rev-list --count
37a22d504..HEAD` = 3.

## Measured results (Windows desk, rustc 1.98.1, clippy +1.99.1)

| Check | Step 0 (at 37a22d504) | After |
| ----- | --------------------- | ----- |
| `cargo test -p gamelib-info --lib sysinfo::dns` | 20 passed, 0 failed | 25 passed, 0 failed |
| `cargo test -p gamelib-info --test golden_sysinfo` | 4 passed | 4 passed |
| `cargo test -p gamelib-info --no-fail-fast` (whole crate) | 456 passed, 0 failed | 461 passed, 0 failed |
| `cargo fmt -p gamelib-info --check` | exit 0 | exit 0 |
| `cargo +1.99.1 clippy -p gamelib-info --all-targets` lines naming gamelib-info | 0 (exit 0) | 0 (exit 0) |
| non-comment `unsafe` lines in `dns.rs` | 3 | 3 |
| non-comment logging lines in `dns.rs` | 0 | 0 |
| `found.is_empty()` in `dns.rs` | 1 | 0 |
| `Cargo.lock` diff | - | `2 0`, zero `+name =` lines |

The re-measured baselines at `37a22d504` were identical to the planner's at `f0fcd3993`.

RED (Task 1, tests written before the implementation): compile failure, 23 errors — `E0433 cannot find type
'Nameservers'` x11, `E0061 this function takes 1 argument but 2 arguments were supplied` x6, `E0433 cannot find type
'SocketAddrV6'` x3, `E0599 no associated function ... 'with_nameservers'` x2, `E0425 cannot find type 'Ipv6Addr'` x1.

Lockfile: the two added lines are `"nix",` in gamelib-info's dependency list and `"memoffset",` in nix 0.31.3's
list. No `[[package]]` added, nothing removed.

## Verified by CI only (not on this desk)

`interface_index` (`#[cfg(unix)]`) and the two `#[cfg(unix)]` tests
`the_system_interface_lookup_knows_loopback_and_refuses_unknown_names` and
`a_zone_naming_a_real_interface_is_scoped_by_the_system_lookup` were NOT compiled or run here: the Windows desk cannot
build the unix arm. They are verified only by CI's macOS and ubuntu `rust-test.yml` legs (expected 27 dns tests there),
and the macOS leg's clippy ratchet. They were checked by eye against nix 0.31.3's source:
`if_nametoindex<P: ?Sized + NixPath>(name: &P) -> Result<c_uint>` (`src/net/if_.rs:18`), `impl NixPath for str`
(`src/lib.rs:259`), the `net` module behind the `net` feature (`src/lib.rs:132-144`). No `as` cast is written.

## Deviations from Plan

1. **[Rule 1 - Bug] clippy `type_complexity` in a new test.** The first GREEN clippy run reported one warning at the
   `listed_nameservers_none_usable_are_unusable_not_unconfigured` case table
   (`[(&str, &dyn Fn(&str) -> Option<u32>); 7]`). Fixed with a local `type Lookup<'a>` alias before the Task 1 commit;
   clippy then reported 0. Same commit `eb4c54e4e`.
2. **Test-shape detail.** The unix tests use a `#[cfg(unix)] fn loopback() -> &'static str` helper rather than a
   `let` per test; behaviour is as specified. The numeric-zone/named-zone test additionally records the names the
   lookup receives and asserts exactly `["en0"]`.
3. **Base commit.** Gates measured against `37a22d504` instead of `f0fcd3993`, as the orchestrator instructed.

## Graph

`graphify update .` exit 0: "Rebuilt: 49222 nodes, 139009 edges, 1355 communities". `graphify-out/` is gitignored, so
nothing to commit.

## Known Stubs

None.

## Threat Flags

None. No new surface beyond the plan's threat model (the interface-name C call is T-261204-7jg-02, through nix's safe
wrapper).

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-info/src/sysinfo/dns.rs, src-tauri/crates/gamelib-info/Cargo.toml,
  .planning/todos/completed/2026-11-26-a-scoped-ipv6-only-resolver-sends-pci-ids-lookups-to-loopback.md
- GONE: .planning/todos/pending/2026-11-26-a-scoped-ipv6-only-resolver-sends-pci-ids-lookups-to-loopback.md
- FOUND commits: eb4c54e4e, fe3c0949b, f5615f87c
- User files `boot_bounds.rs` and `steamLoginPollLifecycle.test.tsx` still ` M`, unstaged.
