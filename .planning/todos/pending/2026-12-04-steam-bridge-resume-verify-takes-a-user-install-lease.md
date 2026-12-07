---
created: 2026-12-03T16:18:47.000Z
title: "Steam bridge startup resume verify takes its lease as user-install, not as a resume"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/bridge_ops.rs (resume_verify_with)
severity: minor
platform: any
ready: code
---

## Problem

The startup resume verify takes its signed-in lease with reason `user-install`, the same reason a user's install
gives. The session log, and any policy that reads the reason, cannot tell a boot-time resume from a user starting an
install. For example, a policy that should not open the signed-in session at boot without a user action cannot apply
here.

The golden `bridge_job--resume-verify` (recorded by 90.1-04) pins this. 90.1-18 copied it in Rust (D-18). The native
resume in `resume.rs` does the same.

## Fix

Add a `resume` lease reason to the session policy's vocabulary and take it in both resume paths. Decide whether a
resume at boot may open the session or only reuse one that is already open. Re-record the golden in the same change.
