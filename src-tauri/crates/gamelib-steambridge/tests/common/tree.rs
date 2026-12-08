//! Tree seeding and tree comparison for the families that walk or write a game folder (95-08: `walk` and
//! `originals`; 95-10 `place` reuses them).
//!
//! The oracle (`steamBridgeOracle/treeSpec.ts`, `fixtureTrees.ts`) records each case's tree as a declarative
//! list in `seed.config.tree`, and a manifest of the game folder after each step in the step's `tree`. This
//! file rebuilds the first and recomputes the second, so a Rust replay is held to the TypeScript's bytes:
//!
//! ```text
//! { path, text } | { path, base64 } | { path, importPe: { plus, dlls, trailingAscii? } }
//! | { path, managedPe: { machine?, clr?, clrFlags?, moduleRefs?, implMaps? }, utf16Tail? }
//! | { path, symlink } | { path, dir: true } | { template, count, text }     (+ base: "game" | "home")
//! ```
//!
//! The PEs come from ports of the two synthetic builders (`importPe.ts`, `managedPe.ts`); no byte of a real
//! game binary is held anywhere. A symlink needs the unix API, so a case that seeds one is unix-only (the
//! families that use this file are, too).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};
use sha1::{Digest, Sha1};

use super::{Case, FakeHome, Step};

/// `BRIDGE_BOTTLE_PREFIX` of `fixtureTrees.ts`: per-game bottles are `<this>-<appId>`.
const BRIDGE_BOTTLE_PREFIX: &str = "GameLibSteamBridge";

const PE_OFFSET: usize = 0x80;

// ---------------------------------------------------------------------------------------------
// The synthetic PE builders
// ---------------------------------------------------------------------------------------------

