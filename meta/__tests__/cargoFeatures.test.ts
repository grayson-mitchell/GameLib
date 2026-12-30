/**
 * Phase 34 Plan 01 (Wave-0 config-shape scaffold): asserts the TARGET shape
 * of src-tauri/Cargo.toml's `keyring` feature list and the Tauri plugin
 * dependencies Plan 34-02 added. Phase 98.5 removed tauri-plugin-shell with
 * the sidecar spawn, so its pin is now the absence.
 *
 * Text/regex assertions against the raw TOML (no TOML-parser dependency),
 * per the plan's stated approach.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from './helpers/defined'

const CARGO_TOML_PATH = join(__dirname, '..', '..', 'src-tauri', 'Cargo.toml')

function loadCargoToml(): string {
  return readFileSync(CARGO_TOML_PATH, 'utf-8')
}

function extractKeyringLine(source: string): string {
  const match = source.match(/^keyring\s*=\s*\{[^}]*\}/m)
  if (!match) {
    throw new Error(
      'No `keyring = { ... }` dependency line found in Cargo.toml'
    )
  }
  return match[0]
}

/**
 * Extracts the `tauri` dependency line's `features = [...]` list as a parsed array of
 * bare feature names (quotes stripped, whitespace trimmed) -- not a raw substring check,
 * so a stray comment mentioning "tray-icon" elsewhere in the file can't satisfy this gate.
 */
function extractTauriFeatures(source: string): string[] {
  const lineMatch = source.match(/^tauri\s*=\s*\{[^}]*\}/m)
  if (!lineMatch) {
    throw new Error('No `tauri = { ... }` dependency line found in Cargo.toml')
  }
  const featuresMatch = lineMatch[0].match(/features\s*=\s*\[([^\]]*)\]/)
  if (!featuresMatch) {
    throw new Error(
      'No `features = [...]` list found on the tauri dependency line'
    )
  }
  return defined(featuresMatch[1], 'features list')
    .split(',')
    .map((entry) => entry.trim().replace(/^"|"$/g, ''))
    .filter((entry) => entry.length > 0)
}

describe('Cargo.toml keyring feature list (Pitfall 5 -- cross-platform safeStorage)', () => {
  test('the keyring dependency line contains apple-native', () => {
    const keyringLine = extractKeyringLine(loadCargoToml())
    expect(keyringLine).toContain('apple-native')
  })

  test('the keyring dependency line contains windows-native', () => {
    const keyringLine = extractKeyringLine(loadCargoToml())
    expect(keyringLine).toContain('windows-native')
  })

  test('the keyring dependency line contains sync-secret-service', () => {
    const keyringLine = extractKeyringLine(loadCargoToml())
    expect(keyringLine).toContain('sync-secret-service')
  })

  test('the keyring dependency stays pinned at major version 3 (do not bump)', () => {
    const keyringLine = extractKeyringLine(loadCargoToml())
    expect(keyringLine).toMatch(/version\s*=\s*"3"/)
  })
})

describe('Cargo.toml Tauri updater/shell plugin dependencies (D-06 / D-07 / D-08)', () => {
  test('tauri-plugin-updater is a declared dependency', () => {
    const source = loadCargoToml()
    expect(source).toMatch(/^tauri-plugin-updater\s*=/m)
  })

  // Phase 98.5: the shell spawns no sidecar, so the plugin that spawned it is gone and stays gone.
  test('tauri-plugin-shell is not a declared dependency', () => {
    const source = loadCargoToml()
    expect(source).not.toMatch(/^tauri-plugin-shell\b/m)
    expect(loadCargoLock()).not.toContain('name = "tauri-plugin-shell"')
  })
})

