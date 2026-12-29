---
phase: quick-261229-nkb
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - meta/nile/release.json
  - meta/nile/requirements.txt
  - meta/nile/resume-downloads.patch
  - meta/nile/test_resume.py
  - meta/nile/build.py
  - meta/nile/test_build.py
  - meta/nile/README.md
  - .github/workflows/build-patched-nile.yml
  - meta/__tests__/patchedNileWorkflow.test.ts
  - meta/releaseTags.ts
  - meta/downloadHelperBinaries.ts
  - meta/pruneStaleHelperBinaries.ts
  - meta/__tests__/patchedNile.test.ts
  - meta/__tests__/downloadHelperBinaries.test.ts
  - meta/__tests__/pruneStaleHelperBinaries.test.ts
  - README.md
autonomous: true
requirements: [QUICK-261229-nkb]

estimate:
  tokens: 60000
  raw_tokens: 60000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "With the patched nile, a file that was half finished when the download stopped goes on from the bytes on disk where the server allows it, and is fetched whole where it does not"
    - "A finished file always has the sha256 of Amazon's manifest, or nile says 'Checksum error for <path>' on stdout, which GameLib reads as a failed download. An HTTP error body is never written into a file"
    - "Bytes already on disk count toward the percentage, a resumed run that succeeds ends with a 100.00 line, and the ETA and the speeds use only bytes fetched in that run"
    - "The patch applies to nile commit 1ed408ab51709e294034be7b1662288da840ff7f only, and the build stops with an error when it does not apply"
    - "One workflow, started by hand, tests and builds the patched nile for Linux x64, Linux arm64, Windows x64 and macOS arm64, and publishes nothing unless all four passed"
    - "Until digests are pinned, pnpm download-helper-binaries fetches the same nile as today and main stays green. One command, python3 meta/nile/build.py pin, makes the switch"
    - "After the switch every patched nile file is checked against a digest in this repo before anything is written, and a machine with the old nile downloads the new one"
  artifacts:
    - path: "meta/nile/resume-downloads.patch"
      provides: "The change to nile v1.2.0 as a plain diff"
      contains: "Content-Range"
    - path: "meta/nile/test_resume.py"
      provides: "Tests of the patched Python against a loopback HTTP server"
    - path: "meta/nile/build.py"
      provides: "test, build, manifest and pin: the one way to build, locally and in CI"
    - path: "meta/nile/release.json"
      provides: "Upstream commit, patched version and the four digests (null until published)"
      contains: "1ed408ab51709e294034be7b1662288da840ff7f"
    - path: ".github/workflows/build-patched-nile.yml"
      provides: "The four builds and the versioned release"
      contains: "workflow_dispatch"
    - path: "meta/releaseTags.ts"
      provides: "Which nile the downloads use, and the tag stored for it"
      contains: "downloadTags"
  key_links:
    - from: "meta/nile/release.json"
      to: "meta/releaseTags.ts"
      via: "resolvePatchedNile: four null digests mean upstream's nile, four real ones mean the patched one, anything else throws"
      pattern: "resolvePatchedNile"
    - from: "meta/downloadHelperBinaries.ts"
      to: "meta/releaseTags.ts"
      via: "downloadNile picks its source from resolvePatchedNile, and .release_tags is compared and written with downloadTags"
      pattern: "downloadTags\\("
    - from: ".github/workflows/build-patched-nile.yml"
      to: "meta/nile/build.py"
      via: "each leg runs build.py build, the publish job runs build.py manifest"
      pattern: "meta/nile/build.py"
---

<objective>
A stopped Amazon download goes on with its half-finished files instead of fetching them again from byte 0.

Purpose: todo `2026-12-27-amazon-download-starts-half-finished-files-over-after-a-restart.md`. The user chose: patch nile ourselves, keep the
patch in this repo, continue a `*.patch` file where the server allows it, still checksum it, and count what is already on disk.
Output: the patch with its tests, a build for four platforms, a workflow the user starts, and a switch in the download script that stays off
until the user has published.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
Read this plan and `./CLAUDE.md`. From `.planning/` nothing else is needed.

Paths are relative to the checkout root and every command starts there. Commit after each task, only this plan's files. Never use `git stash`.
Do not touch anything under `src-tauri/` (another session works there, and this task needs no Rust). Leave the todo and `STATE.md` to the
orchestrator. **Do not** start a workflow, create a release or tag, push, or open an upstream PR: the user does that.