fn put_u16(buf: &mut [u8], at: usize, value: u16) {
    buf[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(buf: &mut [u8], at: usize, value: u32) {
    buf[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// `buildImportPe` (`importPe.ts`): a minimal valid PE32 / PE32+ with one section holding the import
/// descriptor table and the DLL names.
pub fn build_import_pe(plus: bool, dlls: &[String], trailing_ascii: Option<&str>) -> Vec<u8> {
    const SECTION_VA: usize = 0x1000;
    const SECTION_RAW: usize = 0x400;
    const SECTION_SIZE: usize = 0x8000;
    let mut base = vec![0u8; SECTION_RAW + SECTION_SIZE];
    base[0..2].copy_from_slice(b"MZ");
    put_u32(&mut base, 0x3c, PE_OFFSET as u32);
    put_u32(&mut base, PE_OFFSET, 0x0000_4550);
    put_u16(&mut base, PE_OFFSET + 4, if plus { 0x8664 } else { 0x14c });
    put_u16(&mut base, PE_OFFSET + 6, 1);
    let opt_size = if plus { 240 } else { 224 };
    put_u16(&mut base, PE_OFFSET + 20, opt_size as u16);
    let opt = PE_OFFSET + 24;
    put_u16(&mut base, opt, if plus { 0x20b } else { 0x10b });
    put_u32(&mut base, opt + if plus { 108 } else { 92 }, 16);
    let dirs = opt + if plus { 112 } else { 96 };

    let sec = opt + opt_size;
    base[sec..sec + 6].copy_from_slice(b".idata");
    put_u32(&mut base, sec + 8, SECTION_SIZE as u32);
    put_u32(&mut base, sec + 12, SECTION_VA as u32);
    put_u32(&mut base, sec + 16, SECTION_SIZE as u32);
    put_u32(&mut base, sec + 20, SECTION_RAW as u32);

    let mut cursor = (dlls.len() + 1) * 20;
    for (i, name) in dlls.iter().enumerate() {
        let at = SECTION_RAW + cursor;
        base[at..at + name.len()].copy_from_slice(name.as_bytes());
        let d = SECTION_RAW + i * 20;
        put_u32(&mut base, d + 12, (SECTION_VA + cursor) as u32);
        put_u32(&mut base, d + 16, (SECTION_VA + 0x7000) as u32);
        cursor += name.len() + 1;
    }
    put_u32(&mut base, dirs + 8, SECTION_VA as u32);
    put_u32(&mut base, dirs + 8 + 4, ((dlls.len() + 1) * 20) as u32);
    if let Some(tail) = trailing_ascii {
        base.extend(tail.chars().map(|c| c as u32 as u8));
    }
    base
}

/// `buildManagedPe` (`managedPe.ts`) for the JSON-safe options a golden records (`ManagedPeSpec`): a
/// minimal PE32 with a CLR header and an ECMA-335 metadata root holding a `#~` stream (MethodDef,
/// ModuleRef, ImplMap tables only) and a `#Strings` heap. The hostile knobs of the TypeScript builder are
/// not carried (no golden uses one).
pub fn build_managed_pe(spec: &Value) -> Vec<u8> {
    const SECTION_VA: usize = 0x1000;
    const SECTION_RAW: usize = 0x200;
    let clr = spec["clr"].as_bool().unwrap_or(true);
    let module_refs: Vec<String> = spec["moduleRefs"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let impl_maps: Vec<(String, u16)> = spec["implMaps"]
        .as_array()
        .map(|l| {
            l.iter()
                .map(|m| {
                    (
                        m["name"].as_str().unwrap_or_default().to_string(),
                        m["module"].as_u64().unwrap_or(0) as u16,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let method_def_rows = impl_maps.len();

    // #Strings heap
    let mut heap: Vec<u8> = vec![0];
    let mut known: BTreeMap<String, usize> = BTreeMap::new();
    let mut add_string = |s: &str, heap: &mut Vec<u8>| -> usize {
        if let Some(at) = known.get(s) {
            return *at;
        }
        let at = heap.len();
        heap.extend(s.chars().map(|c| c as u32 as u8));
        heap.push(0);
        known.insert(s.to_string(), at);
        at
    };
    let mr_idx: Vec<usize> = module_refs
        .iter()
        .map(|s| add_string(s, &mut heap))
        .collect();
    let im_idx: Vec<usize> = impl_maps
        .iter()
        .map(|(n, _)| add_string(n, &mut heap))
        .collect();
    while !heap.len().is_multiple_of(4) {
        heap.push(0);
    }

    // #~ stream (2-byte string indexes)
    let str_w = 2;
    let mf_w = if method_def_rows >= 1 << 15 { 4 } else { 2 };
    let mut present: Vec<(u32, u32)> = Vec::new();
    if method_def_rows > 0 {
        present.push((0x06, method_def_rows as u32));
    }
    if !module_refs.is_empty() {
        present.push((0x1a, module_refs.len() as u32));
    }
    if !impl_maps.is_empty() {
        present.push((0x1c, impl_maps.len() as u32));
    }
    let md_row_size = 8 + str_w + 2 + 2;
    let mr_row_size = str_w;
    let im_row_size = 2 + mf_w + str_w + 2;
    let tilde_header = 24 + 4 * present.len();
    let mut tilde = vec![
        0u8;
        tilde_header
            + method_def_rows * md_row_size
            + module_refs.len() * mr_row_size
            + impl_maps.len() * im_row_size
    ];
    let mut valid_lo: u32 = 0;
    for (table, _) in &present {
        valid_lo |= 1 << table;
    }
    put_u32(&mut tilde, 8, valid_lo);
    for (i, (_, rows)) in present.iter().enumerate() {
        put_u32(&mut tilde, 24 + 4 * i, *rows);
    }
    let mut at = tilde_header + method_def_rows * md_row_size;
    let write_idx = |buf: &mut [u8], at: usize, value: usize, width: usize| {
        if width == 4 {
            put_u32(buf, at, value as u32);
        } else {
            put_u16(buf, at, value as u16);
        }
    };
    for idx in &mr_idx {
        write_idx(&mut tilde, at, *idx, str_w);
        at += mr_row_size;
    }
    for (i, (_, module)) in impl_maps.iter().enumerate() {
        put_u16(&mut tilde, at, 0x0100);
        write_idx(&mut tilde, at + 2, ((i + 1) << 1) | 1, mf_w);
        write_idx(&mut tilde, at + 2 + mf_w, im_idx[i], str_w);
        put_u16(&mut tilde, at + 2 + mf_w + str_w, *module);
        at += im_row_size;
    }

    // metadata root
    let version = b"v4.0.30319\0\0";
    let names = ["#~", "#Strings"];
    let name_bufs: Vec<Vec<u8>> = names
        .iter()
        .map(|n| {
            let mut b = vec![0u8; (n.len() + 1 + 3) & !3];
            b[..n.len()].copy_from_slice(n.as_bytes());
            b
        })
        .collect();
    let root_fixed = 16 + version.len() + 4;
    let headers_len: usize = name_bufs.iter().map(|b| 8 + b.len()).sum();
    let data_start = root_fixed + headers_len;
    let tilde_offset = data_start;
    let strings_offset = data_start + tilde.len();
    let mut root = vec![0u8; data_start];
    put_u32(&mut root, 0, 0x424a_5342);
    put_u16(&mut root, 4, 1);
    put_u16(&mut root, 6, 1);
    put_u32(&mut root, 12, version.len() as u32);
    root[16..16 + version.len()].copy_from_slice(version);
    put_u16(&mut root, 16 + version.len() + 2, names.len() as u16);
    let mut hc = root_fixed;
    for (i, name_buf) in name_bufs.iter().enumerate() {
        let (off, size) = if i == 0 {
            (tilde_offset, tilde.len())
        } else {
            (strings_offset, heap.len())
        };
        put_u32(&mut root, hc, off as u32);
        put_u32(&mut root, hc + 4, size as u32);
        root[hc + 8..hc + 8 + name_buf.len()].copy_from_slice(name_buf);
        hc += 8 + name_buf.len();
    }
    let mut metadata = root;
    metadata.extend_from_slice(&tilde);
    metadata.extend_from_slice(&heap);

    // PE
    let clr_header_size = 72;
    let mut section = vec![
        0u8;
        if clr {
            clr_header_size + metadata.len()
        } else {
            clr_header_size
        }
    ];
    if clr {
        put_u32(&mut section, 0, clr_header_size as u32);
        put_u32(&mut section, 8, (SECTION_VA + clr_header_size) as u32);
        put_u32(&mut section, 12, metadata.len() as u32);
        put_u32(
            &mut section,
            16,
            spec["clrFlags"].as_u64().unwrap_or(0x1) as u32,
        );
        section[clr_header_size..].copy_from_slice(&metadata);
    }
    let mut buf = vec![0u8; SECTION_RAW + section.len()];
    buf[0..2].copy_from_slice(b"MZ");
    put_u32(&mut buf, 0x3c, PE_OFFSET as u32);
    put_u32(&mut buf, PE_OFFSET, 0x0000_4550);
    put_u16(
        &mut buf,
        PE_OFFSET + 4,
        spec["machine"].as_u64().unwrap_or(0x14c) as u16,
    );
    put_u16(&mut buf, PE_OFFSET + 6, 1);
    put_u16(&mut buf, PE_OFFSET + 20, 224);
    let opt = PE_OFFSET + 24;
    put_u16(&mut buf, opt, 0x10b);
    put_u32(&mut buf, opt + 92, 16);
    if clr {
        put_u32(&mut buf, opt + 96 + 14 * 8, SECTION_VA as u32);
        put_u32(&mut buf, opt + 96 + 14 * 8 + 4, clr_header_size as u32);
    }
    let sec = opt + 224;
    buf[sec..sec + 5].copy_from_slice(b".text");
    put_u32(&mut buf, sec + 8, section.len() as u32);
    put_u32(&mut buf, sec + 12, SECTION_VA as u32);
    put_u32(&mut buf, sec + 16, section.len() as u32);
    put_u32(&mut buf, sec + 20, SECTION_RAW as u32);
    buf[SECTION_RAW..].copy_from_slice(&section);
    buf
}

/// Standard base64 (RFC 4648, padded or not), enough for a golden's `base64` entry.
fn decode_base64(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Seeding
// ---------------------------------------------------------------------------------------------

/// `<root>/<rel>`, refusing anything that escapes `root`.
fn under(root: &Path, rel: &str) -> PathBuf {
    assert!(
        !rel.is_empty() && !rel.starts_with('/') && !rel.split('/').any(|part| part == ".."),
        "tree spec path {rel:?} escapes {}",
        root.display()
    );
    rel.split('/')
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

fn write_deep(file: &Path, content: &[u8]) {
    fs::create_dir_all(file.parent().expect("a file has a parent")).expect("create a tree folder");
    fs::write(file, content).expect("write a tree file");
}

#[cfg(unix)]
fn make_symlink(target: &str, link: &Path) {
    std::os::unix::fs::symlink(target, link).expect("seed a symlink");
}

#[cfg(not(unix))]
fn make_symlink(_target: &str, _link: &Path) {
    panic!("a case that seeds a symlink is unix-only");
}

/// `buildTree`: builds `entries` under `game_dir` (and `home` for the entries that say so).
pub fn build_tree(home: &Path, game_dir: &Path, entries: &Value) {
    let home_text = home.to_string_lossy().into_owned();
    for entry in entries.as_array().map(Vec::as_slice).unwrap_or_default() {
        let root = if entry["base"].as_str() == Some("home") {
            home
        } else {
            game_dir
        };
        if let Some(template) = entry["template"].as_str() {
            let count = entry["count"].as_u64().expect("a template has a count");
            let text = entry["text"].as_str().unwrap_or_default();
            for i in 0..count {
                let rel = template.replace("{i}", &format!("{i:04}"));
                write_deep(&under(root, &rel), text.as_bytes());
            }
            continue;
        }
        let full = under(root, entry["path"].as_str().expect("an entry has a path"));
        if let Some(text) = entry["text"].as_str() {
            write_deep(&full, text.as_bytes());
        } else if let Some(b64) = entry["base64"].as_str() {
            write_deep(&full, &decode_base64(b64));
        } else if entry.get("importPe").is_some() {
            let spec = &entry["importPe"];
            let dlls: Vec<String> = spec["dlls"]
                .as_array()
                .map(|l| {
                    l.iter()
                        .filter_map(|s| s.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let plus = spec["plus"].as_bool().unwrap_or(false);
            write_deep(
                &full,
                &build_import_pe(plus, &dlls, spec["trailingAscii"].as_str()),
            );
        } else if entry.get("managedPe").is_some() {
            let mut bytes = build_managed_pe(&entry["managedPe"]);
            if let Some(tail) = entry["utf16Tail"].as_str() {
                for unit in tail.encode_utf16() {
                    bytes.extend_from_slice(&unit.to_le_bytes());
                }
            }
            write_deep(&full, &bytes);
        } else if let Some(target) = entry["symlink"].as_str() {
            fs::create_dir_all(full.parent().expect("a link has a parent"))
                .expect("create a folder");
            make_symlink(&target.replace("<HOME>", &home_text), &full);
        } else {
            fs::create_dir_all(&full).expect("create a tree folder");
        }
    }
}

/// The bridge bottle of `app_id` under `home` and its game folder, as `seedBridgeBottle` lays them out:
/// `cxbottle.conf`, the `appmanifest_<id>.acf`, and the empty `steamapps/common/<installdir>`.
pub fn seed_bridge_bottle(home: &Path, app_id: &str, installdir: &str) -> (PathBuf, PathBuf) {
    let bottle = ["Library", "Application Support", "CrossOver", "Bottles"]
        .iter()
        .fold(home.to_path_buf(), |p, s| p.join(s))
        .join(format!("{BRIDGE_BOTTLE_PREFIX}-{app_id}"));
    let steamapps = bottle
        .join("drive_c")
        .join("Program Files (x86)")
        .join("Steam")
        .join("steamapps");
    write_deep(&bottle.join("cxbottle.conf"), b"[Bottle]\n");
    let acf = [
        "\"AppState\"".to_string(),
        "{".to_string(),
        format!("\t\"appid\"\t\t\"{app_id}\""),
        format!("\t\"installdir\"\t\t\"{installdir}\""),
        "\t\"StateFlags\"\t\t\"4\"".to_string(),
        "}".to_string(),
        String::new(),
    ]
    .join("\n");
    write_deep(
        &steamapps.join(format!("appmanifest_{app_id}.acf")),
        acf.as_bytes(),
    );
    let game = steamapps.join("common").join(installdir);
    fs::create_dir_all(&game).expect("create the game folder");
    (bottle, game)
}

// ---------------------------------------------------------------------------------------------
// Manifests
// ---------------------------------------------------------------------------------------------

fn sha1_hex(bytes: &[u8]) -> String {
    Sha1::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A `steam_api*.dll` or a `*.gamelib-orig`: the files whose bytes the placement rules decide
/// (`HASHED` of `fixtureTrees.ts`, case-insensitive).
fn is_hashed(name: &str) -> bool {
    let lower = name.to_lowercase();
    (lower.starts_with("steam_api") && lower.ends_with(".dll")) || lower.ends_with(".gamelib-orig")
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            walk_files(&entry.path(), out);
        } else {
            out.push(entry.path());
        }
    }
}

fn relative_text(root: &Path, full: &Path) -> String {
    full.strip_prefix(root)
        .expect("a file under its root")
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// `treeManifest`: every file under `game_dir` as `{ path, size }` (a forward-slash path relative to it,
/// sorted by path), plus `sha1` for the `steam_api*.dll` and `*.gamelib-orig` files only; a symlink is
/// `{ path, size: 0, link: true }`, never what it points at.
pub fn tree_manifest(game_dir: &Path) -> Value {
    let mut files = Vec::new();
    walk_files(game_dir, &mut files);
    let mut rows: Vec<(String, Value)> = files
        .iter()
        .map(|full| {
            let rel = relative_text(game_dir, full);
            let meta = fs::symlink_metadata(full).expect("stat a tree file");
            if meta.file_type().is_symlink() {
                return (rel.clone(), json!({ "path": rel, "size": 0, "link": true }));
            }
            let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
            let mut row = json!({ "path": rel, "size": meta.len() });
            if is_hashed(&name) {
                let bytes = fs::read(full).expect("read a hashed file");
                row["sha1"] = json!(sha1_hex(&bytes));
            }
            (rel, row)
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Array(rows.into_iter().map(|(_, row)| row).collect())
}

/// Every file under `home` as `<HOME>/`-relative text with forward slashes (a symlink counts as a file),
/// the oracle's `listFiles`.
pub fn list_files(home: &Path) -> BTreeSet<String> {
    let mut files = Vec::new();
    walk_files(home, &mut files);
    files
        .iter()
        .map(|full| format!("<HOME>/{}", relative_text(home, full)))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// A seeded case
// ---------------------------------------------------------------------------------------------

/// A case's bridge bottle with its tree built, and the file listing every step's `files` diffs against.
pub struct SeededTree {
    pub app_id: String,
    pub bottle_dir: PathBuf,
    pub game_dir: PathBuf,
    baseline: BTreeSet<String>,
}

impl SeededTree {
    /// Seeds `case`'s `seed.config` (`appId`, `installdir`, `tree`) into `home`.
    pub fn seed(case: &Case, home: &FakeHome) -> SeededTree {
        let config = case.seed_config().expect("a tree case has a seed config");
        let app_id = config["appId"].as_str().expect("an appId").to_string();
        let installdir = config["installdir"].as_str().expect("an installdir");
        let (bottle_dir, game_dir) = seed_bridge_bottle(home.path(), &app_id, installdir);
        if let Some(tree) = case.seed_tree() {
            build_tree(home.path(), &game_dir, tree);
        }
        SeededTree {
            app_id,
            bottle_dir,
            game_dir,
            baseline: list_files(home.path()),
        }
    }

    /// A path in the game folder, from a recorded `/`-separated relative path.
    pub fn game_path(&self, rel: &str) -> PathBuf {
        rel.split('/')
            .fold(self.game_dir.clone(), |p, part| p.join(part))
    }

    /// Closes a step: the step's `tree` (when recorded) against the game folder now, and its
    /// `files.created` / `files.removed` against what changed under `home` since the last step (or the
    /// seed). Every difference is pushed to `problems`, naming `at`.
    pub fn check_step(
        &mut self,
        home: &FakeHome,
        step: &Step,
        at: &str,
        problems: &mut Vec<String>,
    ) {
        if let Some(want) = step.tree() {
            let got = tree_manifest(&self.game_dir);
            if &got != want {
                problems.push(format!("{at}: tree recorded {want}, the Rust left {got}"));
            }
        }
        let now = list_files(home.path());
        let created: Vec<&String> = now.difference(&self.baseline).collect();
        let removed: Vec<&String> = self.baseline.difference(&now).collect();
        let sorted_strings = |list: Vec<Value>| -> Vec<String> {
            let mut out: Vec<String> = list
                .iter()
                .map(|v| v.as_str().unwrap_or_default().to_string())
                .collect();
            out.sort();
            out
        };
        let want_created = sorted_strings(step.files_created());
        let want_removed = sorted_strings(step.files_removed());
        if created.iter().map(|s| s.as_str()).collect::<Vec<_>>() != want_created {
            problems.push(format!(
                "{at}: files.created recorded {want_created:?}, the Rust created {created:?}"
            ));
        }
        if removed.iter().map(|s| s.as_str()).collect::<Vec<_>>() != want_removed {
            problems.push(format!(
                "{at}: files.removed recorded {want_removed:?}, the Rust removed {removed:?}"
            ));
        }
        self.baseline = now;
    }
}