describe('REQ-34.1-07 Cargo.toml tauri tray-icon feature (Phase 34.1 Plan 06, D-11)', () => {
  test('REQ-34.1-07 the tauri dependency line declares a features list containing tray-icon', () => {
    const features = extractTauriFeatures(loadCargoToml())
    expect(features).toContain('tray-icon')
  })

  test('REQ-34.1-07 the existing keyring feature assertions still pass alongside the tray-icon change', () => {
    const keyringLine = extractKeyringLine(loadCargoToml())
    expect(keyringLine).toContain('apple-native')
    expect(keyringLine).toContain('windows-native')
    expect(keyringLine).toContain('sync-secret-service')
  })
})

/**
 * Extracts the `objc2-app-kit` dependency's `features = [...]` list as a parsed array of bare
 * feature names -- mirrors `extractTauriFeatures`'s own convention (parsed array, not a raw
 * substring check, so a stray comment mentioning a feature name elsewhere can't satisfy a gate).
 */
function extractObjc2AppKitFeatures(source: string): string[] {
  const lineMatch = source.match(/^objc2-app-kit\s*=\s*\{[^}]*\}/m)
  if (!lineMatch) {
    throw new Error(
      'No `objc2-app-kit = { ... }` dependency line found in Cargo.toml'
    )
  }
  const featuresMatch = lineMatch[0].match(/features\s*=\s*\[([^\]]*)\]/)
  if (!featuresMatch) {
    throw new Error(
      'No `features = [...]` list found on the objc2-app-kit dependency line'
    )
  }
  return defined(featuresMatch[1], 'features list')
    .split(',')
    .map((entry) => entry.trim().replace(/^"|"$/g, ''))
    .filter((entry) => entry.length > 0)
}

describe('Phase 34.4.2 Plan 13 (operator decision D-A) objc2-app-kit NSGraphicsContext feature RETIRED', () => {
  test('the objc2-app-kit dependency line does NOT declare NSGraphicsContext -- it existed solely for NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure, the synthesized-right-click poster deleted by Plan 13; a clean cargo build with the feature removed confirms it was never needed by anything else', () => {
    const features = extractObjc2AppKitFeatures(loadCargoToml())
    expect(features).not.toContain('NSGraphicsContext')
  })

  test('the objc2-app-kit dependency line still declares every pre-existing feature this phase relies on', () => {
    const features = extractObjc2AppKitFeatures(loadCargoToml())
    for (const feature of [
      'NSView',
      'NSWindow',
      'NSEvent',
      'NSApplication',
      'block2'
    ]) {
      expect(features).toContain(feature)
    }
  })
})

