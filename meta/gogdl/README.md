# GameLib's patched gogdl

[gogdl](https://github.com/Heroic-Games-Launcher/heroic-gogdl) is the program
GameLib ships to download GOG games. This folder holds two changes to it, and how
to build it. It works as [`meta/legendary`](../legendary/README.md) does.

## What the patch changes, and why

Upstream's gogdl goes on by whole files: a file that was being written when the
download stopped is fetched again from byte 0. A game packed into a few big
files loses almost everything on each pause.

`resume-downloads.patch` makes gogdl:

- keep a list of what it has written of each unfinished file, with a SHA-1 of
  every second or 32 MiB of it, in `.gogdl-resume.partial` beside its own
  `.gogdl-resume` in the game's folder (`gogdl/dl/partial.py`)
- check that against the file on the next run, and go on after the last part
  that is right. That holds for all it downloads: generation 1 and 2 builds,
  Linux installers, redistributables, updates and patches
- count only what is missing as space it needs
- give a chunk it caches its name only once it is whole, so that the next run
  cannot use half of one
- stop with an error when a file it reads from is shorter than it should be,
  where upstream's would wait forever

What was downloaded but not yet written (up to 1 GiB, in memory) is still lost.

The same patch also changes `repair`, which is GameLib's Verify. GOG's setup
runs after the download and writes its own uninstaller and shortcuts over the
ones from the download. Upstream's calls those damaged and puts the old ones
back, with paths of the PC the game was packed on. The patched one leaves
`unins000.*` and `.lnk` files at the top of the game's folder alone, unless they
are missing or empty. So it does not find damage in them either.

The lines GameLib reads are upstream's
(`src-tauri/crates/gamelib-core/src/helper_output.rs` and
`gamelib-gog/src/parse/progress.rs`). The line "Attempting to continue the
download" now also comes when only the new list is there.

`gogdl --version` names the patch: `1.4.1-gamelib.2`. What gogdl calls itself
to GOG stays `1.4.1`.

## Licence and source

gogdl is GPL-3.0. The full source of a published binary is upstream's commit in
`release.json`, with the xdelta3 commit it names as a submodule, plus
`resume-downloads.patch`, both at the tag of its release (`gogdl-<version>`).

## Test and build

From the repository root, with [uv](https://docs.astral.sh/uv/) and a C compiler
(gogdl has a module in C):

```sh
uv run --no-project --python 3.13 python meta/gogdl/build.py test
uv run --no-project --python 3.13 python meta/gogdl/build.py test --unpatched  # must fail
uv run --no-project --python 3.13 python meta/gogdl/build.py build
python3 meta/gogdl/test_build.py
```

`build` makes the asset of the machine it runs on, in `.build-tools/gogdl/out/`.
As upstream's: a zipapp on Linux, and PyInstaller elsewhere.

## Publish and switch

GameLib ships upstream's gogdl as long as the five digests in `release.json` are
null.

1. On GitHub, run the workflow "Build patched gogdl" from main. It builds all
   five platforms and publishes the pre-release `gogdl-<version>`.
2. `python3 meta/gogdl/build.py pin`
3. `pnpm download-helper-binaries`
4. Commit `release.json`.

A published release is not replaced. A second run with the same version fails:
raise the version instead.

## Go back to upstream's gogdl

Set the five digests and `runId` in `release.json` to null.

## Change the patch

1. `uv run --no-project --python 3.13 python meta/gogdl/build.py test`
2. Edit the source in `.build-tools/gogdl/src/`.
3. Save the diff before running `build.py` again, which makes the tree anew:

   ```sh
   git -C .build-tools/gogdl/src add --intent-to-add gogdl
   git -C .build-tools/gogdl/src -c diff.noprefix=false -c diff.mnemonicPrefix=false \
     diff --no-ext-diff --no-color -- gogdl > meta/gogdl/resume-downloads.patch
   ```

4. Raise `gamelib.N` in the patch (`gogdl/__init__.py`) and in `release.json`.
5. Set the five digests and `runId` to null.
6. Publish and switch as above.

## Change the version

Set the new tag and commit in `release.json`, make the patch fit, and export the
requirements again from upstream's `uv.lock`, in a checkout of that commit:

```sh
uv export --frozen --no-emit-project --no-dev --no-header  # requirements-runtime.txt
uv export --frozen --no-emit-project --no-dev --no-header --extra pyinstaller_build  # requirements.txt
```
