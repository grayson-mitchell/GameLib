---
created: 2026-12-24
title: Dependabot update jobs fail on http-cache-semantics and domutils 3.2.2
area: ci
severity: minor
platform: any
ready: code
files:
  - package.json
  - pnpm-lock.yaml
---

## Problem

Dependabot's own update runs 51430146398 and 51430145920 (on `8d15a868ca`, 2026-12-23) failed with
`security_update_not_possible`:

| Package                | Latest it can resolve | Lowest fixed version |
| ---------------------- | --------------------- | -------------------- |
| `http-cache-semantics` | 4.1.1                 | 4.3.0                |
| `domutils`             | 3.2.2                 | 4.1.0                |

Neither copy is in the production tree (`pnpm why --prod` shows only `domutils` 4.1.2, raised by the override in
`package.json`), so `pnpm audit --prod` passes. Why Dependabot resolves no higher `http-cache-semantics` was not looked into.

## Solution

Find what holds each copy (`pnpm why -r`), then update the parent, add an override, or dismiss the alert with that reason.