A new worktree has no `node_modules` and no `public/bin` binaries. Before the first `npx` command run
`pnpm install --frozen-lockfile --ignore-scripts 2>&1 | tail -3`. Task 3 downloads the binaries.
The system `python3` is 3.15, which PyInstaller 6.20.0 refuses, so local builds and tests run under `uv run --no-project --python 3.12`.

## What nile does today (read in v1.2.0)

- `nile/downloading/worker.py` `get_file` deletes `<path>.patch`, fetches the whole file into it, moves it to `<path>`, and `execute` then hashes
  it. Whatever the server answers is written, error pages too. `execute` returns early for a whole, right file and tells the progress nothing.
- `nile/downloading/manager.py` swallows a worker's exception (it only asks the futures whether they are done). It needs no change.
- `nile/downloading/progress.py` prints the counts before it adds the newest bytes, ends without a last line, and has no lock around counters
  that 6 threads change. `update_downloaded_size` exists and is called by nobody.
- `nile/utils/importer.py` builds a `DownloadWorker` with `None` as progress and calls only `verify_downloaded_file`. That method and the
  constructor's arguments stay as they are.

## What GameLib reads, so it must not change

- The five line formats: `Progress: <n.nn> `, `ETA: hh:mm:ss` (exactly two digits for the hours), `Downloaded: <n> MiB`, `Download\t- <n> MiB`,
  `Disk\t- <n> MiB` (`src-tauri/crates/gamelib-nile/src/parse/progress.rs`).
- A stdout line that starts with `Checksum error for ` means the run failed (`gamelib-core/src/helper_output.rs`).
- After a run, a leftover `<path>.patch` means that file did not end (`gamelib-nile/src/game/files.rs`). So a file that failed must leave its
  `.patch` behind, also when it is empty, and a file that is whole must not.

## The rules of the patch

Files changed: `worker.py`, `progress.py` and `nile/__init__.py` (the version becomes `1.2.0-gamelib.1`, so the built binary proves which
one it is). Each changed file gets one comment line saying GameLib changed it, when and why (GPL-3.0 section 5a).

**One file (worker).** `size` is the manifest's size of the file, `have` the size of its `.patch`. Open `<path>.patch` for appending before any
request, as upstream does. "Drop" means truncate to 0 bytes.

| State | What happens |
| --- | --- |
| `have` is 0, or larger than `size` | plain GET |
| `have` equals `size` and is not 0 | no request, only the hash. Counts as resumed |
| `0 < have < size` | GET with `Range: bytes=<have>-` and `Accept-Encoding: identity` |
| answer 206 with `Content-Range: bytes <have>-<size-1>/<size>` (or `/*`) and no `Content-Encoding` other than `identity` | append. Resumed |
| answer 200 to the Range request | drop, write this body from the start. Not resumed |
| any other answer to the Range request (416, another Content-Range, an encoded 206, an HTTP error) | close it, plain GET |
| plain GET answers 200 | drop what is there, write the body |
| plain GET answers anything else | write nothing, keep the partial, raise |
| the body ends before `size` bytes | keep the partial, raise, so the next run goes on from there |

Then hash the `.patch`. When the file was resumed and the hash is wrong, drop it and do the plain GET once, and hash again. Then move it to
`<path>`. When the hash of a file fetched whole is wrong, do as upstream: move it and print `Checksum error for <path>`. When fetching raised,
print that same line and raise again. Never hash the same bytes twice, and never print that line for a file that ends up right.
A plain GET sends upstream's headers. Close every response that is not read to its end.

**Counting.** The worker remembers how many bytes of its file are in the count and reports only differences through
`update_downloaded_size`, which may be negative: a whole, right file counts `size` once it is hashed, a resumed partial counts `have` when the
206 is accepted (or when an exact-size partial is taken), a dropped one goes back to 0. Fetched bytes go through `update_download_speed` as
before. At the end of a good run the sum is exactly the total.

