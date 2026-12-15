//! Loader entitlements, ad hoc re-signing and the xattr scrub of a clone (`runnerEntitlements.ts`, Phase 97.1-04).
//!
//! A clone's loaders (`lib/wine/x86_64-unix/wine` and `bin/wineloader`) are re-signed ad hoc with the hardened runtime and
//! the dyld environment entitlement, so `DYLD_*` variables reach the wine processes the overlay and the DRM mode launch.
//! The dump of what a loader holds ([`dump_loader_entitlements`]) reads only `<key>..</key><true/>` pairs; anything else
//! reads as unreadable, so a dump that is not exactly a flat dictionary of booleans never reaches the signer
//! (T-97.1-11). [`SignMode::Strict`] (the DRM policy) accepts exactly the five stock keys, or those and dyld, and signs
//! exactly the six; [`SignMode::Derived`] (the overlay policy) keeps every key the loader has and adds dyld.
//!
//! The stock loader is kept beside the signed one as `<loader>.gamelib-orig`, made exclusive-create, so a second run never
//! overwrites the original. The entitlements plist is written exclusive-create at mode 0600 inside the partial directory
//! the clone is being built in and removed once the signature is checked.
//!
//! Every program runs through the [`RunToolPort`]. A refusal is a fixed-shape cause (T-28-04); where the TypeScript passed
//! Node's own error text through (a path in it), a failure to copy or write is a fixed word here.

use std::cmp::Ordering;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

use super::fs::{basename, join, remove_inside};
use super::ports::RunToolPort;
use super::{
    SignMode, DLL_REL, LOADER_REL, NTDLL_REL, SO_REL, TOOL_CODESIGN, TOOL_XATTR, WINELOADER_REL,
};
use crate::head::notices::is_js_space;

/// The entitlement that lets `DYLD_*` variables reach a hardened process.
pub const DYLD_ENTITLEMENT: &str = "com.apple.security.cs.allow-dyld-environment-variables";

/// The five entitlements CrossOver's loaders carry as shipped.
pub const STOCK_LOADER_ENTITLEMENTS: [&str; 5] = [
    "com.apple.security.cs.allow-unsigned-executable-memory",
    "com.apple.security.cs.disable-executable-page-protection",
    "com.apple.security.cs.disable-library-validation",
    "com.apple.security.device.audio-input",
    "com.apple.security.device.camera",
];

/// The most UTF-16 units of the signer's stderr a failure's cause keeps (`sign.stderr.slice(0, 80)`).
const STDERR_UNITS: usize = 80;

/// Why the stock copy of a loader could not be made (the TypeScript passed Node's `EEXIST ... copyfile '<path>'` through).
pub const COPY_FAILED: &str = "cannot copy the stock loader";

/// Why the entitlements plist could not be written.
pub const PLIST_FAILED: &str = "cannot write the entitlements plist";

