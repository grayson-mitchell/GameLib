//! The field groups of an entry (D-10) and the ops that write them.
//!
//! The install group is `is_installed` and `install` (`install_path`, `install_size`, `platform`,
//! `version`). It is written only by [`Owner::install_set`] and [`Owner::install_clear`] here (and the
//! survivor and bridge ops built on them), and an op touches no key outside it. Each op replaces the
//! whole `install` object, as the TS `{...existing, is_installed, install: {...}}` does, so the resume
//! keys inside `install` go with it.

use gamelib_steampoll::update::format_file_size;
use gamelib_store::json::{Json, Obj};

use crate::owner::{HostPlatform, OpReply, Owner};
use crate::persist::PersistClass;

/// Where an ACF came from (`AcfSource` in the TS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcfSource {
    Native,
    Bottle,
    Bridge,
}

impl AcfSource {
    /// The event's `source` text. Anything that is not a bottle or a bridge is native, as the TS
    /// `installPlatformForSource` treats it.
    pub fn parse(text: &str) -> AcfSource {
        match text {
            "bottle" => AcfSource::Bottle,
            "bridge" => AcfSource::Bridge,
            _ => AcfSource::Native,
        }
    }
}

/// The install facts an ACF gives, as the poll sends them: strings, unvalidated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallFields {
    pub install_path: String,
    /// The raw ACF `SizeOnDisk`: it may be empty or not a number.
    pub size_on_disk: String,
    pub buildid: Option<String>,
    pub source: AcfSource,
}

/// `installPlatformForSource`: a bottle or bridge install is a Windows depot whatever the host is.
pub fn install_platform_for_source(source: AcfSource, host: HostPlatform) -> &'static str {
    match source {
        AcfSource::Bottle | AcfSource::Bridge => HostPlatform::Windows.install_label(),
        AcfSource::Native => host.install_label(),
    }
}

/// `installVersionField`: a missing, empty or `0` buildid yields no `version` key at all.
pub fn install_version_field(buildid: Option<&str>) -> Option<String> {
    let trimmed = buildid?.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if trimmed.is_empty() || trimmed == "0" {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// JS `Number(raw)`, `None` for NaN. Rust's float parser accepts `inf` and `nan` spellings JS reads as
/// NaN; both end as "not finite" in the caller, so the difference cannot show.
fn js_number(raw: &str) -> Option<f64> {
    let t = raw.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if t.is_empty() {
        return Some(0.0);
    }
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0b", 2),
        ("0B", 2),
        ("0o", 8),
        ("0O", 8),
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            return u128::from_str_radix(rest, radix).ok().map(|v| v as f64);
        }
    }
    t.parse::<f64>().ok()
}

/// `sizeOnDiskBytes`: anything that is not a finite, non-negative number counts as 0 bytes.
pub fn size_on_disk_bytes(raw: &str) -> f64 {
    match js_number(raw) {
        Some(n) if n.is_finite() && n >= 0.0 => n,
        _ => 0.0,
    }
}

/// The `install` object an ACF's facts make, keys in the order the TS spread writes them.
fn install_object(fields: &InstallFields, host: HostPlatform) -> Json {
    let mut install = Obj::new();
    install.insert_js("install_path", Json::Str(fields.install_path.clone()));
    install.insert_js(
        "install_size",
        Json::Str(format_file_size(size_on_disk_bytes(&fields.size_on_disk))),
    );
    install.insert_js(
        "platform",
        Json::Str(install_platform_for_source(fields.source, host).to_string()),
    );
    if let Some(version) = install_version_field(fields.buildid.as_deref()) {
        install.insert_js("version", Json::Str(version));
    }
    Json::Obj(install)
}

impl Owner {
    /// An install poll saw the app fully installed. Existing entries only: the owner never fabricates
    /// one. The reply carries the entry the renderer is pushed.
    pub fn install_set(
        &self,
        app_id: &str,
        fields: &InstallFields,
        class: PersistClass,
    ) -> OpReply {
        let install = install_object(fields, self.host_platform());
        self.edit_existing(app_id, class, Vec::new(), |entry| {
            entry.insert_js("is_installed", Json::Bool(true));
            entry.insert_js("install", install);
        })
    }
}