/**
 * GAP-3 (supply chain, AR-34.1-07 / FOLLOW-UP-1 of 34.1-SECURITY.md): enabling
 * `features = ["tray-icon", "image-png"]` on the `tauri` dependency silently pulled 4
 * registry crates that were not previously in Cargo.lock (`image` 0.25.10, `moxcms` 0.8.1,
 * `pxfm` 0.1.29, `byteorder-lite` 0.1.0), under a plan claim of "no new crate ... no
 * registry fetch of an unaudited package occurs". The assertions above only confirm
 * `tray-icon` is a *declared feature* on Cargo.toml -- they say nothing about what that
 * feature *resolves to* in Cargo.lock. This block pins the full crate-name set so a future
 * feature flip fails a test with an actionable diff instead of sliding through silently.
 *
 * EXPECTED_LOCKFILE_CRATE_NAMES below was machine-generated from the current
 * `src-tauri/Cargo.lock` (`grep '^name = ' Cargo.lock | sed ... | sort -u`), not hand-typed.
 * Re-pinned by quick 261103-wjs after `70f7022af` (gilrs gamepad reader) added 9 crates, and by
 * Phase 79-01 (gamelib-steamcm, the steam-vent tree), and by Phase 82-03 (gamelib-safety,
 * gamelib-testutil, unicode-normalization; its tinyvec dependency was already locked), and by
 * Phase 84-02 (gamelib-log alone: chrono, serde, serde_json and iana-time-zone were already locked),
 * and by Phase 84-08 (the crate-diagnostic bridges: tracing-subscriber, sharded-slab and
 * thread_local; tracing-log is NOT pulled because tracing-subscriber is built with default features
 * off, and a flip that pulls it fails this test), and by Phase 85-06 (gamelib-store and
 * gamelib-store-cli alone: serde, serde_json, indexmap and tempfile were already locked), and by
 * Phase 84-18 (8fcadab94, RUSTSEC-2026-0543: gamelib-log's SystemTz moved from chrono to jiff, which
 * adds jiff, jiff-core, jiff-static, jiff-tzdb, jiff-tzdb-platform, portable-atomic and
 * portable-atomic-util; the operator accepted these crates, operator decision 2026-11-22; chrono
 * stays locked because other crates still use it), and by Phase 86-03 (gamelib-info and
 * gamelib-info-cli alone: reqwest, rustls, url, jiff, tokio, serde and serde_json were already
 * locked, so no third-party name enters the tree), and by Phase 86-12 (md-5 0.10, the one new crate
 * of the phase: the anti-cheat data file's change check; its `digest` and `cfg-if` were already
 * locked, research Package Legitimacy Audit verdict OK), and by Phase 87-02 (gamelib-engine,
 * gamelib-engine-cli, gamelib-wine and gamelib-wine-cli alone: every dependency was already locked,
 * so no third-party name enters the tree), and by Phase 88-03 (gamelib-knownfix, gamelib-knownfix-cli,
 * gamelib-launch and gamelib-launch-cli alone: sha2, flate2, tokio, serde and serde_json were already
 * locked, so no third-party name enters the tree), and by Phase 94-02 (gamelib-humble and
 * gamelib-shortcuts: icns 0.5, the one new crate of the phase (the macOS .icns writer, D-13; default features off so no
 * JPEG 2000 decoder is linked; research Package Legitimacy Audit verdict OK). Its only dependency,
 * byteorder, was already locked, as were reqwest, rustls, url, percent-encoding, regex, jiff,
 * crc32fast, image, tokio, serde and serde_json), and by Phase 94-23 (44da86af6: gamelib-humble's
 * reqwest gains its `gzip`, `brotli` and `deflate` decode features, because Humble's real
 * session-status, library-page and chunk responses are compressed. That adds async-compression,
 * compression-codecs and compression-core, the decoder glue published by the async-compression
 * maintainers that reqwest's decode features have pulled in since 0.12; brotli, flate2 and their
 * own dependencies were already locked. Accepted at the Phase 94 regression gate, operator
 * decision 2026-12-07), and by Phase 91-02 (gamelib-legendary and
 * gamelib-legendary-cli alone: tokio, serde, serde_json and tempfile were already locked, so no
 * third-party name enters the tree), and by Phase 92-03 (gamelib-gog and gamelib-gog-cli alone:
 * every dependency was already locked, so no third-party name enters the tree), and by Phase 92.2-02
 * (gamelib-nile and gamelib-nile-cli alone: the same dependency set as gamelib-gog, all already locked), and by Phase 92.2-08
 * (gamelib-signin alone: gamelib-core, serde, serde_json and tokio, all already locked), and by Phase 92.2-14
 * (gamelib-sideload alone: workspace crates and the dependency set gamelib-gog locks, all already locked), and by Phase 92.2-17
 * (json5 1.3.8, the lenient `fuel.json` reader gamelib-nile needs because the TypeScript used JSON5.parse, and its one new
 * dependency ucd-trie; research Package Legitimacy Audit verdict OK), and by quick 261230-zbz (zcheapstr, a string type
 * zvariant 5.15 needs, by zbus's own author; zip, arbitrary and derive_arbitrary leave with the updater's `zip` feature).
 */
const CARGO_LOCK_PATH = join(__dirname, '..', '..', 'src-tauri', 'Cargo.lock')

function loadCargoLock(): string {
  return readFileSync(CARGO_LOCK_PATH, 'utf-8')
}