/// JavaScript's default `Array.prototype.sort` for strings: by UTF-16 code unit.
fn js_cmp(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `parseEntitlementKeys`: the keys of the first dictionary in a `codesign --xml` dump, when it holds nothing but
/// `<key>..</key><true/>` pairs (a key of one to 200 UTF-16 units, any whitespace between the pair's two tags and around
/// the pairs). `None` for anything else: no plist, no dictionary, a value that is not `true`, a nested value, or text
/// outside the pairs.
pub fn parse_entitlement_keys(stdout: &str) -> Option<Vec<String>> {
    let start = [stdout.find("<?xml"), stdout.find("<plist")]
        .into_iter()
        .flatten()
        .min()?;
    let text = &stdout[start..];
    let open = text.find("<dict>")?;
    let close = text.rfind("</dict>")?;
    if close < open {
        return None;
    }
    let from = open + "<dict>".len();
    let inner = if from <= close {
        &text[from..close]
    } else {
        ""
    };

    let mut keys = Vec::new();
    let mut rest = String::new();
    let mut at = 0;
    while at < inner.len() {
        let here = &inner[at..];
        if here.starts_with("<key>") {
            if let Some((key, consumed)) = match_key_pair(here) {
                keys.push(key);
                at += consumed;
                continue;
            }
        }
        let ch = here.chars().next()?;
        rest.push(ch);
        at += ch.len_utf8();
    }
    if rest.trim_matches(is_js_space).is_empty() {
        Some(keys)
    } else {
        None
    }
}

/// `<key>([^<]{1,200})</key>\s*<true/>` at the start of `s` (which starts with `<key>`): the key and the bytes consumed.
fn match_key_pair(s: &str) -> Option<(String, usize)> {
    let after = &s["<key>".len()..];
    let lt = after.find('<')?;
    let run = &after[..lt];
    if !(1..=200).contains(&run.encode_utf16().count()) {
        return None;
    }
    let rest = after[lt..].strip_prefix("</key>")?;
    let rest = rest.trim_start_matches(is_js_space);
    let end = rest.strip_prefix("<true/>")?;
    Some((run.to_string(), s.len() - end.len()))
}

/// `dumpLoaderEntitlements`: `codesign -d --entitlements - --xml <loader>` read as [`parse_entitlement_keys`]. `None` when
/// the run failed, timed out or was cancelled, or the dump is not a flat dictionary of booleans.
pub async fn dump_loader_entitlements(
    tools: &dyn RunToolPort,
    loader: &str,
    timeout_ms: u64,
) -> Option<Vec<String>> {
    let run = tools
        .run(
            TOOL_CODESIGN,
            vec![
                "-d".to_string(),
                "--entitlements".to_string(),
                "-".to_string(),
                "--xml".to_string(),
                loader.to_string(),
            ],
            timeout_ms,
            None,
        )
        .await;
    if !run.succeeded() {
        return None;
    }
    parse_entitlement_keys(&run.stdout)
}

/// `entitlementsPlistFor`: the property list that grants `keys` (sorted, each `true`), tab-indented as the TypeScript
/// writes it.
pub fn entitlements_plist_text(keys: &[String]) -> String {
    let mut sorted = keys.to_vec();
    sorted.sort_by(|a, b| js_cmp(a, b));
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n",
    );
    for key in &sorted {
        out.push_str(&format!("\t<key>{key}</key>\n\t<true/>\n"));
    }
    out.push_str("</dict>\n</plist>\n");
    out
}

/// The first `max` UTF-16 units of `text`.
pub(crate) fn slice_units(text: &str, max: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().take(max).collect();
    String::from_utf16_lossy(&units)
}

/// Copies `from` to `to`, failing when `to` exists (`COPYFILE_EXCL`), keeping the source's permissions.
fn copy_exclusive(from: &str, to: &str) -> std::io::Result<()> {
    let mut source = std::fs::File::open(from)?;
    let mut dest = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    std::io::copy(&mut source, &mut dest)?;
    dest.flush()?;
    dest.set_permissions(source.metadata()?.permissions())
}

/// Writes `text` to `path`, failing when it exists, at mode 0600 where the platform has modes.
fn write_private_exclusive(path: &str, text: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(text.as_bytes())?;
    file.flush()
}

/// One signer per boot (D-05, 66.4-08): the entitlement plist's sequence number is a counter, so plist names stay unique
/// within a boot and a fresh signer starts over at 1. Construction allocates a counter and nothing else.
#[derive(Debug, Default)]
pub struct Signer {
    counter: AtomicU64,
}

impl Signer {
    pub fn new() -> Signer {
        Signer::default()
    }

    /// [`resign_loader`] with this signer's next sequence number.
    pub async fn resign(
        &self,
        tools: &dyn RunToolPort,
        loader: &str,
        partial: &str,
        timeout_ms: u64,
        mode: SignMode,
    ) -> Result<Vec<String>, String> {
        let seq = self.counter.fetch_add(1, AtomicOrdering::SeqCst) + 1;
        resign_loader(tools, loader, partial, timeout_ms, mode, seq).await
    }
}

