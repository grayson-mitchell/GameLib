---
created: 2026-12-04T14:00:00.000Z
title: "Steam resume over a hostile ACF installdir writes a 1026 manifest naming app_<id>, a folder that does not exist"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/resume.rs (verify_or_finalize_target)
severity: minor
platform: any
ready: code
---

## Problem

When the on-disk ACF's installdir fails the sanitiser, the resume falls back to the honest-empty `depot_finalize`
(StateFlags 1026, which fails closed) with the installdir replaced by `app_<appId>`. That writes a manifest naming a
directory that was never created, while the real partial (under the hostile name) is left as it was. Steam and GameLib
then track a folder that is not there.

The TypeScript did the same (`resume_cancel--resume-unsafe-installdir`, recorded by the 90.1-05 oracle). 90.1-16 copied
it (D-18).

## Fix

On a hostile installdir, skip the finalize entirely (leave the ACF untouched for the user or Steam to resolve) and log
the refusal, or finalize with the hostile ACF removed. Either way no manifest should name a folder that does not exist.
Re-record the golden case and pin the new behaviour in `golden_resume_cancel.rs`.

## Resolution 2026-12-21: fixed in 90.5-03

Skip the finalize. When the ACF installdir fails the sanitiser, `verify_or_finalize_target` now logs the refusal (app id only) and answers `None`: no verify job, no `depot_finalize`, the ACF left as it is for Steam or the user to resolve, so no manifest names the `app_<id>` fallback folder that was never created. The install poll still starts and the op still answers null. `resume_cancel--resume-unsafe-installdir` was re-recorded without `depot_finalize` (a documented delta).