/** Unique, sorted crate names from every `[[package]]` entry in Cargo.lock. */
function extractLockfileCrateNames(source: string): string[] {
  const matches = source.match(/^name = "([^"]+)"$/gm) ?? []
  const names = matches.map((line) =>
    defined(line.match(/^name = "([^"]+)"$/)?.[1], 'crate name')
  )
  return Array.from(new Set(names)).sort()
}

// prettier-ignore
const EXPECTED_LOCKFILE_CRATE_NAMES = [
  "adler2", "aes", "aho-corasick", "alloc-no-stdlib", "alloc-stdlib", "android_system_properties",
  "another-steam-totp", "anyhow", "arboard", "array-init", "async-broadcast",
  "async-channel", "async-compression", "async-executor", "async-io", "async-lock", "async-process", "async-recursion",
  "async-signal", "async-stream", "async-stream-impl", "async-task", "async-trait", "atk",
  "atk-sys", "atomic-waker", "autocfg", "aws-lc-rs", "aws-lc-sys", "base64",
  "base64ct", "binrw", "binrw_derive", "bit-set", "bit-vec", "bitflags",
  "block-buffer", "block-padding", "block2", "blocking", "brotli", "brotli-decompressor",
  "bs58", "bumpalo", "bytemuck", "bytemuck_derive", "byteorder", "byteorder-lite",
  "bytes", "cairo-rs", "cairo-sys-rs", "camino", "cargo-platform", "cargo_metadata",
  "cargo_toml", "cbc", "cc", "cesu8", "cfb", "cfg-expr",
  "cfg-if", "cfg_aliases", "chacha20", "chrono", "cipher", "clipboard-win",
  "cmake", "combine", "compression-codecs", "compression-core", "concurrent-queue", "const-oid", "const-random", "const-random-macro",
  "cookie", "core-foundation", "core-foundation-sys", "core-graphics", "core-graphics-types", "cpubits",
  "cpufeatures", "crc", "crc-catalog", "crc32fast", "crossbeam-channel", "crossbeam-utils",
  "crunchy", "crypto-common", "cssparser", "cssparser-macros", "ctor", "ctor-proc-macro",
  "darling", "darling_core", "darling_macro", "dashmap", "data-encoding", "dbus",
  "dbus-secret-service", "der", "deranged", "derive_more", "derive_more-impl",
  "digest", "directories", "dirs", "dirs-sys", "dispatch2", "displaydoc",
  "dlopen2", "dlopen2_derive", "dlv-list", "dom_query", "downcast-rs", "dpi",
  "dtoa", "dtoa-short", "dtor", "dtor-proc-macro", "dunce", "dyn-clone",
  "either", "embed-resource", "embed_plist", "encoding_rs", "endi", "enumflags2",
  "enumflags2_derive", "equivalent", "erased-serde", "errno", "error-code", "event-listener",
  "event-listener-strategy", "fastrand", "fax", "fdeflate", "field-offset", "filetime",
  "find-msvc-tools", "fixedbitset", "flate2", "fnv", "foldhash", "foreign-types",
  "foreign-types-macros", "foreign-types-shared", "form_urlencoded", "fs_extra", "futures-channel", "futures-core",
  "futures-executor", "futures-io", "futures-lite", "futures-macro", "futures-sink", "futures-task",
  "futures-util", "gamelib-app", "gamelib-core", "gamelib-depot", "gamelib-depot-cli", "gamelib-downloads", "gamelib-engine", "gamelib-engine-cli", "gamelib-gog", "gamelib-gog-cli", "gamelib-humble", "gamelib-i18n", "gamelib-info", "gamelib-info-cli", "gamelib-knownfix", "gamelib-knownfix-cli", "gamelib-launch", "gamelib-launch-cli", "gamelib-legendary", "gamelib-legendary-cli", "gamelib-log", "gamelib-nile", "gamelib-nile-cli", "gamelib-proc", "gamelib-safety", "gamelib-scan", "gamelib-scan-cli", "gamelib-shell", "gamelib-shortcuts",
  "gamelib-sideload", "gamelib-signin", "gamelib-steambridge", "gamelib-steambridge-cli", "gamelib-steamcm", "gamelib-steamcm-cli", "gamelib-steamfiles", "gamelib-steamfiles-cli", "gamelib-steaminstall", "gamelib-steamlaunch", "gamelib-steamlib", "gamelib-steampoll", "gamelib-steampoll-cli", "gamelib-steamsvc", "gamelib-store", "gamelib-store-cli", "gamelib-testutil", "gamelib-wine", "gamelib-wine-cli", "gdk", "gdk-pixbuf",
  "gdk-pixbuf-sys", "gdk-sys", "gdkwayland-sys", "gdkx11", "gdkx11-sys", "generic-array",
  "gethostname", "getrandom", "gilrs", "gilrs-core", "gio", "gio-sys",
  "glib", "glib-macros", "glib-sys", "glob", "gobject-sys", "gtk",
  "gtk-sys", "gtk3-macros", "h2", "half", "hashbrown", "heck",
  "hermit-abi", "hex", "hmac", "html5ever", "http", "http-body",
  "http-body-util", "httparse", "hybrid-array", "hyper", "hyper-rustls", "hyper-util",
  "iana-time-zone", "iana-time-zone-haiku", "icns", "ico", "icu_collections", "icu_locale_core", "icu_normalizer",
  "icu_normalizer_data", "icu_properties", "icu_properties_data", "icu_provider", "ident_case", "idna",
  "idna_adapter", "image", "indexmap", "infer", "inotify", "inotify-sys",
  "inout", "ipnet", "is-docker", "is-wsl", "itertools", "itoa",
  "javascriptcore-rs", "javascriptcore-rs-sys", "jiff", "jiff-core", "jiff-static", "jiff-tzdb", "jiff-tzdb-platform", "jni", "jni-macros", "jni-sys", "jni-sys-macros",
  "jobserver", "js-sys", "json-patch", "json5", "jsonptr", "keyboard-types", "keyring",
  "lazy_static", "libappindicator", "libappindicator-sys", "libc", "libdbus-sys", "libloading",
  "libm", "libredox", "libudev-sys", "linux-raw-sys", "litemap", "lock_api",
  "log", "lru-slab", "lzma-sys", "mac-notification-sys", "markup5ever", "md-5", "memchr",
  "memoffset", "mime", "minisign-verify", "miniz_oxide", "mio", "moxcms",
  "muda", "ndk", "ndk-sys", "new_debug_unreachable", "nix", "nom",
  "notify-rust", "num-bigint-dig", "num-conv", "num-integer", "num-iter", "num-traits",
  "num_enum", "num_enum_derive", "objc2", "objc2-app-kit", "objc2-cloud-kit", "objc2-core-data",
  "objc2-core-foundation", "objc2-core-graphics", "objc2-core-image", "objc2-core-location", "objc2-core-text", "objc2-encode",
  "objc2-exception-helper", "objc2-foundation", "objc2-io-kit", "objc2-io-surface", "objc2-osa-kit", "objc2-quartz-core",
  "objc2-ui-kit", "objc2-user-notifications", "objc2-web-kit", "once_cell", "open", "openssl-probe",
  "option-ext", "ordered-multimap", "ordered-stream", "os_pipe", "osakit", "owo-colors",
  "pango", "pango-sys", "parking", "parking_lot", "parking_lot_core", "pem-rfc7468",
  "percent-encoding", "petgraph", "phf", "phf_codegen", "phf_generator", "phf_macros",
  "phf_shared", "pin-project-lite", "piper", "pkcs1", "pkcs8", "pkg-config",
  "plist", "png", "polling", "portable-atomic", "portable-atomic-util", "potential_utf", "powerfmt", "ppv-lite86",
  "precomputed-hash", "proc-macro-crate", "proc-macro-error", "proc-macro-error-attr", "proc-macro2", "prost",
  "prost-derive", "protobuf", "protobuf-support", "pxfm", "quick-error", "quick-xml",
  "quinn", "quinn-proto", "quinn-udp", "quote", "r-efi", "rand",
  "rand_chacha", "rand_core", "rand_pcg", "raw-window-handle", "redox_syscall", "redox_users",
  "ref-cast", "ref-cast-impl", "regex", "regex-automata", "regex-syntax", "reqwest",
  "rfd", "ring", "rsa", "rust-ini", "rustc-hash", "rustc_version",
  "rustix", "rustls", "rustls-native-certs", "rustls-pki-types", "rustls-platform-verifier", "rustls-platform-verifier-android",
  "rustls-webpki", "rustversion", "same-file", "schannel", "schemars", "schemars_derive",
  "scopeguard", "security-framework", "security-framework-sys", "selectors", "semver", "serde",
  "serde-untagged", "serde_core", "serde_derive", "serde_derive_internals", "serde_json", "serde_repr",
  "serde_spanned", "serde_with", "serde_with_macros", "serialize-to-javascript", "serialize-to-javascript-impl", "servo_arc",
  "sha-1", "sha1", "sha1_smol", "sha2", "sharded-slab", "shlex",
  "signal-hook-registry", "signature", "simd-adler32", "simd_cesu8",
  "simdutf8", "siphasher", "slab", "smallvec", "socket2", "softbuffer",
  "soup3", "soup3-sys", "spin", "spki", "stable_deref_trait", "steam-machine-id",
  "steam-vent", "steam-vent-core", "steam-vent-crypto", "steam-vent-proto", "steam-vent-proto-common", "steam-vent-proto-steam",
  "steamid-ng", "string_cache", "string_cache_codegen", "strsim", "subtle", "swift-rs",
  "syn", "sync_wrapper", "synstructure", "system-configuration", "system-configuration-sys", "system-deps",
  "tao", "tao-macros", "tar", "target-lexicon", "tauri", "tauri-build",
  "tauri-codegen", "tauri-macros", "tauri-plugin", "tauri-plugin-clipboard-manager", "tauri-plugin-deep-link", "tauri-plugin-dialog",
  "tauri-plugin-fs", "tauri-plugin-notification", "tauri-plugin-opener", "tauri-plugin-updater", "tauri-runtime",
  "tauri-runtime-wry", "tauri-utils", "tauri-winres", "tauri-winrt-notification", "tempfile", "tendril",
  "thiserror", "thiserror-impl", "thread_local", "tiff", "time", "time-core", "time-macros",
  "tiny-keccak", "tinystr", "tinyvec", "tinyvec_macros", "tokio", "tokio-macros",
  "tokio-rustls", "tokio-stream", "tokio-tungstenite", "tokio-util", "toml", "toml_datetime",
  "toml_edit", "toml_parser", "toml_writer", "tower", "tower-http", "tower-layer",
  "tower-service", "tracing", "tracing-attributes", "tracing-core", "tracing-subscriber", "tray-icon", "tree_magic_mini",
  "try-lock", "tungstenite", "typeid", "typenum", "ucd-trie", "uds_windows", "unic-char-property",
  "unic-char-range", "unic-common", "unic-ucd-ident", "unic-ucd-version", "unicode-ident", "unicode-normalization", "unicode-segmentation",
  "untrusted", "url", "urlpattern", "utf8_iter", "uuid", "vec_map",
  "version-compare", "version_check", "vswhom", "vswhom-sys", "walkdir", "want",
  "wasi", "wasip2", "wasm-bindgen", "wasm-bindgen-futures", "wasm-bindgen-macro", "wasm-bindgen-macro-support",
  "wasm-bindgen-shared", "wasm-streams", "wayland-backend", "wayland-client", "wayland-protocols", "wayland-protocols-wlr",
  "wayland-scanner", "wayland-sys", "web-sys", "web-time", "web_atoms", "webkit2gtk",
  "webkit2gtk-sys", "webpki-root-certs", "webpki-roots", "webview2-com", "webview2-com-macros", "webview2-com-sys",
  "weezl", "winapi", "winapi-i686-pc-windows-gnu", "winapi-util", "winapi-x86_64-pc-windows-gnu", "window-vibrancy",
  "windows", "windows-collections", "windows-core", "windows-future", "windows-implement", "windows-interface",
  "windows-link", "windows-numerics", "windows-registry", "windows-result", "windows-strings", "windows-sys",
  "windows-targets", "windows-threading", "windows-version", "windows_aarch64_gnullvm", "windows_aarch64_msvc", "windows_i686_gnu",
  "windows_i686_gnullvm", "windows_i686_msvc", "windows_x86_64_gnu", "windows_x86_64_gnullvm", "windows_x86_64_msvc", "winnow",
  "winreg", "wit-bindgen", "wl-clipboard-rs", "writeable", "wry", "x11",
  "x11-dl", "x11rb", "x11rb-protocol", "xattr", "xz2", "yoke",
  "yoke-derive", "zbus", "zbus_macros", "zbus_names", "zcheapstr", "zerocopy", "zerocopy-derive",
  "zerofrom", "zerofrom-derive", "zeroize", "zeroize_derive", "zerotrie", "zerovec",
  "zerovec-derive", "zlib-rs", "zmij", "zstd", "zstd-safe",
  "zstd-sys", "zune-core", "zune-jpeg", "zvariant", "zvariant_derive", "zvariant_utils",
]

