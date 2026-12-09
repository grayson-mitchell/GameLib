---
created: 2026-12-02T04:20:00.000Z
title: "The EA and Ubisoft installers are downloaded from a fixed URL and run on Windows with no hash or signature check"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:709-796 (installEA, installUbisoft, downloadFile)
  - src-tauri/crates/gamelib-legendary/src/game/install.rs (EA, UBISOFT, install_launcher)
  - src-tauri/crates/gamelib-legendary/src/ctx.rs (LaunchInstaller)
severity: medium
platform: any
ready: code
---

## Problem

Threat T-91-32 of 91-14, accepted for parity. The installer is fetched over HTTPS from the launcher vendor's CDN into `<toolsPath>/redist/legendary` and, on Windows, run as it arrived, and an installer already on disk is run again whatever its content. The TS checked nothing and neither does the Rust op (the engine `Fetch` writes `.part` and renames only a complete file, which guards a truncated download, not a swapped one). A file left in the redist folder by another program would be run by the next EA or Ubisoft install.

## Solution

Not part of the port, and it needs a decision, not code: neither vendor publishes a hash for the installer it serves from a moving URL. Options are an Authenticode check of the downloaded file before it runs (Windows), removing a stale installer before the download, or accepting the parity. Record the choice as a delta when it is made.

## Decision

2026-12-09, operator (91.2 D-54): both (a) and (b).

- (a) Before the downloaded EA or Ubisoft installer runs, check its Authenticode signature, requiring the signer to
  be Electronic Arts / Ubisoft.
- (b) Delete any stale installer in `<toolsPath>/redist/legendary` before downloading.

This is a deliberate delta from the TS, recorded in `deltas.json` when it is implemented. It is scheduled for Phase 99
(Windows host), not 91.2.
