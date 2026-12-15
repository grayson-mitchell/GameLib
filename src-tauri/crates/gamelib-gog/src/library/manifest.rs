//! The gogdl manifest of an installed game (library.ts `createMissingGogdlManifest`): `manifests/<appName>` in the gogdl config
//! folder, which gogdl reads to update, repair and launch. A game installed or modified outside GameLib (an offline installer, a
//! manifest lost with a profile) has none; this restores it from what gogdl reads out of the install (`gogdl import`) and the
//! manifest GOG serves for that build.
//!
//! 92-20's boot calls [`create_missing_gogdl_manifest`] for each installed game once online, and never ports it again.
//!
//! **What it never does** (T-92-99, T-92-100): write outside `manifests/<app>` (an app name with a separator or `..` writes
//! nothing), inflate more than [`MANIFEST_INFLATE_CAP`] bytes of a gen-2 body, or log what the import printed or what a server
//! answered (a failure line carries a fixed reason, or the length of an unparseable stdout and nothing of it).

use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;

use flate2::read::{GzDecoder, ZlibDecoder};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::{self, Json};

use super::branches::get_builds;
use super::info_file::is_truthy;
use super::log;
use super::overlay::object;
use crate::command::{GogdlCommand, Secret};
use crate::ctx::GogCtx;
use crate::http::{meta_request, send, Accept};
use crate::parse::output::import_data;
use crate::runner::{run_gogdl, RunOptions};

/// The most bytes a gen-2 manifest may inflate to. Real manifests are a few megabytes; the download itself is capped at
/// [`crate::http::META_MAX_BODY`], and a small body that inflates enormously is the attack this bounds.
pub const MANIFEST_INFLATE_CAP: usize = 256 * 1024 * 1024;

/// Whether `name` can be one segment of a path under `manifests/`: not empty, no separator, no NUL, no `..`.
pub fn is_plain_segment(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', '\0']) && !name.contains("..") && name != "."
}

/// `join(gogdlConfigPath, 'manifests', appName)`, or `None` for a name that is not a plain segment.
pub fn manifest_path(ctx: &GogCtx, app_name: &str) -> Option<PathBuf> {
    is_plain_segment(app_name).then(|| ctx.paths.manifests_dir.join(app_name))
}

/// Why a manifest could not be restored. Each is one fixed reason in the log line; none carries a path, a URL or text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    /// `gogdl import` printed something that is not JSON: its length in UTF-16 units, the one fact the line names.
    ImportNotJson(usize),
    ImportUnreadable,
    BuildsUnavailable,
    NoBuildItems,
    ManifestUnavailable,
    ManifestTooLarge,
    ManifestNotJson,
    ManifestNotWritable,
}

impl Failure {
    fn text(self) -> String {
        match self {
            Failure::ImportNotJson(length) => format!("stdoutLength: {length}"),
            Failure::ImportUnreadable => "the import data is not usable".to_string(),
            Failure::BuildsUnavailable => "the builds could not be fetched".to_string(),
            Failure::NoBuildItems => "the builds list has no items".to_string(),
            Failure::ManifestUnavailable => "the manifest could not be fetched".to_string(),
            Failure::ManifestTooLarge => "the manifest is larger than allowed".to_string(),
            Failure::ManifestNotJson => "the manifest is not JSON".to_string(),
            Failure::ManifestNotWritable => "the manifest could not be written".to_string(),
        }
    }
}

/// `unzipSync(data)` with a ceiling: gzip or zlib, whichever the header says. `Err(true)` is "inflates past `cap`", `Err(false)`
/// is "not compressed data".
pub fn inflate_capped(data: &[u8], cap: usize) -> Result<Vec<u8>, bool> {
    let mut out = Vec::new();
    let limit = (cap as u64).saturating_add(1);
    let read = if data.starts_with(&[0x1f, 0x8b]) {
        GzDecoder::new(data).take(limit).read_to_end(&mut out)
    } else {
        ZlibDecoder::new(data).take(limit).read_to_end(&mut out)
    };
    match read {
        Ok(_) if out.len() > cap => Err(true),
        Ok(_) => Ok(out),
        Err(_) => Err(false),
    }
}