describe('Cargo.lock crate-name set pin (AR-34.1-07 / FOLLOW-UP-1, GAP-3)', () => {
  test('the full unique crate-name set in Cargo.lock matches the checked-in pin', () => {
    const actual = extractLockfileCrateNames(loadCargoLock())
    const added = actual.filter(
      (name) => !EXPECTED_LOCKFILE_CRATE_NAMES.includes(name)
    )
    const removed = EXPECTED_LOCKFILE_CRATE_NAMES.filter(
      (name) => !actual.includes(name)
    )
    if (added.length > 0 || removed.length > 0) {
      throw new Error(
        'Cargo.lock crate-name set has changed since it was pinned by this test ' +
          '(see 34.1-SECURITY.md AR-34.1-07 / FOLLOW-UP-1).\n' +
          `Appeared: ${added.length > 0 ? added.join(', ') : '(none)'}\n` +
          `Disappeared: ${removed.length > 0 ? removed.join(', ') : '(none)'}\n` +
          'If this change is intentional (e.g. a deliberate feature flip), update ' +
          'EXPECTED_LOCKFILE_CRATE_NAMES in cargoFeatures.test.ts and re-run the supply-chain ' +
          'review before accepting the new crates.'
      )
    }
    expect(actual).toEqual(EXPECTED_LOCKFILE_CRATE_NAMES)
  })

  test('the four crates disclosed under AR-34.1-07 are present in both Cargo.lock and the pin', () => {
    const actual = extractLockfileCrateNames(loadCargoLock())
    for (const crate of ['image', 'moxcms', 'pxfm', 'byteorder-lite']) {
      expect(actual).toContain(crate)
      expect(EXPECTED_LOCKFILE_CRATE_NAMES).toContain(crate)
    }
  })
})

