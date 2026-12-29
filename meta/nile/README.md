# GameLib's patched nile

[nile](https://github.com/imLinguin/nile) is the program GameLib ships to
download Amazon games. This folder holds one change to it, and how to build it.

## What the patch changes, and why

Upstream's nile deletes every half-finished file (`<name>.patch`) when it starts
and fetches it again from byte 0. It also does not count files that are already
on disk. So a large download that is stopped loses much of its progress.

`resume-downloads.patch` makes nile:

- ask the server for the rest of a half-finished file, and fetch the whole file
  where the server does not allow that
- check every finished file against Amazon's sha256, and fetch a resumed file
  again when it is wrong
- count the bytes on disk in the percentage, and compute the ETA and the speeds
  from the bytes of this run only

The patched build reports the version in `release.json`, such as
`1.2.0-gamelib.1`.

## Licence and source

nile is GPL-3.0. The full source of a published binary is upstream's commit in
`release.json` plus `resume-downloads.patch`, both at the tag of its release
(`nile-<version>`).

## Test and build

From the repository root, with [uv](https://docs.astral.sh/uv/) (PyInstaller
needs Python 3.12):

```sh
uv run --no-project --python 3.12 python meta/nile/build.py test
uv run --no-project --python 3.12 python meta/nile/build.py test --unpatched  # must fail
uv run --no-project --python 3.12 python meta/nile/build.py build
python3 meta/nile/test_build.py
```

`build` makes the asset of the machine it runs on, in `.build-tools/nile/out/`.

## Publish and switch

GameLib ships upstream's nile as long as the four digests in `release.json` are
null.

1. On GitHub, run the workflow "Build patched nile" from main. It builds all four
   platforms and publishes the pre-release `nile-<version>`.
2. `python3 meta/nile/build.py pin`
3. `pnpm download-helper-binaries`
4. Commit `release.json`.

A published release is not replaced. A second run with the same version fails:
raise the version instead.

## Go back to upstream's nile

Set the four digests and `runId` in `release.json` to null.

## Change the patch

1. `uv run --no-project --python 3.12 python meta/nile/build.py test`
2. Edit the source in `.build-tools/nile/src/`.
3. Save the diff before running `build.py` again, which makes the tree anew:

   ```sh
   git -C .build-tools/nile/src -c diff.noprefix=false -c diff.mnemonicPrefix=false \
     diff --no-ext-diff --no-color > meta/nile/resume-downloads.patch
   ```

4. Raise `gamelib.N` in the patch (`nile/__init__.py`) and in `release.json`.
5. Set the four digests and `runId` to null.
6. Publish and switch as above.