/// Writes `value` as the manifest at `path`: whole or not at all (a file beside it, then a rename), compact JSON like
/// `JSON.stringify`.
pub(crate) fn write_manifest(path: &std::path::Path, value: &Json) -> std::io::Result<()> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".gamelib-tmp");
    let temp = PathBuf::from(temp);
    let written = std::fs::write(&temp, json::to_compact_bytes(value))
        .and_then(|()| std::fs::rename(&temp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

fn fail(ctx: &GogCtx, app_name: &str, failure: Failure) {
    log(
        ctx,
        Prefix::Gog,
        Level::Error,
        &format!("Unable to get data of {app_name}: {}", failure.text()),
    );
}

/// `createMissingGogdlManifest(appName, credentials)`: restores `manifests/<app>` when the game is installed for a platform
/// that has one (not Linux) and has none yet. `token` is the access token its caller already fetched.
pub async fn create_missing_gogdl_manifest(
    ctx: &GogCtx,
    host: &RunnerHost,
    app_name: &str,
    token: Option<&Secret>,
) {
    restore(ctx, host, app_name, token, MANIFEST_INFLATE_CAP).await;
}

/// [`create_missing_gogdl_manifest`] with the inflate ceiling as a parameter, so a test can lower it.
pub async fn restore(
    ctx: &GogCtx,
    host: &RunnerHost,
    app_name: &str,
    token: Option<&Secret>,
    cap: usize,
) {
    let Some(path) = manifest_path(ctx, app_name) else {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "Unable to get data of a game: its app name is not a plain name",
        );
        return;
    };
    let Some(installed) = ctx.library().lock().installed_games.get(app_name).cloned() else {
        return;
    };
    let platform = installed.get("platform").and_then(Json::as_str);
    if path.exists() || platform == Some("linux") {
        return;
    }
    let Some(install_path) = installed.get("install_path").and_then(Json::as_str) else {
        return;
    };
    // Pull the data, read info file from install dir if possible.
    let options = RunOptions {
        abort_id: Some(format!("{app_name}-manifest-restore")),
        log_message_prefix: Some(format!("Getting data of {app_name}")),
        ..RunOptions::default()
    };
    let command = GogdlCommand::Import {
        folder: install_path.to_string(),
    };
    let stdout = match run_gogdl(ctx, &command, options, host, Arc::new(NullSink)).await {
        Ok(result) => result.stdout,
        Err(_) => String::new(),
    };
    if let Err(failure) = restore_from(ctx, app_name, &path, platform, &stdout, token, cap).await {
        fail(ctx, app_name, failure);
    }
}

async fn restore_from(
    ctx: &GogCtx,
    app_name: &str,
    path: &std::path::Path,
    platform: Option<&str>,
    stdout: &str,
    token: Option<&Secret>,
    cap: usize,
) -> Result<(), Failure> {
    let data = import_data(stdout).map_err(|failure| Failure::ImportNotJson(failure.utf16_len))?;
    let builds = get_builds(ctx, app_name, platform.unwrap_or("undefined"), token)
        .await
        .map_err(|_| Failure::BuildsUnavailable)?;
    let items = builds
        .get("items")
        .and_then(Json::as_array)
        .ok_or(Failure::NoBuildItems)?;

    // Find our build in the list.
    let wanted = data.build_id().map_err(|_| Failure::ImportUnreadable)?;
    let current = match wanted {
        Some(build_id) => {
            let build_id = Json::from(build_id.to_value());
            items
                .iter()
                .find(|item| item.get("build_id") == Some(&build_id))
        }
        None => items
            .iter()
            .find(|item| !item.get("branch").is_some_and(is_truthy)),
    };
    let url = current
        .and_then(|build| build.get("urls"))
        .and_then(Json::as_array)
        .and_then(|urls| urls.first())
        .and_then(|first| first.get("url"))
        .and_then(Json::as_str);
    let (Some(current), Some(url)) = (current, url) else {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            &format!("Unable to get current build of {app_name}"),
        );
        return Ok(());
    };

    // Get meta.
    let response = send(ctx, meta_request(ctx, url, None), Accept::Axios2xx)
        .await
        .map_err(|_| Failure::ManifestUnavailable)?;
    let raw = if current.get("generation") == Some(&Json::Num(json::Num::U(2))) {
        inflate_capped(&response.body, cap).map_err(|too_large| {
            if too_large {
                Failure::ManifestTooLarge
            } else {
                Failure::ManifestNotJson
            }
        })?
    } else {
        response.body
    };
    let Json::Obj(mut manifest) = json::parse(&raw).map_err(|_| Failure::ManifestNotJson)? else {
        return Err(Failure::ManifestNotJson);
    };

    let from_import = |key: &str| -> Result<Option<Json>, Failure> {
        data.field(key)
            .map(|value| value.map(|v| Json::from(v.to_value())))
            .map_err(|_| Failure::ImportUnreadable)
    };
    set_or_drop(&mut manifest, "HGLPlatform", from_import("platform")?);
    set_or_drop(
        &mut manifest,
        "HGLInstallLanguage",
        from_import("installedLanguage")?,
    );
    let dlcs = match from_import("dlcs")? {
        Some(Json::Arr(list)) => list,
        _ => return Err(Failure::ImportUnreadable),
    };
    manifest.insert_js(
        "HGLdlcs",
        Json::Arr(
            dlcs.into_iter()
                .map(|dlc| object(vec![("id", dlc)]))
                .collect(),
        ),
    );
    write_manifest(path, &Json::Obj(manifest)).map_err(|_| Failure::ManifestNotWritable)
}