/**
 * Quick 261204-djh: on Linux, rfd's GTK3 backend shows a native message box's description through
 * `gtk_message_dialog_format_secondary_text`. rfd 0.16.0 and 0.17.0 to 0.17.2 pass the description
 * to it AS the printf format, so a `%` in a game title, wine name or error string reads an argument
 * that was never passed (garbage text, a crash on `%s`, a memory write on `%n`). 0.16.1 and 0.18.0
 * pass `"%s"` first (read from each release's `src/backend/gtk3/message_dialog.rs`).
 *
 * tauri-plugin-dialog 2.8.x requires `rfd ^0.17`, so a plugin upgrade can bring the bug back with
 * no compile error once the direct dependency is bumped to match. These tests fail on any Cargo.lock
 * rfd entry, or a Cargo.toml floor, that is a release without the fix. Versions after 0.18 are
 * assumed to keep it, which upstream master carries.
 */
function rfdGtkDescriptionIsNotAFormat(version: string): boolean {
  const bare = version.trim().replace(/^[\^=]/, '')
  const parts = bare.split('.')
  if (
    parts.length < 2 ||
    parts.length > 3 ||
    !parts.every((p) => /^\d+$/.test(p))
  ) {
    throw new Error(`Cannot parse rfd version or requirement: "${version}"`)
  }
  const [major, minor, patch] = parts.map(Number)
  if (major === undefined || minor === undefined) {
    throw new Error(`Cannot parse rfd version or requirement: "${version}"`)
  }
  if (major >= 1) return true
  if (minor >= 18) return true
  return minor === 16 && patch !== undefined && patch >= 1
}

