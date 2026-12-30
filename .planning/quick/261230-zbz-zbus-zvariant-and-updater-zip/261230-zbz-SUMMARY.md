---
phase: quick-261230-zbz
plan: 01
status: complete
---

# Clear the zbus, zvariant and zip advisories: summary

- `zbus` 5.18.0 to 5.19.2 and `zvariant` 5.13.1 to 5.15.2, lock file only. One new crate, `zcheapstr`, by zbus's author.
- `zip` is gone from the lock file, with `arbitrary` and `derive_arbitrary`. `tauri-plugin-updater` is built with `rustls-tls` only.
- Its `zip` feature unpacks a zipped Windows installer or a `.tar.gz` AppImage. GameLib publishes a plain `-setup.exe` and a plain
  `.AppImage`. macOS unpacks `.app.tar.gz` without the feature. If a Windows or Linux update package ever becomes an archive, the
  feature has to come back.
- Seven exceptions left `deny.toml`: six for `zip`, and RUSTSEC-2026-0724 for `zbus`. `rsa` and `protobuf` stay.

## Checks

On macOS: advisories ok, Rust workspace 12337 passed, codecheck, lint, planning gates. Jest passed except `x86CallbackWineHarness`, which
failed while the Rust build ran beside it and passed 12 of 12 alone. `notify-rust` type-checks for Linux. The updater plugin
type-checks for Windows without `zip`, in a scratch crate with `native-tls`, because `aws-lc-sys` does not cross-compile here. No
real update was installed on any system.