/// `resignLoaderWith`: re-signs a Mach-O loader ad hoc with the hardened runtime plus the dyld environment entitlement,
/// keeping the stock binary beside it as `<loader>.gamelib-orig`. `partial` is the directory the clone is being built in
/// (the plist lives there); `seq` numbers the plist. `Ok` is the keys now signed, sorted; `Err` is the cause.
pub async fn resign_loader(
    tools: &dyn RunToolPort,
    loader: &str,
    partial: &str,
    timeout_ms: u64,
    mode: SignMode,
    seq: u64,
) -> Result<Vec<String>, String> {
    copy_exclusive(loader, &format!("{loader}.gamelib-orig"))
        .map_err(|_| COPY_FAILED.to_string())?;
    let Some(stock) = dump_loader_entitlements(tools, loader, timeout_ms).await else {
        return Err("loader entitlements unreadable".to_string());
    };
    let keys: Vec<String> = match mode {
        SignMode::Strict => {
            let mut sorted = stock;
            sorted.sort_by(|a, b| js_cmp(a, b));
            let mut stock_set: Vec<String> = STOCK_LOADER_ENTITLEMENTS
                .iter()
                .map(|k| (*k).to_string())
                .collect();
            stock_set.sort_by(|a, b| js_cmp(a, b));
            let mut six = stock_set.clone();
            six.push(DYLD_ENTITLEMENT.to_string());
            six.sort_by(|a, b| js_cmp(a, b));
            if sorted != stock_set && sorted != six {
                return Err("unexpected loader entitlements".to_string());
            }
            six
        }
        SignMode::Derived => {
            let mut all: Vec<String> = Vec::new();
            for key in stock
                .into_iter()
                .chain(std::iter::once(DYLD_ENTITLEMENT.to_string()))
            {
                if !all.contains(&key) {
                    all.push(key);
                }
            }
            all.sort_by(|a, b| js_cmp(a, b));
            all
        }
    };
    let plist = join(
        partial,
        &format!("entitlements-{}-{seq}.plist", basename(loader)),
    );
    write_private_exclusive(&plist, &entitlements_plist_text(&keys))
        .map_err(|_| PLIST_FAILED.to_string())?;
    let sign = tools
        .run(
            TOOL_CODESIGN,
            vec![
                "--force".to_string(),
                "--sign".to_string(),
                "-".to_string(),
                "--options".to_string(),
                "runtime".to_string(),
                "--entitlements".to_string(),
                plist.clone(),
                loader.to_string(),
            ],
            timeout_ms,
            None,
        )
        .await;
    // The TypeScript tests the exit code alone here: a run that timed out has no code, and that is the failure.
    if sign.code != Some(0) {
        remove_inside(partial, &plist);
        let code = sign
            .code
            .map_or_else(|| "null".to_string(), |c| c.to_string());
        return Err(format!(
            "loader re-sign failed ({code}): {}",
            slice_units(&sign.stderr, STDERR_UNITS)
        ));
    }
    let after = dump_loader_entitlements(tools, loader, timeout_ms).await;
    remove_inside(partial, &plist);
    match after {
        Some(after) if keys.iter().all(|k| after.contains(k)) => Ok(keys),
        _ => Err("loader lacks the dyld entitlement after re-sign".to_string()),
    }
}

