# overlay-shim pins (Phase 60 plan 01)

Human-readable record of the vendored NotProton overlay shim. The test
`meta/__tests__/overlayShimVendor.test.ts` is the authority; this file is the record.

## Source

- Upstream `NotProtonNot/NotProton` @ `0c798e7148efe279627573f864210064788b427c`, path `overlay-shim/overlay_shim.m`.
- Git blob: `194b5fba7c0f145a9d7e227fc5ace2e2333e2299`
- sha256: `d6924aa4b330059dfa1212340a34f8081ea949cc8c82cfc2875ca6f0964687e5`
- Licence: GPL-3.0 (`LICENSE` beside this file, fetched at the same commit).

## Build

`pnpm build-steam-bridge` compiles it to a universal (arm64 + x86_64), ad-hoc-signed
`public/bin/<arch>/darwin/overlay_shim.dylib`. The dylib is git-ignored and never committed.

## Reading its log

`overlay_pipeline=missing` on the `hook_set_pixel_format` line is not a fault. It says Steam's overlay has no pipeline of
its own for the layer's format (`RGB10A2Unorm` on D3DMetal, for example). The shim builds one the first time the overlay
draws, and logs `variant_for: built ...` and `... substituted` then. The fault to look for is `variant_for: ... failed`.
Spike 064 has a working overlay with this line (Manor Lords). GameLib's launch log keeps only
the first 50 shim lines of a launch, so a missing `variant_for` line after `further lines suppressed` proves nothing.

## Re-pin procedure

1. Fetch `overlay-shim/overlay_shim.m` and `LICENSE` at the new commit into a scratch directory.
2. Compute `shasum -a 256` and `git hash-object` on the scratch copy.
3. Copy the files in byte for byte.
4. Update this file, `NOTICE` and the constants in `meta/__tests__/overlayShimVendor.test.ts` together.

`overlay-shim/tests/` upstream is deliberately not vendored.
