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

## Resolution 2026-12-08: closed in 90.4-07, no code (option-c, ruled 2026-12-08)

The operator ruled option-c on 2026-12-08: close the todo with no change. A startup resume continues an install the user already started, so it is not the signed-in session opening unprompted, and the on-demand rule (CLAUDE.md: the session is opened only on demand, including depot installs) already allows it. `user-install` is the honest reason for that lease, so no ninth `resume` word is added to the closed session reason vocabulary (steaminstall `SESSION_REASONS`, the shell's `REASONS`, the zod `steamsvcReason`, `AuthSessionReason`, the generated `ipc_contract.rs`). Neither alternative was chosen: option-a (a `resume` reason, still `acquire`) and option-b (a `resume` reason on the reuse-only `acquire_open`). The recorded goldens (`bridge_job--resume-verify*`, `resume_cancel--resume-*`) are unchanged.