/// `manifest[key] = value`, where an `undefined` value leaves no key once the manifest is written.
fn set_or_drop(manifest: &mut json::Obj, key: &str, value: Option<Json>) {
    match value {
        Some(value) => {
            manifest.insert_js(key, value);
        }
        None => {
            manifest.remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn inflate_reads_zlib_and_gzip_and_stops_at_the_cap() {
        let text = b"{\"version\":2}".repeat(100);
        assert_eq!(inflate_capped(&zlib(&text), text.len()), Ok(text.clone()));
        assert_eq!(inflate_capped(&gzip(&text), text.len()), Ok(text.clone()));
        // One byte over the cap is refused (`Err(true)`), at the cap it is whole.
        assert_eq!(inflate_capped(&zlib(&text), text.len() - 1), Err(true));
        assert_eq!(inflate_capped(&gzip(&text), text.len() - 1), Err(true));
        // Not compressed data is `Err(false)`.
        assert_eq!(inflate_capped(b"plainly not zlib", 1 << 20), Err(false));
    }

    #[test]
    fn a_small_body_that_inflates_enormously_is_stopped_early() {
        // 16 MiB of zeros is a few kilobytes compressed; a cap of 1 MiB must stop it without reading it all.
        let bomb = zlib(&vec![0u8; 16 << 20]);
        assert!(bomb.len() < 64 * 1024);
        assert_eq!(inflate_capped(&bomb, 1 << 20), Err(true));
    }

    #[test]
    fn only_a_plain_name_is_a_path_segment_of_the_manifests_folder() {
        for name in ["1769415595", "gog-redist", "a.b"] {
            assert!(is_plain_segment(name), "{name}");
        }
        for name in ["", ".", "..", "../x", "a/b", "a\\b", "a\0b", "x..y"] {
            assert!(!is_plain_segment(name), "{name:?}");
        }
    }
}