/// `scrubCloneXattrs`: the targeted scrub of a clone. Never `xattr -c`, which would strip the `com.apple.cs.*` signature
/// attributes from stock-signed files. Deletes `com.apple.quarantine` and `com.apple.provenance` recursively, then lists
/// the attributes of the five files that matter: a quarantine attribute that remains is a refusal, a provenance one is
/// reported (`Ok(true)`).
pub async fn scrub_clone_xattrs(
    tools: &dyn RunToolPort,
    dest: &str,
    timeout_ms: u64,
) -> Result<bool, String> {
    for attr in ["com.apple.quarantine", "com.apple.provenance"] {
        let run = tools
            .run(
                TOOL_XATTR,
                vec![
                    "-r".to_string(),
                    "-d".to_string(),
                    attr.to_string(),
                    dest.to_string(),
                ],
                timeout_ms,
                None,
            )
            .await;
        if run.timed_out || run.aborted {
            return Err(format!("xattr {attr} scrub timed out"));
        }
    }
    let mut provenance_remaining = false;
    for rel in [LOADER_REL, NTDLL_REL, SO_REL, DLL_REL, WINELOADER_REL] {
        let run = tools
            .run(TOOL_XATTR, vec![join(dest, rel)], timeout_ms, None)
            .await;
        let lines: Vec<&str> = run
            .stdout
            .split('\n')
            .map(|l| l.trim_matches(is_js_space))
            .collect();
        if lines.contains(&"com.apple.quarantine") {
            return Err(format!("quarantine xattr remains on {rel}"));
        }
        if lines.contains(&"com.apple.provenance") {
            provenance_remaining = true;
        }
    }
    Ok(provenance_remaining)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dump(keys: &[&str], extra: &str) -> String {
        let mut out = String::from("<?xml version=\"1.0\"?>\n<plist version=\"1.0\">\n<dict>\n");
        for key in keys {
            out.push_str(&format!("\t<key>{key}</key>\n\t<true/>\n"));
        }
        out.push_str(extra);
        out.push_str("</dict>\n</plist>\n");
        out
    }

    #[test]
    fn a_flat_dictionary_of_trues_reads_in_order() {
        let text = dump(&["b", "a"], "");
        assert_eq!(
            parse_entitlement_keys(&text),
            Some(vec!["b".to_string(), "a".to_string()])
        );
        assert_eq!(parse_entitlement_keys(&dump(&[], "")), Some(Vec::new()));
    }

    #[test]
    fn anything_but_true_pairs_reads_as_unreadable() {
        for extra in [
            "\t<key>k</key>\n\t<false/>\n",
            "\t<key>k</key>\n\t<string>x</string>\n",
            "\t<key>k</key>\n\t<dict></dict>\n",
            "\tstray text\n",
            "<true/>",
        ] {
            assert_eq!(
                parse_entitlement_keys(&dump(&["a"], extra)),
                None,
                "{extra:?}"
            );
        }
        assert_eq!(parse_entitlement_keys("no plist here"), None);
        assert_eq!(parse_entitlement_keys("<plist></plist>"), None);
        assert_eq!(parse_entitlement_keys("<plist></dict><dict>"), None);
    }

    #[test]
    fn a_key_is_one_to_two_hundred_utf16_units() {
        let ok = format!(
            "<plist><dict><key>{}</key><true/></dict></plist>",
            "k".repeat(200)
        );
        assert!(parse_entitlement_keys(&ok).is_some());
        let long = format!(
            "<plist><dict><key>{}</key><true/></dict></plist>",
            "k".repeat(201)
        );
        assert_eq!(parse_entitlement_keys(&long), None);
        // 100 astral characters are 200 units; 101 are 202.
        let astral = format!(
            "<plist><dict><key>{}</key><true/></dict></plist>",
            "\u{1F600}".repeat(100)
        );
        assert!(parse_entitlement_keys(&astral).is_some());
        let over = format!(
            "<plist><dict><key>{}</key><true/></dict></plist>",
            "\u{1F600}".repeat(101)
        );
        assert_eq!(parse_entitlement_keys(&over), None);
        assert_eq!(
            parse_entitlement_keys("<plist><dict><key></key><true/></dict></plist>"),
            None
        );
    }

    #[test]
    fn the_plist_is_sorted_tab_indented_and_ends_with_a_newline() {
        let text = entitlements_plist_text(&["b".to_string(), "B".to_string(), "a".to_string()]);
        assert_eq!(
            text,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n\
             \t<key>B</key>\n\t<true/>\n\
             \t<key>a</key>\n\t<true/>\n\
             \t<key>b</key>\n\t<true/>\n\
             </dict>\n</plist>\n"
        );
    }
}
