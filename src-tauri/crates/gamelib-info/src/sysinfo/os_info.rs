//! `utils/systeminfo/osInfo/*.ts`: the operating system's name and, where the system gives one, its
//! version. Linux reads the os-release file, Windows asks PowerShell for `Win32_OperatingSystem`,
//! macOS is just "macOS".

use serde_json::Value;

use super::host::{HostFacts, OS_RELEASE_PATHS};
use super::{line_after_key, run_probe};
use crate::ctx::{InfoCtx, Platform};

/// `{ name, version? }`. A missing version is filled by the caller from `os.release()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsDetail {
    pub name: String,
    pub version: Option<String>,
}

impl OsDetail {
    fn named(name: &str) -> OsDetail {
        OsDetail {
            name: name.to_string(),
            version: None,
        }
    }
}

/// `getOsInfo`: the probe of the platform the context says the app runs on.
pub async fn get_os_info(ctx: &InfoCtx, host: &dyn HostFacts) -> OsDetail {
    match ctx.platform {
        Platform::Windows => os_info_windows(ctx).await,
        Platform::Linux => os_info_linux(host),
        Platform::Mac => OsDetail::named("macOS"),
    }
}

/// Removes one enclosing pair of the same quote character, `"` or `'` (the two styles os-release
/// allows), from the start and end of a string. A quote at one end only, or mismatched ends, is kept as
/// written, and the inside is not touched. A lone quote both starts and ends the string, and is stripped
/// to nothing.
pub(crate) fn strip_quotes(text: &str) -> String {
    for quote in ['"', '\''] {
        if text.starts_with(quote) && text.ends_with(quote) {
            let mut chars = text.chars();
            chars.next();
            chars.next_back();
            return chars.as_str().to_string();
        }
    }
    text.to_string()
}

/// The os-release file at the first of its three locations that exists. See
/// <https://www.freedesktop.org/software/systemd/man/os-release.html>.
fn os_info_linux(host: &dyn HostFacts) -> OsDetail {
    let Some(contents) = OS_RELEASE_PATHS
        .iter()
        .find_map(|path| host.read_os_release(path))
    else {
        return OsDetail::named("Unknown Linux Distribution");
    };
    parse_os_release(&contents)
}

/// The name and version of an os-release text. The spec does not say whether a field carries quotes,
/// so each is accepted with or without: every field read loses one enclosing quote pair, and a field
/// that is empty after that counts as absent, as an empty capture is falsy. A quoted-empty value and an
/// unquoted-empty one therefore mean the same.
pub(crate) fn parse_os_release(contents: &str) -> OsDetail {
    let field = |key: &str| {
        line_after_key(contents, key)
            .map(strip_quotes)
            .filter(|v| !v.is_empty())
    };
    let name = match (field("NAME="), field("PRETTY_NAME=")) {
        (Some(name), _) => name,
        (None, Some(pretty)) => pretty,
        (None, None) => "Linux".to_string(),
    };
    let version = match (
        field("VERSION="),
        field("VERSION_ID="),
        field("VERSION_CODENAME="),
    ) {
        (Some(version), _, _) => Some(version),
        (None, Some(id), Some(codename)) => Some(format!("{id} {codename}")),
        _ => None,
    };
    OsDetail {
        name,
        version: version.filter(|v| !v.is_empty()),
    }
}

/// `Get-CimInstance -Class Win32_OperatingSystem`, parsed as `{ Caption, Version }`; any other answer
/// is "Unknown Windows Version". A PowerShell that cannot start gives the same answer, as a timeout's
/// empty output does, plus one fixed note (never the error text, prohibition 1).
async fn os_info_windows(ctx: &InfoCtx) -> OsDetail {
    match run_probe(
        ctx,
        "info.sysinfo.powershell_os",
        "powershell",
        &[
            "Get-CimInstance",
            "-Class",
            "Win32_OperatingSystem",
            "-Property",
            "Caption,Version",
            "|",
            "Select-Object",
            "Caption,Version",
            "|",
            "ConvertTo-Json",
            "-Compress",
        ],
        &[],
        true,
    )
    .await
    {
        Err(_) => {
            ctx.note("Could not read the Windows version: powershell missing or failed");
            OsDetail::named("Unknown Windows Version")
        }
        Ok(out) => parse_windows_os(&out.stdout),
    }
}