/** Every `version = "..."` of a `[[package]]` entry named exactly `name` in Cargo.lock. */
function extractLockfilePackageVersions(
  source: string,
  name: string
): string[] {
  const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const pattern = new RegExp(
    `^name = "${escaped}"\\r?\\nversion = "([^"]+)"$`,
    'gm'
  )
  return Array.from(source.matchAll(pattern), (match) =>
    defined(match[1], `${name} version`)
  )
}

function extractRfdVersionRequirement(source: string): string {
  const lineMatch = source.match(/^rfd\s*=\s*\{[^}]*\}/m)
  if (!lineMatch) {
    throw new Error('No `rfd = { ... }` dependency line found in Cargo.toml')
  }
  const versionMatch = lineMatch[0].match(/version\s*=\s*"([^"]+)"/)
  if (!versionMatch) {
    throw new Error('No `version = "..."` found on the rfd dependency line')
  }
  return defined(versionMatch[1], 'rfd version requirement')
}

describe('quick 261204-djh rfd GTK3 message description is shown as given, not read as a printf format', () => {
  test.each([
    ['0.16.1', true],
    ['0.16.9', true],
    ['0.18.0', true],
    ['0.19.0', true],
    ['^0.16.1', true],
    ['0.16.0', false],
    ['0.17.0', false],
    ['0.17.2', false],
    ['0.15.3', false],
    ['0.16', false]
  ])(
    'rfd %s is accepted as passing the description through "%%s": %s',
    (version, fixed) => {
      expect(rfdGtkDescriptionIsNotAFormat(version)).toBe(fixed)
    }
  )

  test('a garbled version requirement throws instead of passing', () => {
    expect(() => rfdGtkDescriptionIsNotAFormat('0.x.1')).toThrow()
  })

  test('every rfd entry in Cargo.lock is a release whose GTK3 backend passes "%s" first', () => {
    const versions = extractLockfilePackageVersions(loadCargoLock(), 'rfd')
    expect(versions.length).toBeGreaterThan(0)
    const unfixed = versions.filter((v) => !rfdGtkDescriptionIsNotAFormat(v))
    if (unfixed.length > 0) {
      throw new Error(
        `Cargo.lock resolves rfd to ${unfixed.join(', ')}, whose GTK3 backend reads a message ` +
          'box description as a printf format. Keep rfd on a release that passes "%s" first ' +
          '(0.16.1+ within 0.16, or 0.18+). See ' +
          '.planning/todos/completed/2026-12-04-rfd-gtk-message-text-is-a-printf-format.md'
      )
    }
  })

  test('the Cargo.toml rfd floor is a release whose GTK3 backend passes "%s" first', () => {
    const requirement = extractRfdVersionRequirement(loadCargoToml())
    expect(rfdGtkDescriptionIsNotAFormat(requirement)).toBe(true)
  })
})
