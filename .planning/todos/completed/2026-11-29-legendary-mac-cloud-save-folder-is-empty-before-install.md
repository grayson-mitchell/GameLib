---
created: 2026-11-29T22:00:00.000Z
title: "A Mac title has no cloud save folder until it is installed on a Mac, and an empty third-party app falls back to the provider"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:660-700 (saveFolder, thirdPartyManagedApp)
  - src-tauri/crates/gamelib-legendary/src/disk/metadata.rs (load_file, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--loadfile--cloud-save-folder-mac-ignored-when-not-installed.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--loadfile--third-party-provider-fallback.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-08 library golden (D-20, copied by 91-12). `CloudSaveFolder_MAC` is read only when the install
platform is `Mac`, so a Mac-capable title shows `cloud_save_enabled: false` until it is installed. An empty
`ThirdPartyManagedApp` falls back to `ThirdPartyManagedProvider` (the `||` chain), and the store url keeps `(`, `)` and
`|` because the `cleanTitle` character class lists them as members.

## Solution

Not part of the port. Choose the Mac folder when the metadata lists a Mac release, and drop the three characters from
the store url if the Epic store does not take them.

## Resolution 2026-12-11

Fixed in 74acfb0010 (91.2-21, D-48 C): `metadata::load_file` reads `CloudSaveFolder_MAC` for a title installed on a Mac and, before install, on a Mac host when the metadata lists a Mac release, so a Mac-capable title shows cloud saves as available; an install on another platform keeps its own folder, and a Linux or Windows host never reads the Mac one. The store url slug drops `(`, `)` and `|` (`Foo (Deluxe) | Bar` gives `foo-deluxe--bar`). The empty `ThirdPartyManagedApp` fallback to `ThirdPartyManagedProvider` is kept: a title that names only a provider is that provider's. Delta key legendary-library-mac-save-folder-before-install.
