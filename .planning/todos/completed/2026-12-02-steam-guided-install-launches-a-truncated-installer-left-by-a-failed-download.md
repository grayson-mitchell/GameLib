---
created: 2026-12-02T05:40:00.000Z
title: "Steam guided client install: any file at the payload path is trusted and launched, so a truncated installer from a failed download is opened next time"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs (ClientSetup::start_guided_client_install, the already-downloaded skip)
  - src-tauri/src/steamsvc_dispatch.rs (download_to, download_whole, finish_download)
severity: medium
platform: any
ready: code
---

## Problem

`start_guided_client_install` skips the download when `<steam_store>/redist/steam.dmg` (or `SteamSetup.exe`) already
exists, and launches it. A download that failed part-way leaves a partial file at that path and nothing cleans it up,
so the next attempt opens the truncated installer: `open` of a corrupt dmg, or an elevated run of a corrupt exe.

Recorded by the 90-06 oracle (`client_setup--guided-darwin-already-downloaded`,
`client_setup--guided-win32-already-downloaded`, and the failure cases leave nothing cleaned up) and copied as
recorded by 90-09 (D-18): the port must not change behaviour inside a golden diff.

## If it ever matters

Have the shell's `SpawnPort::download` (90-14) write to `<dest>.part` and rename on success, and delete the partial
on error; the crate's existence check then only ever sees a complete file. No golden changes, because the port is the
only thing that writes the file.

## Resolution (2026-12-03)

Fixed 2026-12-03 by quick 261203-7fy (commits `099160041` and `0be4e8d35`, with a Windows harness fix `974b6e483` first).
The todo was half done on the day it was filed, and wrong in two places.

What was already fixed: its proposed fix, `<dest>.part` then one rename, with the partial deleted on error, landed in 90-14
(`b9d7c2f7d`, `download_to`, `fetch_into` and `finish_download` in `src-tauri/src/steamsvc_dispatch.rs`). A download that
fails in the Rust build never leaves a partial file at the final name.

What the todo had wrong:

- A failed network download in the shipped TypeScript leaves only `easydl` chunk files (`<dest>.$$N`), not a file at the
  final path. The truncated file at the final path comes from a kill or a full disk while `easydl` joins the chunks into
  the final path in place. The shipped 0.8.0 pre-release and the draft builds up to 0.14.0 all have that code, and write
  the same `<userData>/steam_store/redist/...` path the Rust build reads.
- "No golden changes" does not hold. A file left by an older build is only caught by not trusting a file that is merely
  there, and that is exactly what `client_setup--guided-{darwin,win32}-already-downloaded` recorded.

What was still live, and is fixed here:

- The trusted existing file. `start_guided_client_install` skipped the download when the path existed, so the first
  build with the Rust code would launch such a file, elevated on Windows, on every attempt, forever.
- The `.part` shared by two overlapping starts (90-REVIEW WR-02, part 2). The consent button stays enabled while the
  download runs, so a double click was enough for the first start to rename the second one's half-written `.part` onto
  the final name and launch it.

The rule: `ClientSetup` keeps, in memory, the size of the installer this process downloaded whole, behind an async lock
held for the whole download (`ClientSetup::fetch_payload`). Only that file, while it still has that size, is launched
without a new download. Anything else at the path is downloaded again and replaced first, and nothing is launched when
that download fails. It is memory and not a marker file because a marker would need its own crash and power-loss rules
and would still have to distrust every legacy file; "not downloaded by this run" covers all of those with no code of its
own. The cost is one re-download per app run (2,380,800 and 3,471,749 bytes, HEAD requests 2026-12-03). The same-run skip
stays because on Windows the installer may still be running, and a running exe cannot be replaced. `SpawnPort::download`
now documents the contract `fetch_payload` relies on: `Ok` means the file is whole, and on `Err` or an abandoned call the
destination is untouched.

The delta: the two `already-downloaded` cases are in `golden/client_setup/deltas.json` and replay against the recording of
the same platform with no file at the path (`client_setup--guided-darwin`, `client_setup--guided-win32`), derived from the
recordings and never authored by hand. A gate, `the_documented_deltas_are_exactly_those_this_replay_treats_differently`,
holds the delta set equal to the cases that seed a file under `redist`. No recorded case file and not `MANIFEST.json`
was edited.

Counts, from this host (Windows): `cargo test -p gamelib-steamsvc` 136 passing before, 141 after (lib `client_setup` 7 to
11, `golden_client_setup` 2 to 3). The shell's `steamsvc_dispatch` tests 45 before, 47 after. Before any of that,
`golden_client_setup` was already red on Windows at HEAD: the replay turned the backslashes of a Windows temp dir into
slashes in the text it searched, but searched for the home with its backslashes, so `<HOME>` never matched. Fixed in
`974b6e483`, a test-harness change only. The new unit tests were seen to fail on the old code (all four), and the two
loopback tests were seen to fail with the `.part` step removed (the download written straight to the final name). Their
stand-in also showed that hyper itself answers an error for a body shorter than its `Content-Length` and for a chunked
body with no end chunk, so `finish_download` accepting an unannounced length stays sound.

Accepted residue: no Authenticode, notarization or hash check of Valve's file (WR-02 called it preferable, not required).
After a GameLib restart while an earlier Steam installer is still open on Windows, the new download cannot replace the
running exe and the start answers the "could not be saved" error until that installer is closed. Two GameLib processes on
one profile are the single-instance guard's job. The live launch (a real UAC prompt and the real Valve installer on
Windows, `open` on a Mac) is owed to `90-UAT.md` item 2 in Phase 90.2. The bottle's own copy of the same skip is filed as
`2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md`.
