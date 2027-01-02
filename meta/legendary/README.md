# GameLib's patched legendary

[legendary](https://github.com/legendary-gl/legendary) is the program GameLib
ships to download Epic games. This folder holds one change to it, and how to
build it. It works as [`meta/nile`](../nile/README.md) does.

## What the patch changes, and why

Upstream's legendary goes on by whole files: a file that was being written when
the download stopped is fetched again from byte 0. A game packed into a few big
files loses almost everything on each pause. And a failed write, such as on a
full disk, also loses the list of finished files, after the rest of the game was
downloaded for nothing.

`resume-downloads.patch` makes legendary:

- keep a list of what it has written of each unfinished file, with a SHA-1 of
  every second or 32 MiB of it, in `<app>.resume.partial` beside its own
  `<app>.resume` (`legendary/downloader/mp/partial.py`)
- check that against the file on the next run, and go on after the last part
  that is right
- stop at the first write that fails, and keep both lists for the next run
- list a file that is made beside its old version as finished only once it has
  taken the old one's place

What it prints is upstream's, and `legendary install` still exits with 0 after a
failed write. GameLib reads the lines
(`src-tauri/crates/gamelib-core/src/helper_output.rs`).

The patched build has upstream's version, because legendary's update check reads
it as three numbers. The codename names the patch: `Lowlife, gamelib.2`.

## Licence and source

legendary is GPL-3.0-or-later. The full source of a published binary is
upstream's commit in `release.json` plus `resume-downloads.patch`, both at the
tag of its release (`legendary-<version>`).

## Test and build

From the repository root, with [uv](https://docs.astral.sh/uv/):

```sh
uv run --no-project --python 3.12 python meta/legendary/build.py test
uv run --no-project --python 3.12 python meta/legendary/build.py test --unpatched  # must fail
uv run --no-project --python 3.12 python meta/legendary/build.py build
python3 meta/legendary/test_build.py
```

`build` makes the asset of the machine it runs on, in
`.build-tools/legendary/out/`. As upstream's: a zipapp on Linux, and PyInstaller
elsewhere.

## Publish and switch

GameLib ships upstream's legendary as long as the five digests in `release.json`
are null.

1. On GitHub, run the workflow "Build patched legendary" from main. It builds all
   five platforms and publishes the pre-release `legendary-<version>`.
2. `python3 meta/legendary/build.py pin`
3. `pnpm download-helper-binaries`
4. Commit `release.json`.

A published release is not replaced. A second run with the same version fails:
raise the version instead.

## Go back to upstream's legendary

Set the five digests and `runId` in `release.json` to null.

## Change the patch

1. `uv run --no-project --python 3.12 python meta/legendary/build.py test`
2. Edit the source in `.build-tools/legendary/src/`.
3. Save the diff before running `build.py` again, which makes the tree anew:

   ```sh
   git -C .build-tools/legendary/src add --intent-to-add legendary
   git -C .build-tools/legendary/src -c diff.noprefix=false -c diff.mnemonicPrefix=false \
     diff --no-ext-diff --no-color > meta/legendary/resume-downloads.patch
   ```

4. Raise `gamelib.N` in the patch (`legendary/__init__.py`) and in `release.json`.
5. Set the five digests and `runId` to null.
6. Publish and switch as above.

## Change the version

Set the new tag and commit in `release.json`, make the patch fit, and export the
requirements again from upstream's `uv.lock`, in a checkout of that commit. Four
packages are newer than in upstream's lock, because of known vulnerabilities;
leave out each one that upstream has caught up with:

```sh
uv lock --upgrade-package certifi==2026.11.20 --upgrade-package urllib3==2.8.1 \
  --upgrade-package setuptools==84.2.1 --upgrade-package filelock==4.1.0
uv export --frozen --no-emit-project --no-dev --no-header  # requirements-linux.txt
uv export --frozen --no-emit-project --no-dev --no-header --extra pyinstaller_build  # -macos
uv export --frozen --no-emit-project --no-dev --no-header --extra pyinstaller_build --extra webview  # -windows
```

filelock is 4.1.0 on Linux only. The Linux build runs on the user's own python3,
and filelock needs Python 3.11 from 4.2.0 on, while Ubuntu 22.04 has 3.10. For
the other two files, set `requires-python = ">= 3.11"` in the checkout's
`pyproject.toml` and lock filelock 4.7.0.