pub(crate) fn parse_windows_os(stdout: &str) -> OsDetail {
    let parsed: Option<(String, String)> =
        serde_json::from_str::<Value>(stdout)
            .ok()
            .and_then(|value| {
                let object = value.as_object()?;
                let caption = object.get("Caption")?.as_str()?.to_string();
                let version = object.get("Version")?.as_str()?.to_string();
                Some((caption, version))
            });
    match parsed {
        Some((name, version)) => OsDetail {
            name,
            version: Some(version),
        },
        None => OsDetail::named("Unknown Windows Version"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_quotes_removes_one_matching_pair_of_double_or_single_quotes() {
        assert_eq!(strip_quotes("\"Ubuntu\""), "Ubuntu");
        assert_eq!(strip_quotes("'Ubuntu'"), "Ubuntu");
        assert_eq!(strip_quotes("'Quoted OS'"), "Quoted OS");
        for empty in ["\"\"", "''", "\"", "'"] {
            assert_eq!(strip_quotes(empty), "", "{empty}");
        }
        for kept in ["\"open", "'open", "\"mixed'", "'mixed\""] {
            assert_eq!(strip_quotes(kept), kept, "{kept}");
        }
        assert_eq!(strip_quotes("\"\"x\"\""), "\"x\"");
        assert_eq!(strip_quotes("\"'x'\""), "'x'");
        assert_eq!(strip_quotes("'it\"s'"), "it\"s");
    }

    #[test]
    fn os_release_unquotes_single_quoted_fields() {
        let both = parse_os_release("NAME='Quoted OS'\nVERSION='9'\n");
        assert_eq!(both.name, "Quoted OS");
        assert_eq!(both.version, Some("9".to_string()));
        assert_eq!(parse_os_release("PRETTY_NAME='Arch'\n").name, "Arch");
        assert_eq!(
            parse_os_release("NAME=A\nVERSION_ID='3.5.7'\nVERSION_CODENAME='holo'\n").version,
            Some("3.5.7 holo".to_string())
        );
        assert_eq!(parse_os_release("NAME=''\n").name, "Linux");
        assert_eq!(parse_os_release("NAME=A\nVERSION=''\n").version, None);
    }

    #[test]
    fn os_release_prefers_name_then_pretty_name_then_linux() {
        let both = parse_os_release("NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 22.04\"\n");
        assert_eq!(both.name, "Ubuntu");
        let pretty = parse_os_release("PRETTY_NAME=\"Arch\"\n");
        assert_eq!(pretty.name, "Arch");
        assert_eq!(parse_os_release("ID=x\n").name, "Linux");
    }

    #[test]
    fn os_release_version_is_the_version_field_or_id_with_codename() {
        assert_eq!(
            parse_os_release("NAME=A\nVERSION=\"1 (x)\"\nVERSION_ID=1\nVERSION_CODENAME=x\n")
                .version,
            Some("1 (x)".to_string())
        );
        assert_eq!(
            parse_os_release("NAME=A\nVERSION_ID=3.5.7\nVERSION_CODENAME=holo\n").version,
            Some("3.5.7 holo".to_string())
        );
        assert_eq!(parse_os_release("NAME=A\nVERSION_ID=3.5.7\n").version, None);
        assert_eq!(parse_os_release("NAME=A\nVERSION=\"\"\n").version, None);
    }

    #[test]
    fn os_release_unquotes_version_id_and_codename() {
        let quoted_id = parse_os_release(
            "NAME=\"Quoted\"
VERSION_ID=\"22.04\"
VERSION_CODENAME=jammy
",
        );
        assert_eq!(quoted_id.name, "Quoted");
        assert_eq!(quoted_id.version, Some("22.04 jammy".to_string()));
        assert_eq!(
            parse_os_release(
                "NAME=A
VERSION_ID=1
VERSION_CODENAME=\"jammy\"
"
            )
            .version,
            Some("1 jammy".to_string())
        );
    }

    #[test]
    fn os_release_field_empty_after_unquoting_is_absent() {
        assert_eq!(
            parse_os_release(
                "NAME=\"\"
PRETTY_NAME=\"Arch\"
"
            )
            .name,
            "Arch"
        );
        assert_eq!(
            parse_os_release(
                "NAME=\"\"
"
            )
            .name,
            "Linux"
        );
        assert_eq!(
            parse_os_release(
                "NAME=A
VERSION_ID=\"22.04\"
VERSION_CODENAME=\"\"
"
            )
            .version,
            None
        );
        assert_eq!(
            parse_os_release(
                "NAME=A
VERSION=\"\"
VERSION_ID=1
VERSION_CODENAME=x
"
            )
            .version,
            Some("1 x".to_string())
        );
    }

    #[test]
    fn windows_os_needs_caption_and_version_text() {
        let ok =
            parse_windows_os(r#"{"Caption":"Microsoft Windows 11 Pro","Version":"10.0.22631"}"#);
        assert_eq!(ok.name, "Microsoft Windows 11 Pro");
        assert_eq!(ok.version.as_deref(), Some("10.0.22631"));
        for bad in [
            "",
            "not json",
            "[]",
            "null",
            r#"{"Caption":"x"}"#,
            r#"{"Caption":1,"Version":"1"}"#,
        ] {
            assert_eq!(
                parse_windows_os(bad),
                OsDetail::named("Unknown Windows Version"),
                "{bad}"
            );
        }
    }
}
