---
created: 2026-11-26T13:00:00.000Z
title: "A zone-scoped IPv6-only resolver sends the pci.ids lookups to loopback"
area: sysinfo
files:
  - src-tauri/crates/gamelib-info/src/sysinfo/dns.rs:227-238 (parse_resolv_conf drops fe80::1%en0-style addresses)
  - src-tauri/crates/gamelib-info/src/sysinfo/dns.rs:378-387 (SystemTxtResolver::lookup substitutes 127.0.0.1:53)
severity: minor
platform: any
ready: code
---

## Problem

`parse_resolv_conf` drops `fe80::1%en0`-style addresses (they fail `IpAddr::parse`), and `SystemTxtResolver::lookup`
then substitutes `127.0.0.1:53` when the list is empty. A machine whose only listed resolver is a zone-scoped
link-local address is sent to a loopback port nothing listens on, so every name fails with a connection-refused
`ServerFailed` and the GPU list comes out empty. Node's c-ares handled the scope.

Found by 88.1-REVIEW.md IN-02 (an info finding, not weighed by 88.1-VERIFICATION.md beyond the review text; none of it
affects a truth). Only a machine whose sole resolver is a zone-scoped link-local address is hit.

## Solution

Parse the zone (`SocketAddrV6::new(ip, 53, 0, scope_id)` with `if_nametoindex`), or distinguish "no `nameserver` lines"
(fall back to loopback) from "lines present but all skipped" (return `None` without querying).

## Resolution (2026-12-04)

Closed in quick 261204-7jg, taking both halves of the Solution: commits `eb4c54e4e` (the three outcomes) and `fe3c0949b`
(named zones on unix).

The zone is applied as the scope id. `parse_resolv_conf` reads `fe80::1%2` as scope 2 as written, and `fe80::1%en0`
through an interface lookup, which on unix is nix's `if_nametoindex`. The address becomes a `SocketAddrV6` on port 53.
An empty, zero or overflowing zone, a zone on an IPv4 address, an interface that does not exist and a word that is not
an address are each refused.

`parse_resolv_conf` now answers `Nameservers` rather than a list. `Unconfigured` (no file, no `nameserver` line carrying
an address) asks 127.0.0.1:53, as before and as the OS resolvers do. `Unusable` (lines carried addresses, none usable)
answers `TxtAnswer::Failed` before any socket is bound: a listed resolver of which none is usable never sends lookups to
loopback. `Listed` is the usable servers in order. `Failed`, not `NoAnswer`, because pci_ids then marks the naming
incomplete and does not record a definite no-answer, so a later run asks again once the network changes.

Windows is unchanged: `GetNetworkParams` lists IPv4 servers only, so no zone arises, and an empty list is still
`Unconfigured`.

D-20: there is no TS twin, and no golden drives `SystemTxtResolver` (the sysinfo golden scripts its resolver), so no
delta is recorded.

The nix choice: `if_nametoindex` is a safe wrapper, so gamelib-info adds no unsafe code (the unsafe code-line count in
`dns.rs` stays 3, all in the Windows walk). nix 0.31.3 (through gilrs-core) and memoffset 0.9.1 were already locked; the
unix-only dependency with the `net` feature added two edge lines to `Cargo.lock` (`"nix"` under gamelib-info,
`"memoffset"` under nix) and no package.

RED, before the implementation: the new tests failed to compile with 23 errors, among them `error[E0433]: cannot find
type 'Nameservers' in this scope` (11), `error[E0061]: this function takes 1 argument but 2 arguments were supplied` (6)
and `error[E0599]: no associated function or constant named 'with_nameservers' found for struct
'sysinfo::dns::SystemTxtResolver'` (2).

Measured on the Windows desk (rustc 1.98.1, clippy pinned at 1.99.1), before -> after: `sysinfo::dns` 20 -> 25 passed,
the whole crate 456 -> 461 passed (0 failed), `golden_sysinfo` 4 -> 4, `cargo fmt --check` exit 0 -> 0, pinned clippy
warnings in gamelib-info 0 -> 0.

Not run on this desk: `interface_index` and the two `#[cfg(unix)]` tests
(`the_system_interface_lookup_knows_loopback_and_refuses_unknown_names`,
`a_zone_naming_a_real_interface_is_scoped_by_the_system_lookup`). Windows cannot compile the unix arm, so they are
verified only by CI's macOS and ubuntu `rust-test.yml` legs (27 dns tests there), and the macOS leg runs the clippy
ratchet over them. They were checked by eye against nix 0.31.3's `if_nametoindex` signature.