**Progress lines.** One lock around every counter. Each tick first adds the new bytes, then prints. `Progress: <percent> <downloaded>/<total>` and
`Downloaded:` include bytes from disk. `Written:`, both speeds and the ETA use only bytes of this run. ETA is
`time since the first fetched byte * remaining / fetched`, 0 while nothing is fetched, kept within 0 and 99:59:59. The loop sleeps one second
before each print instead of after it, and prints once more after `completed` is set. So the first line is not the empty 0.00 one, and the last
one is the full count. Keep `from time import sleep, time` at module level: the tests replace both names.

A whole file on disk is counted when nile has hashed it, not from its size beforehand. The count then rises during a long check of a large game,
which GameLib's 8-minute no-progress watchdog (`gamelib-downloads/src/watchdog.rs`) needs, and it never has to fall for an old file of the same size.

Tried on 2026-12-29 in a scratch copy: the worker rules gave the right file and count for a 206, a partial of another version, a full-size and a too
long partial, 200, 416, a server that only fails, and a cut-off body. The wrong or encoded 206 and the progress rules were not tried. That source
built with PyInstaller 6.20.0 on this Mac and ran. A cut-off body raises `ChunkedEncodingError` with the pinned urllib3 when there is a
`Content-Length`, and ends silently when there is none, so the size check is needed too.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: The patched nile continues a half-finished file, proven against a real HTTP server</name>
  <files>meta/nile/release.json, meta/nile/requirements.txt, meta/nile/build.py, meta/nile/test_resume.py, meta/nile/resume-downloads.patch</files>
  <behavior>
    `test_resume.py` (unittest, takes the nile source folder as its argument, puts it first on `sys.path`) runs a `ThreadingHTTPServer` on
    127.0.0.1 that records each request's Range header. Files of about 3 MB, real `requests` sessions, real `DownloadWorker`.
    Fails on v1.2.0, passes on the patched source:
    - Partial, server answers 206: one request with `bytes=<have>-`, exactly `size - have` bytes sent, file right, no `.patch` left.
    - Partial of exactly the full size: no request, file right.
    - Partial of another version of the file (wrong bytes, shorter): a Range request, then one whole request, file right, no checksum line, and the
      count ends at `size`, not above it.
    - 416: a Range request, then a whole one, file right. The same for 206 with a wrong start, a wrong total or `Content-Encoding: gzip`, and for
      500 to the Range request but 200 to the plain one.
    - 500 or 403 to everything: the partial still has its bytes, no file at `<path>`, the checksum line on stdout, the exception raised. With no
      partial, an empty `.patch` is left.
    - Body cut off in the middle, then a second run: the second run asks for the rest and the file is right.
    - The whole path, `DownloadManager.download()` with `get_manifest` replaced and fake config and library objects: one whole file, one
      partial and one missing file. The server holds its bodies back until the first `Progress:` line is logged. That line already shows at least the
      whole file plus the partial, the last one (after joining the progress thread) reads `Progress: 100.00 <total>/<total>,`.
    - ETA, with `time` and `sleep` replaced: 900 of 1000 bytes on disk, 5 bytes fetched at second 100 and 5 at 110, a tick at 110 prints
      `ETA: 00:01:30`. An ETA of more than 100 hours prints `ETA: 99:59:59`.
    Passes on both, as a control: a fresh download, 200 to the Range request gives a right file, a partial longer than the file gives a right file, a
    file fetched whole with a wrong hash is moved into place with the checksum line, a whole file is not fetched again, and every line of a tick
    matches GameLib's five patterns.
  </behavior>
  <action>
    Write `release.json` with: `_comment` (what the file is, that four null digests mean GameLib ships upstream's nile, and that `build.py pin` fills
    them), `upstream` holding `repo` imLinguin/nile, `tag` v1.2.0 and `commit` 1ed408ab51709e294034be7b1662288da840ff7f, `version` v1.2.0-gamelib.1,
    `runId` null, and `digests` with the keys nile_linux_x86_64, nile_linux_arm64, nile_windows_x86_64.exe and nile_macOS_arm64_onedir.tar.gz, all null.

    Write `build.py`, Python standard library only, subcommand `test` with the option `--unpatched` (Task 2 adds the others). It works in
    `.build-tools/nile/` (already ignored by git). Getting the source: `git init`, then set `core.autocrlf` false and `core.eol` lf in that
    repository (a Windows runner otherwise checks nile out with CRLF and the patch does not apply), `git fetch --depth 1` of the commit from
    `https://github.com/<repo>`, check out FETCH_HEAD, and stop when `git rev-parse HEAD` is not the pinned commit. Then `git apply --check` and
    `git apply` of the patch by its absolute path, and stop on any failure. Use folder `src` for the patched and `src-upstream` for the unpatched
    tree. Then a fresh venv from `sys.executable`, `pip install --require-hashes -r meta/nile/requirements.txt`, and `test_resume.py` with the venv's
    Python, whose exit status is the script's. Every command is an argument list, never a shell string. Refuse a Python other than 3.12 for
    this. On Windows, removing an old tree needs a handler that clears git's read-only bits.

    Make `requirements.txt` with `uv pip compile --universal --python-version 3.12 --generate-hashes --no-header` over nile's own
    `requirements.txt` at the pinned commit plus `pyinstaller==6.20.0` (the version `meta/buildRunnersOnedir.ts` pins), and put a comment on top that says
    how it was made. Expect 18 packages. pywebview is left out: only `nile auth --login --gui` uses it, GameLib never passes that, and nile runs
    without it, as the macOS build does today.

    Write the tests first and run them with `--unpatched` to see them fail for the stated reasons, not by an import error. Then write the
    change in `.build-tools/nile/src-upstream` by the rules in the context, and save it with
    `git -C .build-tools/nile/src-upstream -c diff.noprefix=false -c diff.mnemonicPrefix=false diff --no-ext-diff --no-color` into
    `meta/nile/resume-downloads.patch` before you run `build.py` again, because it makes its trees anew. Keep the diff small: leave the dead string block at the end of
    `worker.py` and everything else as it is.

    In the tests set `NILE_CONFIG_PATH` to a temporary folder before nile is imported (`nile/constants.py` reads it at import) and `NO_PROXY` to
    127.0.0.1. Never import or read the real nile config.
  </action>
  <verify>
    <automated>set -o pipefail; uv run --no-project --python 3.12 python meta/nile/build.py test 2>&1 | tail -15</automated>
    <automated>if uv run --no-project --python 3.12 python meta/nile/build.py test --unpatched > .build-tools/nile/unpatched.log 2>&1; then echo "the tests can not fail"; exit 1; fi; grep -E '^(FAIL|ERROR):|^FAILED|^Ran' .build-tools/nile/unpatched.log</automated>
    <automated>npx prettier --check meta/nile/release.json</automated>
    Prettier has no parser for the `.py`, `.txt` and `.patch` files (`--file-info` says `inferredParser: null`), so they are left out.
  </verify>
  <done>
    All tests pass on the patched source. On v1.2.0 every test of the first group fails and every control passes; the SUMMARY lists both groups by
    name as observed. The patch applies to the pinned commit, and with one changed context line in a copy of the patch `build.py` stops before it
    installs anything (tried once, noted in the SUMMARY). Committed.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: One command builds the patched nile on each platform, and one workflow builds and publishes all four</name>
  <files>meta/nile/build.py, meta/nile/test_build.py, meta/nile/README.md, .github/workflows/build-patched-nile.yml, meta/__tests__/patchedNileWorkflow.test.ts</files>
  <read_first>
    .github/workflows/build-runners-onedir-macos.yml (how this repo creates a prerelease that never becomes "Latest"),
    meta/__tests__/runnersOnedirWorkflow.test.ts lines 1-200 and meta/__tests__/helpers/workflowSteps.ts (the helpers to reuse),
    meta/pinRunnerDigests.ts (the checks a pin makes)
  </read_first>
  <behavior>
    `test_build.py` (unittest, standard library only, no network):
    - The manifest step over a folder with the four assets writes `SHA256SUMS` and `BUILD-MANIFEST.json`. With one asset missing or a fifth file it fails
      and writes neither.
    - The pin function returns `release.json` with the four digests and the run id, every other value and the key order unchanged. It refuses:
      a malformed line, a missing, unknown or doubled asset, a manifest without a run id, and a manifest whose version, upstream commit or
      patch sha256 is not the one in this checkout.
    `patchedNileWorkflow.test.ts`, on the parsed YAML:
    - The only trigger is `workflow_dispatch`. The top-level permission is `contents: read`, and only `publish` has `contents: write`.
    - `build` has exactly the four legs ubuntu-22.04, ubuntu-22.04-arm, windows-2025 and macos-14, and `publish` needs `build`.
    - With comments stripped, the file has no `--clobber`, no `secrets.` and no `runners-onedir-macos`, and every checkout sets
      `persist-credentials: false`.
    - The publish script, run with a stub `gh` through `runStepScript`, creates release `nile-v1.2.0-gamelib.1` with `--prerelease`, `--latest=false`,
      `--target` and the four assets, `SHA256SUMS`, `BUILD-MANIFEST.json` and the patch.
  </behavior>
  <action>
    Add to `build.py`:
    - `build`: pick the asset from the host (Linux x86_64, Linux aarch64, Windows AMD64, macOS arm64) and refuse any other. Get the source, make the venv,
      run `test_resume.py`, and only then PyInstaller with `PYTHONOPTIMIZE=1`, `--name nile` and `nile/cli.py`, as upstream's `build.yaml` does: `--onefile --strip`
      on Linux, `--onefile` on Windows, `--onedir` on macOS (as `meta/buildRunnersOnedir.ts` does). Point `PYINSTALLER_CONFIG_DIR` into
      `.build-tools/nile/`. Then run the built binary with `--version` and stop unless the first word is the version of `release.json` without its `v`.
      That run gets a fresh temporary profile: `NILE_CONFIG_PATH` and the eight variables of `FAKE_HOME_ENV_KEYS` in
      `meta/testUtils/fakeHomeProfile.ts` (the repo's rule for spawns from `meta/`; name that file in a comment, the helper itself is TypeScript). Put
      the result in `.build-tools/nile/out/` under its asset name, made anew each time. The macOS one is a `tar.gz` made with `tarfile` whose
      entries all start with `nile/`, symlinks kept, which is what `downloadOnedirAsset` accepts. Print its sha256.
    - `manifest DIR`: write `SHA256SUMS` (`<hex>  <name>`) and `BUILD-MANIFEST.json` (version, upstream commit, sha256 of the patch file, `GITHUB_RUN_ID` or
      null).
    - `pin`: fetch those two files from
      `https://github.com/grayson-mitchell/GameLib/releases/download/nile-<version>/`, check them as in the behavior list, and write `release.json` once,
      at the end. The repository is a constant in the file, never an argument or a variable.

    Workflow `Build patched nile`: only `workflow_dispatch`, top-level `contents: read`, a concurrency group that queues and does not cancel. Job `build`
    on the four legs: `actions/checkout@v6` with `persist-credentials: false`, `actions/setup-python@v6` with 3.12, `python meta/nile/build.py build`,
    `actions/upload-artifact` of `.build-tools/nile/out/*` that errors when there is no file. ubuntu-22.04 keeps upstream's glibc floor. Job `publish`,
    ubuntu-latest, with `contents: write`: checkout, download all artifacts into one folder, `python3 meta/nile/test_build.py`,
    `python3 meta/nile/build.py manifest <folder>`, then one `gh release create` with everything, `--target "$GITHUB_SHA"` (so the tag points at the source of the
    patch), `--prerelease --latest=false`, and notes that name upstream's repository and commit, the licence GPL-3.0 and `meta/nile/`. Read the
    version from `release.json` with `node -p`. No `--clobber` and no reuse of an existing release: `gh release create` then fails, and the fix is a new
    version. The publish job installs no package from PyPI. The tag starts with `nile-`, so it does not start `release-tauri.yml` (`v*`).
    The artifact actions are `actions/upload-artifact@v7` and `actions/download-artifact@v8` (the newest releases on 2026-12-29).

    `meta/nile/README.md`, short, for a person who has never seen this folder: what the patch changes and why, that nile is GPL-3.0 and where the full source of a
    published binary is (upstream commit plus this patch), how to test and build it (`uv run --no-project --python 3.12 python meta/nile/build.py build`), how to publish and
    switch (run the workflow from main, `python3 meta/nile/build.py pin`, `pnpm download-helper-binaries`, commit `release.json`), how to go back
    (set the four digests and `runId` to null), and how to change the patch (edit the source, save the diff, raise `gamelib.N` in the patch and in
    `release.json`, set the digests and `runId` to null, publish, pin).
  </action>
  <verify>
    <automated>set -o pipefail; uv run --no-project --python 3.12 python meta/nile/build.py build 2>&1 | tail -8 && tar -tzf .build-tools/nile/out/nile_macOS_arm64_onedir.tar.gz | grep -q '^nile/nile$'</automated>
    <automated>python3 meta/nile/test_build.py 2>&1 | tail -5</automated>
    <automated>set -o pipefail; npx jest --selectProjects Meta --runTestsByPath meta/__tests__/patchedNileWorkflow.test.ts 2>&1 | tail -30</automated>
    <automated>npx prettier --check meta/nile/README.md .github/workflows/build-patched-nile.yml meta/__tests__/patchedNileWorkflow.test.ts</automated>
  </verify>
  <done>
    On this Mac `build.py build` runs the tests, builds the binary, and the binary says `1.2.0-gamelib.1 Robert Speedwagon` from an empty profile.
    The workflow file passes its tests. Linux and Windows are not built here: the SUMMARY says so. Nothing was dispatched or published. Committed.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: The download script takes the patched nile as soon as digests are pinned, and upstream's until then</name>
  <files>meta/releaseTags.ts, meta/downloadHelperBinaries.ts, meta/pruneStaleHelperBinaries.ts, meta/__tests__/patchedNile.test.ts, meta/__tests__/downloadHelperBinaries.test.ts, meta/__tests__/pruneStaleHelperBinaries.test.ts, README.md</files>
  <read_first>
    meta/downloadHelperBinaries.ts lines 60-90, 225-330 and 460-500 and 580-645, meta/pruneStaleHelperBinaries.ts lines 240-290,
    meta/__tests__/downloadHelperBinaries.test.ts lines 30-190 (the mocks to copy) and 610-765
  </read_first>
  <behavior>
    New `patchedNile.test.ts`, with `../nile/release.json` replaced by a pinned one (version v1.2.0-gamelib.9, digests of a fixture buffer):
    - Target win32: `downloadNile` fetches exactly nile_linux_x86_64, nile_linux_arm64 and nile_windows_x86_64.exe from
      `https://github.com/grayson-mitchell/GameLib/releases/download/nile-v1.2.0-gamelib.9/`, writes them to `public/bin/<arch>/<platform>/nile` (`nile.exe` for
      win32), sets 755 on the two Linux ones, and asks imLinguin/nile for nothing.
    - Target darwin: also the onedir archive from the same release, listed and extracted with tar like today's.
    - A wrong digest, for a flat file and for the archive: an error naming the asset and both digests, nothing written for it and no tar.
    - `.release_tags` with `v1.2.0` for nile gives `['nile']` to download on win32, and the patched version gives none. `storeDownloadedTags` writes the
      patched version.
    Without a mock: `resolvePatchedNile` gives null for four null digests, throws for some null and some not, and throws for one that is not 64 hex
    digits. `downloadTags(null)` equals `RELEASE_TAGS`. In the real `release.json` the asset names are the four above, `upstream.tag` is
    `RELEASE_TAGS.nile`, `version` is that tag plus `-gamelib.<n>`, and the patch sets nile's version to `version` without its `v`.
  </behavior>
  <action>
    `releaseTags.ts`: import `./nile/release.json`. Add `resolvePatchedNile(release = the real file)`, which returns null, or the version, the release tag
    `nile-<version>` and the digests, by the rules in the behavior list. Add `downloadTags(patched = resolvePatchedNile())`: `RELEASE_TAGS` with
    nile replaced by the patched version when there is one, in the same key order. `RELEASE_TAGS.nile` stays `v1.2.0`: it is upstream's version, and
    `buildRunnersOnedir.ts`, `pinRunnerDigests.ts` and `runnerBuildInvocations.ts` build and check against it. Say so in one comment.

    `downloadHelperBinaries.ts`: `compareDownloadedTags` and `storeDownloadedTags` use `downloadTags()`. That is what makes a machine with the old nile
    download again. `downloadNile` starts with `resolvePatchedNile()`. When it is null, everything below stays as it is, same URLs. Otherwise it
    downloads the patched assets: fetch into memory (`fetchArchiveBuffer`), compare the sha256 with the pinned digest, and only then write. For macOS, move
    the part of `downloadOnedirAsset` after its digest check into a helper that takes the buffer, and use it from both. The behaviour and messages of
    `downloadOnedirAsset` do not change. The macOS download stays limited to a darwin target, as today.

    `pruneStaleHelperBinaries.ts` `assessPublicBin` compares with `downloadTags()`, or a build after the switch would refuse to prune.

    In the two existing test files use `downloadTags()` where a fixture stands for what `.release_tags` holds, so that they stay green after the pin too.
    Change no assertion otherwise.

    `README.md`, the paragraph "What gets signed" (about line 207): legendary, gogdl and comet, plus the small helper executables, ship as built by their
    upstream projects. nile ships as built by its upstream project, or, once a patched build is pinned in `meta/nile/release.json`, as built by this
    repository's `build-patched-nile.yml` from upstream's source plus the patch in `meta/nile`. GameLib signs none of them. This is true before and after
    the switch, so the switch needs no further edit here. Leave the rest of the README alone.

    Then prove the switch by hand once: put digests of the binary you built in Task 2 for macOS and 64 zeros for the other three into `release.json`, run
    the jest command below and see it pass, and restore the file with `git checkout meta/nile/release.json`. Never commit it with digests.
  </action>
  <verify>
    <automated>set -o pipefail; pnpm download-helper-binaries 2>&1 | tail -5 && node -p "JSON.parse(require('fs').readFileSync('public/bin/.release_tags','utf8')).nile" | grep -x 'v1.2.0'</automated>
    <automated>set -o pipefail; npx jest --selectProjects Meta --runTestsByPath meta/__tests__/{patchedNile,patchedNileWorkflow,downloadHelperBinaries,pruneStaleHelperBinaries,buildRunnersOnedir,pinRunnerDigests,runnerBuildInvocations,runnerTargetPlatform,runnersOnedirWorkflow,x64NonGoalSurvivor,fakeHomeIsolation}.test.ts 2>&1 | grep -vE '^PASS' | tail -40</automated>
    <automated>set -o pipefail; pnpm codecheck 2>&1 | tail -15 && pnpm find-deadcode 2>&1 | tail -10</automated>
    <automated>npx prettier --check meta/releaseTags.ts meta/downloadHelperBinaries.ts meta/pruneStaleHelperBinaries.ts meta/__tests__/patchedNile.test.ts meta/__tests__/downloadHelperBinaries.test.ts meta/__tests__/pruneStaleHelperBinaries.test.ts meta/nile/release.json README.md</automated>
    <automated>git diff --exit-code -- meta/nile/release.json && node -e "const d = require('./meta/nile/release.json').digests; if (Object.values(d).some((v) => v !== null)) process.exit(1)"</automated>
  </verify>
  <done>
    With no digests pinned the script downloads upstream's nile v1.2.0 as before. With digests pinned it downloads and checks the patched one, shown by tests
    and by the hand trial, and the existing suites are green in both states. The committed `release.json` has four null digests. Committed.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
| --- | --- |
| Amazon's CDN to nile | File bodies and range answers are untrusted. The manifest with sizes and hashes is signed by Amazon and nile checks the signature |
| GitHub and PyPI to the build | Upstream source and build packages run on the runner and end up in the binary |
| GitHub release to `download-helper-binaries` | Binaries that GameLib ships to users |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
| --- | --- | --- | --- | --- | --- |
| T-nkb-01 | Tampering | upstream source in `build.py` | high | mitigate | Fetched by commit, not by tag, and `HEAD` compared with the pin. The patch must apply, else the build stops |
| T-nkb-02 | Tampering | release assets | high | mitigate | sha256 digests in `meta/nile/release.json`, checked before anything is written. `pin` refuses a run with another version, commit or patch. The workflow never replaces a published asset |
| T-nkb-03 | Elevation of privilege | `build-patched-nile.yml` token | high | mitigate | `contents: read` for the builds, which run PyPI code, with no stored credentials. Only `publish` may write, and it runs only this repo's script and `gh`. Started by hand only, no secrets |
| T-nkb-04 | Tampering | range answers in `worker.py` | high | mitigate | Only a 206 with the exact expected `Content-Range` and no encoding is appended, only a 200 is written whole. The finished file is hashed against the signed manifest, and a wrong resumed file is fetched whole |
| T-nkb-05 | Denial of service | a server that never ends a body or always sends wrong bytes | low | accept | One whole fetch per file and run after a bad resume. A body without end is the same as in upstream's nile today |
| T-nkb-06 | Repudiation | which nile a user runs | low | mitigate | The patched one reports its own version, and the build checks it |
| T-nkb-07 | Information disclosure | runs of nile in tests and builds | medium | mitigate | A fresh temporary profile for each run, never the real nile config |
| T-nkb-SC | Tampering | `pip install` in `build.py` | high | mitigate | `requirements.txt` pins versions and hashes, installed with `--require-hashes`. No new package: the list is nile's own plus the PyInstaller version already pinned in `meta/buildRunnersOnedir.ts`, all of them in the nile GameLib ships today, so there is no approval stop before the install |
</threat_model>

<verification>
- The three tasks' commands pass from a clean checkout of the branch.
- `git diff --stat main...HEAD -- src-tauri` is empty, and so is the diff of `.github/workflows/build-runners-onedir-macos.yml` and `meta/runnersOnedirDigests.json`.
- No release, tag, workflow run or push was made.
</verification>

<success_criteria>
- Each `must_haves` truth is covered by a test or by a command in a verify block. What only the workflow can show (the Linux and Windows builds) is named as open.
- Whether Amazon's CDN honours Range is not known and is said to be not known, in the SUMMARY and in the todo.
- Users get no change from this commit. They get one after the user has published and pinned.
</success_criteria>

## Todo update (the orchestrator applies and commits this after the merge)

`.planning/todos/pending/2026-12-27-amazon-download-starts-half-finished-files-over-after-a-restart.md` stays in `pending/`. Change `ready: code` to
`ready: human` (`human` is the gate's word for "needs a person, not code"), leave `severity: minor` and `platform: any`, set `files:` to `meta/nile/` and
`.github/workflows/build-patched-nile.yml`, and replace the section "Next" with:

> **Confirmed in nile v1.2.0:** it deletes every `*.patch` file and fetches from byte 0, and it never counts files that are already there. Upstream's main does
> the same. The user chose to patch nile ourselves. The patch, its tests, the build for four platforms and the switch are in `meta/nile/` (quick 261229-nkb).
> GameLib still ships upstream's nile, so no user has the fix yet.
>
> **What is left**
>
> 1. Push main, then start "Build patched nile" on GitHub (Actions, branch main). It builds nile for Linux x64, Linux arm64, Windows x64 and macOS and
>    publishes the pre-release `nile-v1.2.0-gamelib.1`. The Linux and Windows builds have never run.
> 2. `python3 meta/nile/build.py pin`, then `pnpm download-helper-binaries`, then commit `meta/nile/release.json`. That is the switch.
> 3. Live check, signed in to Amazon: install a game of a few GB, close GameLib in the middle of a large file, start it again. Right: the percentage is
>    near where it was within seconds (longer for a large game, because nile first checks the finished files), the half-finished file keeps growing from its
>    size, the install ends at 100% and Verify finds no damage.
> 4. **Not known yet:** whether Amazon's server continues a file at all (HTTP Range). If it does not, half-finished files still start over and only
>    the progress is better. A `*.patch` file that shrinks to 0 after the restart shows that.
>
> Not changed: nile asks for free space for the whole game also when most of it is on disk, so a resume on a nearly full disk can be refused.

Check with `python3 .planning/todos/todo-frontmatter-gate.py`.

## Defaults taken

1. A whole file on disk counts once nile has hashed it, not from its size before. The first line comes after one second instead of at once. For a small game that is
   already near where it stopped. A large one climbs there while its files are checked, which keeps GameLib's 8-minute watchdog from ending the download.
2. When the server answers a resume with an error, the partial is dropped only after the whole file was granted. A server that is down costs no progress.
3. All four builds use Python 3.12, as the macOS build does. Upstream uses 3.8 for Linux and Windows, which gets no security fixes.
4. The patched nile leaves out pywebview (the `--gui` login that GameLib does not use).
5. The version is `1.2.0-gamelib.1` and shows in GameLib's system information.
6. Setting the digests is the switch. There is no separate flag, and some-but-not-all digests is an error.

<output>
Create `.planning/quick/261229-nkb-patch-nile-so-a-stopped-amazon-download-/261229-nkb-SUMMARY.md` when done
</output>
