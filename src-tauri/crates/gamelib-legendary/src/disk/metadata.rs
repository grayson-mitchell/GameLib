//! `metadata/<app>.json` to the `LegendaryGameInfo` the renderer reads: the TypeScript `loadFile` and
//! `loadGameMetadata` of `legendary/library.ts`, with the store-url and file-size helpers it calls.
//!
//! The answer is the store crate's ordered [`Json`], built in the key order of the TS object literal, with an
//! `undefined` field left out (as `JSON.stringify` leaves it out). Where the TS let a JavaScript exception
//! escape (a `null` where an array was read, a field of a type the TS cannot use)
//! the answer is [`Thrown`], which carries no JS engine text (Prohibition 1, `golden/library/deltas.json`);
//! where it caught one and logged it (`Failed to parse metadata for <app>:`) the log line keeps the prefix and
//! ends with a fixed failure category.
//!
//! Fixed (91.1-19, `golden/library/deltas.json` `load-file-throws-on-metadata-missing-keys`): a title with no
//! `metadata`, `categories` or `releaseInfo`, or a DLC whose base game has no `releaseInfo`, is logged like an
//! unparsable file and skipped; the TS threw out of `getGameInfo` and, in `refresh`, aborted the whole `loadAll`
//! loop (`library--loadfile--metadata-key-missing-throws`, `...categories-missing-throws`,
//! `...release-info-missing-throws`, `...dlc-main-game-without-release-info-throws`).
//!
//! Fixed (91.2-21, D-48 C; deltas in `golden/library/deltas.json`): an empty `releaseInfo` is kept, not skipped as
//! mobile-only because `[].every(...)` is true (`library--loadfile--mobile-empty-release-info-skipped`,
//! `legendary-library-mobile-only-needs-a-mobile-release`).
//!
//! Quirks copied as the TS has them (D-15, filed as todos; the golden/library case ids are in brackets):
//! - `'s` is removed whole from the store url.
//!
//! Fixed (91.2-21, D-48 C; delta `legendary-library-mac-save-folder-before-install`): the Cloud save folder of a Mac
//! title is read before it is installed, on a Mac host, when the metadata lists a Mac release (the TS read it only
//! once the title was installed on a Mac, so cloud saves showed as unavailable until then); and the store url drops
//! `(`, `)` and `|` (the character class of the TS `cleanTitle` listed them as members, so it kept them).
//!
//! A value of another JSON type than the TS declares is handled where the goldens or the TS code decide it (a
//! property read of `null` throws, `??` and `||` follow JavaScript); a few exotic shapes (a one-element array
//! given to `Number()`) are not modelled and read as `NaN`.

use std::sync::OnceLock;

use gamelib_log::Level;
use gamelib_store::json::{Json, Obj};
use indexmap::IndexMap;
use regex::Regex;

use super::{
    first_truthy, is_safe_app_name, is_str, is_truthy, member, non_nullish, opt_member, read_json,
    Failure, Thrown,
};
use crate::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use crate::parse::js;

/// The art every title gets when its metadata has none.
const FALLBACK_IMAGE: &str = "fallback";

/// The categories whose titles are Unreal Engine marketplace content, not games.
const UE_CATEGORIES: [&str; 4] = ["assets", "asset-format", "plugins", "projects"];

/// `loadGameMetadata`: `metadata/<app>.json`, parsed. A name that would leave the folder is unreadable
/// (T-91-27).
pub fn read_game_metadata(paths: &LegendaryPaths, app_name: &str) -> Result<Json, Failure> {
    if !is_safe_app_name(app_name) {
        return Err(Failure::Unreadable);
    }
    read_json(&paths.metadata_dir.join(format!("{app_name}.json")))
}

/// The base game a DLC's metadata names, by the rule legendary goes by (`cli.py`, `install_game`); `None` for a game, or
/// without readable metadata.
pub fn base_game_of(paths: &LegendaryPaths, app_name: &str) -> Option<String> {
    let metadata = read_game_metadata(paths, app_name).ok()?;
    let base = opt_member(opt_member(Some(&metadata), "metadata"), "mainGameItem");
    let releases = opt_member(base, "releaseInfo")?.as_array()?;
    let base = opt_member(releases.first(), "appId")?.as_str()?;
    Some(base.to_string())
}

/// What `loadFile` does with one title: `Ok(Some(info))` is the TS's `true` (the entry to put in the library),
/// `Ok(None)` its `false` (a parse failure it logged, or a title it skips: Unreal Engine content, a mod, a
/// mobile-only title), `Err(Thrown)` an exception it let escape.
///
/// `installed` is `installedGames` and `mac_arch` the verdict recorded for this title (`recordedMacArch`), both
/// read by the caller.
pub fn load_file(
    ctx: &LegendaryCtx,
    installed: &IndexMap<String, Json>,
    mac_arch: Option<&Json>,
    app_name: &str,
) -> Result<Option<Json>, Thrown> {
    // `data.metadata` sits inside the TS try block, so a `null` document is logged like an unreadable one.
    let data = match read_game_metadata(&ctx.paths, app_name) {
        Ok(Json::Null) => Err(Failure::UnexpectedShape),
        other => other,
    };
    let data = match data {
        Ok(data) => data,
        Err(failure) => {
            ctx.log(
                Level::Error,
                &format!(
                    "Failed to parse metadata for {app_name}: {}",
                    failure.as_str()
                ),
            );
            return Ok(None);
        }
    };
    // `const { namespace } = metadata` threw for a file without `metadata`; it is skipped and logged now (91.1-19).
    let Some(Json::Obj(metadata)) = member(Some(&data), "metadata")? else {
        return skip_unusable(ctx, app_name);
    };

    let namespace = metadata.get("namespace");
    let categories = metadata.get("categories");
    // `namespace === 'ue' || categories.find(...)`: a title without a categories list is skipped and logged now.
    let is_ue = is_str(namespace, "ue")
        || {
            let Some(Json::Arr(_)) = categories else {
                return skip_unusable(ctx, app_name);
            };
            find_in(categories, |item| {
            matches!(opt_member(Some(item), "path"), Some(Json::Str(p)) if UE_CATEGORIES.contains(&p.as_str()))
        })?
        .is_some()
        };
    if is_ue {
        return Ok(None);
    }

    // `raw.description ?? ''`: null and undefined both give the empty text.
    let description = non_nullish(metadata.get("description"))
        .cloned()
        .unwrap_or_else(|| Json::Str(String::new()));
    let short_description = non_nullish(metadata.get("shortDescription"))
        .cloned()
        .unwrap_or_else(|| Json::Str(String::new()));

    let key_images = metadata.get("keyImages");
    let title = metadata.get("title");
    let developer = metadata.get("developer");
    let dlc_item_list = metadata.get("dlcItemList");
    let release_info = metadata.get("releaseInfo");
    let custom_attributes = metadata.get("customAttributes");
    let main_game_item = metadata.get("mainGameItem");

    // Mods are not games. (`categories` is an array here: the find above read it.)
    let is_mod = find_in(
        categories,
        |item| matches!(opt_member(Some(item), "path"), Some(Json::Str(p)) if p == "mods"),
    )?
    .is_some();
    if is_mod {
        return Ok(None);
    }

    // Titles only for Android or iOS (Epic's mobile store) are not games of this library; one with no release data
    // is kept.
    let Some(Json::Arr(releases)) = release_info else {
        return skip_unusable(ctx, app_name);
    };
    let releases = releases.as_slice();
    if only_mobile(releases)? {
        return Ok(None);
    }

    if !is_truthy(custom_attributes) {
        ctx.log(
            Level::Warning,
            &format!("Incomplete metadata for {app_name}"),
        );
    }

    let folder_name = opt_member(custom_attributes, "FolderName");
    let can_run_offline = is_str(
        opt_member(opt_member(custom_attributes, "CanRunOffline"), "value"),
        "true",
    );
    let third_party_managed_app = first_truthy(&[
        opt_member(
            opt_member(custom_attributes, "ThirdPartyManagedApp"),
            "value",
        ),
        opt_member(
            opt_member(custom_attributes, "ThirdPartyManagedProvider"),
            "value",
        ),
    ]);

    // The TS builds a `dlcs` list here and never reads it, but `forEach` still throws on what is not an array
    // and on a `null` entry.
    if is_truthy(dlc_item_list) {
        for item in array_of(dlc_item_list)? {
            member(Some(item), "releaseInfo")?;
        }
    }

    let info = installed.get(app_name);
    // `info ?? {}`: a `null` entry has no fields (and still counts as installed below).
    let field = |name: &str| opt_member(info, name);
    let executable = field("executable");
    let version = field("version");
    let install_size = field("install_size");
    let install_path = field("install_path");
    let platform = field("platform");
    let save_path = field("save_path");

    let install_folder: Option<Json> = if is_truthy(folder_name) {
        member(folder_name, "value")?.cloned()
    } else {
        Some(Json::Str(app_name.to_string()))
    };

    // The four art finds, in the TS order (each may throw on a `null` entry).
    let images = match key_images {
        None => &[][..],
        Some(Json::Arr(items)) => items.as_slice(),
        Some(_) => return Err(Thrown),
    };
    let image_of = |types: &[&str]| -> Result<Option<&Json>, Thrown> {
        Ok(find_slice(images, |item| {
            matches!(opt_member(Some(item), "type"), Some(Json::Str(t)) if types.contains(&t.as_str()))
        })?
        .and_then(|item| opt_member(Some(item), "url")))
    };
    let art_cover = image_of(&["DieselGameBox", "OfferImageWide"])?;
    let art_square = image_of(&["DieselGameBoxTall", "OfferImageTall"])?;
    let art_square_front = image_of(&["DieselStoreFrontTall"])?;
    let art_logo = image_of(&["DieselGameBoxLogo"])?;

    let is_dlc = is_truthy(main_game_item);

    let converted_size = if is_truthy(install_size) {
        file_size(to_number(install_size)).map_err(|_| Thrown)?
    } else {
        "0".to_string()
    };

    let first_release = releases.first();
    if !is_truthy(opt_member(first_release, "platform")) {
        ctx.log(Level::Warning, &format!("No platforms info for {app_name}"));
    }

    // The platforms the metadata lists: the first release's, else (a DLC) the base game's.
    let metadata_platform: Option<&Json> = if is_truthy(opt_member(first_release, "platform")) {
        opt_member(first_release, "platform")
    } else {
        let base_release = match non_nullish(main_game_item) {
            None => None,
            Some(main) => match member(Some(main), "releaseInfo")? {
                // `mainGameItem.releaseInfo[0]` threw; the title is skipped and logged now.
                None | Some(Json::Null) => return skip_unusable(ctx, app_name),
                Some(Json::Arr(items)) => items.first(),
                Some(Json::Obj(fields)) => fields.get("0"),
                Some(_) => None,
            },
        };
        let platform = opt_member(base_release, "platform");
        if is_truthy(platform) {
            platform
        } else {
            None
        }
    };

    // The platform the title is for: where it is installed, else the metadata's own list.
    let lists_mac = if is_truthy(info) {
        is_str(platform, "Mac")
    } else {
        includes_mac(metadata_platform)?
    };
    let is_mac_native = lists_mac;

    // The Mac cloud save folder is read for a title that is Mac native: installed on a Mac, or (91.2-21,
    // `legendary-library-mac-save-folder-before-install`) not installed yet, on a Mac host, with a Mac release listed.
    // The TS read it only once the title was installed on a Mac, so cloud saves showed as unavailable until then.
    let mac_save_folder = if is_truthy(info) {
        is_str(platform, "Mac")
    } else {
        ctx.platform == Platform::Mac && lists_mac
    };
    let save_folder_value = if mac_save_folder {
        opt_member(
            opt_member(custom_attributes, "CloudSaveFolder_MAC"),
            "value",
        )
    } else {
        opt_member(opt_member(custom_attributes, "CloudSaveFolder"), "value")
    };
    // `?? ''`
    let save_folder = non_nullish(save_folder_value)
        .cloned()
        .unwrap_or_else(|| Json::Str(String::new()));

    let store_url = format_epic_store_url(title)?;
    // `thirdPartyManagedApp.toLowerCase()`: a truthy value that is not text has no such method.
    let managed_lower = match third_party_managed_app {
        None => None,
        Some(Json::Str(text)) => Some(text.to_lowercase()),
        Some(_) => return Err(Thrown),
    };
    let is_ea_managed = managed_lower
        .as_deref()
        .is_some_and(|m| m == "origin" || m == "the ea app");
    let is_ubisoft_managed = managed_lower.as_deref() == Some("ubisoftconnect");

    // ---- the object literal of `library.set(app_name, {...})`, key for key ----
    let truthy_or = |first: Option<&Json>, second: Option<&Json>| {
        first_truthy(&[first, second])
            .cloned()
            .unwrap_or_else(|| Json::Str(FALLBACK_IMAGE.to_string()))
    };
    let mut out = Obj::new();
    put(&mut out, "app_name", Some(Json::Str(app_name.to_string())));
    put(
        &mut out,
        "art_cover",
        Some(truthy_or(art_cover, art_square)),
    );
    put(&mut out, "art_logo", art_logo.cloned());
    put(
        &mut out,
        "art_square",
        Some(
            first_truthy(&[art_square, art_square_front, art_cover])
                .cloned()
                .unwrap_or_else(|| Json::Str(FALLBACK_IMAGE.to_string())),
        ),
    );
    put(
        &mut out,
        "cloud_save_enabled",
        Some(Json::Bool(is_truthy(Some(&save_folder)))),
    );
    put(&mut out, "developer", developer.cloned());
    let mut about = Obj::new();
    put(&mut about, "description", Some(description));
    put(&mut about, "shortDescription", Some(short_description));
    let mut extra = Obj::new();
    put(&mut extra, "about", Some(Json::Obj(about)));
    put(&mut extra, "reqs", Some(Json::Arr(Vec::new())));
    put(&mut extra, "storeUrl", Some(Json::Str(store_url.clone())));
    put(&mut out, "extra", Some(Json::Obj(extra)));
    put(&mut out, "dlcList", dlc_item_list.cloned());
    put(&mut out, "folder_name", install_folder);
    let mut install = Obj::new();
    put(&mut install, "executable", executable.cloned());
    put(&mut install, "install_path", install_path.cloned());
    put(
        &mut install,
        "install_size",
        Some(Json::Str(converted_size)),
    );
    put(&mut install, "is_dlc", Some(Json::Bool(is_dlc)));
    put(&mut install, "version", version.cloned());
    put(&mut install, "platform", platform.cloned());
    put(&mut out, "install", Some(Json::Obj(install)));
    put(&mut out, "is_installed", Some(Json::Bool(info.is_some())));
    put(&mut out, "namespace", namespace.cloned());
    put(&mut out, "is_mac_native", Some(Json::Bool(is_mac_native)));
    put(&mut out, "save_folder", Some(save_folder));
    put(&mut out, "save_path", save_path.cloned());
    put(&mut out, "title", title.cloned());
    put(&mut out, "canRunOffline", Some(Json::Bool(can_run_offline)));
    put(
        &mut out,
        "thirdPartyManagedApp",
        third_party_managed_app.cloned(),
    );
    put(&mut out, "mac_arch", mac_arch.cloned());
    put(&mut out, "isEAManaged", Some(Json::Bool(is_ea_managed)));
    put(
        &mut out,
        "isUbisoftManaged",
        Some(Json::Bool(is_ubisoft_managed)),
    );
    put(&mut out, "is_linux_native", Some(Json::Bool(false)));
    put(&mut out, "runner", Some(Json::Str("legendary".to_string())));
    put(&mut out, "store_url", Some(Json::Str(store_url)));
    Ok(Some(Json::Obj(out)))
}

/// A title whose metadata lacks a key the entry is built from (`metadata`, `categories`, `releaseInfo`, or the base
/// game's `releaseInfo` for a DLC): the TS threw out of `loadFile`, and out of `loadAll` with it, so every title
/// after it was missing from the library. It is logged like an unparsable file and skipped (91.1-19,
/// `golden/library/deltas.json` `load-file-throws-on-metadata-missing-keys`).
fn skip_unusable(ctx: &LegendaryCtx, app_name: &str) -> Result<Option<Json>, Thrown> {
    ctx.log(
        Level::Error,
        &format!(
            "Failed to parse metadata for {app_name}: {}",
            Failure::UnexpectedShape.as_str()
        ),
    );
    Ok(None)
}

/// An object literal field: `undefined` (`None`) is left out, as `JSON.stringify` leaves it out.
fn put(obj: &mut Obj, key: &str, value: Option<Json>) {
    if let Some(value) = value {
        obj.insert_js(key, value);
    }
}

/// The items of a value the TS calls an array method on: an exception for `undefined`, `null` and anything
/// that is not an array.
fn array_of(value: Option<&Json>) -> Result<&[Json], Thrown> {
    match value {
        Some(Json::Arr(items)) => Ok(items),
        _ => Err(Thrown),
    }
}

/// `array.find(predicate)` over the value of a field: an exception unless it is an array, and a `null` entry
/// throws where the predicate would read its property.
fn find_in(
    value: Option<&Json>,
    predicate: impl Fn(&Json) -> bool,
) -> Result<Option<&Json>, Thrown> {
    find_slice(array_of(value)?, predicate)
}

fn find_slice(items: &[Json], predicate: impl Fn(&Json) -> bool) -> Result<Option<&Json>, Thrown> {
    for item in items {
        if matches!(item, Json::Null) {
            return Err(Thrown);
        }
        if predicate(item) {
            return Ok(Some(item));
        }
    }
    Ok(None)
}

/// Whether a title is for Android or iOS only (Epic's mobile store): it has at least one release, and every release
/// names a platform list of mobile platforms. The TS `releaseInfo.every((info) => info.platform?.every(...))` was true
/// for no release and for a release naming no platform at all, so a title with an empty `releaseInfo` was dropped; a
/// title with no release data is kept now (`legendary-library-mobile-only-needs-a-mobile-release`).
fn only_mobile(releases: &[Json]) -> Result<bool, Thrown> {
    if releases.is_empty() {
        return Ok(false);
    }
    for release in releases {
        let mobile = match member(Some(release), "platform")? {
            None | Some(Json::Null) => false,
            Some(Json::Arr(platforms)) => {
                !platforms.is_empty()
                    && platforms
                        .iter()
                        .all(|p| is_str(Some(p), "Android") || is_str(Some(p), "iOS"))
            }
            // `.every` is not a function of text, a number or an object.
            Some(_) => return Err(Thrown),
        };
        if !mobile {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `platforms.includes('Mac')` over what the metadata lists: an array (an entry equal to the text), text (a
/// substring, as `String.prototype.includes`), nothing (the empty list the TS starts from); anything else has no
/// `includes`.
fn includes_mac(platforms: Option<&Json>) -> Result<bool, Thrown> {
    match platforms {
        None => Ok(false),
        Some(Json::Arr(items)) => Ok(items.iter().any(|p| is_str(Some(p), "Mac"))),
        Some(Json::Str(text)) => Ok(text.contains("Mac")),
        Some(_) => Err(Thrown),
    }
}

/// `Number(value)` for the one place the TS calls it (`install_size`).
fn to_number(value: Option<&Json>) -> f64 {
    match value {
        Some(number @ Json::Num(_)) => number.as_f64().unwrap_or(f64::NAN),
        Some(Json::Str(text)) => js::to_number(text),
        Some(Json::Bool(true)) => 1.0,
        Some(Json::Arr(items)) if items.is_empty() => 0.0,
        _ => f64::NAN,
    }
}

// ---------------------------------------------------------------------------------------------------------
// formatEpicStoreUrl (src/backend/utils.ts)
// ---------------------------------------------------------------------------------------------------------

/// The JavaScript `\s` set (`[ \t\n\v\f\r   -     　﻿]`).
const JS_SPACE: &str = r"\t\n\x{0B}\x{0C}\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

/// `specialCharactersRegex`, spelled out in this crate's no-Unicode-table dialect (see `Cargo.toml`):
/// `('\w)` an apostrophe and the word character after it, `(\\(\w|\d){5})` a backslash and five word
/// characters, `(\\"(\\.|[^"])*")` a backslash-quote string, and any character that is not one of
/// `0-9 a-z A-Z` or JavaScript white space. The TS class also listed `(`, `)` and `|` as members, so the store url
/// kept them; they are dropped like every other special character (`legendary-library-mac-save-folder-before-install`).
fn special_characters() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let pattern = format!(
            r#"('[A-Za-z0-9_])|(\\([A-Za-z0-9_]|[0-9]){{5}})|(\\"(\\[^\n\r\x{{2028}}\x{{2029}}]|[^"])*")|[^0-9a-zA-Z{JS_SPACE}]"#
        );
        Regex::new(&pattern).expect("the store url pattern compiles")
    })
}

/// `cleanTitle`.
pub fn clean_title(title: &str) -> String {
    let stripped = special_characters().replace_all(title, "");
    let lower = stripped
        .replace(' ', "-")
        .replace('\u{ae}', "")
        .to_lowercase();
    lower
        .split("--definitive")
        .next()
        .unwrap_or_default()
        .to_string()
}

/// `formatEpicStoreUrl(title)`: `title.replaceAll` throws for anything but text.
pub fn format_epic_store_url(title: Option<&Json>) -> Result<String, Thrown> {
    match title {
        Some(Json::Str(text)) => Ok(format!(
            "https://www.epicgames.com/store/product/{}",
            clean_title(text)
        )),
        _ => Err(Thrown),
    }
}

// ---------------------------------------------------------------------------------------------------------
// getFileSize (src/backend/utils.ts: filesize 10.1.6 partially applied with `{ base: 2 }`)
// ---------------------------------------------------------------------------------------------------------

const IEC_BYTES: [&str; 9] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB", "ZiB", "YiB"];

/// `getFileSize(number)`: two decimals above the byte, the IEC symbols, `Invalid number` (here `Err`) for NaN.
pub fn file_size(arg: f64) -> Result<String, Thrown> {
    if arg.is_nan() {
        return Err(Thrown);
    }
    let negative = arg < 0.0;
    let num = if negative { -arg } else { arg };
    let ceil = 1024.0_f64;
    // `Math.floor(Math.log(num) / Math.log(ceil))`, at least 0.
    let mut exponent = (num.ln() / ceil.ln()).floor();
    if exponent < 0.0 || exponent.is_nan() {
        exponent = 0.0;
    }
    let mut e = if exponent > 8.0 { 8 } else { exponent as usize };
    let mut value;
    if num == 0.0 {
        value = 0.0;
    } else {
        let val = num / 2.0_f64.powi((e * 10) as i32);
        let p = 10.0_f64.powi(if e > 0 { 2 } else { 0 });
        value = js::round(val * p) / p;
        if value == ceil && e < 8 {
            value = 1.0;
            e += 1;
        }
    }
    if negative {
        value = -value;
    }
    Ok(format!("{} {}", js::number_text(value), IEC_BYTES[e]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn reference() -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("js_reference")
            .join("clean_title_and_file_size.json");
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// The TS answers recorded from node: every title.
    #[test]
    fn clean_title_equals_the_typescript_over_the_recorded_corpus() {
        let reference = reference();
        let cases = reference["titles"].as_array().unwrap();
        assert!(cases.len() >= 30, "the corpus shrank to {}", cases.len());
        let mut dropped = 0;
        for case in cases {
            let (input, want) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
            // The one difference (`legendary-library-mac-save-folder-before-install`): the TS kept `(`, `)` and `|`
            // in the slug, Rust drops them, so the recorded answer is compared with them taken out.
            let want = if want.contains(['(', ')', '|']) {
                dropped += 1;
                want.replace(['(', ')', '|'], "")
            } else {
                want.to_string()
            };
            assert_eq!(clean_title(input), want, "title {input:?}");
        }
        assert_eq!(dropped, 3, "the corpus titles the TS kept a character of");
    }

    /// The store url slug never carries `(`, `)` or `|`, whatever else the title holds.
    #[test]
    fn the_store_url_slug_drops_parentheses_and_pipes() {
        assert_eq!(clean_title("Foo (Deluxe) | Bar"), "foo-deluxe--bar");
        assert_eq!(clean_title("(((|||)))"), "");
        let url = format_epic_store_url(Some(&Json::Str("Foo (Deluxe) | Bar".into()))).unwrap();
        assert_eq!(
            url,
            "https://www.epicgames.com/store/product/foo-deluxe--bar"
        );
        // A title without them is as before, and `--definitive` still ends the slug.
        assert_eq!(clean_title("Oracle Normal"), "oracle-normal");
        assert_eq!(clean_title("Foo  Definitive Edition"), "foo");
    }

    /// The TS answers recorded from node: every size, and the exception for NaN.
    #[test]
    fn file_size_equals_filesize_over_the_recorded_corpus() {
        let reference = reference();
        let cases = reference["sizes"].as_array().unwrap();
        assert!(cases.len() >= 40, "the corpus shrank to {}", cases.len());
        for case in cases {
            let (text, want) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
            let number: f64 = if text == "Infinity" {
                f64::INFINITY
            } else {
                text.parse().unwrap()
            };
            assert_eq!(file_size(number).as_deref(), Ok(want), "size {text}");
        }
        assert_eq!(file_size(f64::NAN), Err(Thrown));
        assert_eq!(
            reference["errs"].as_array().unwrap().len(),
            2,
            "the recorded exceptions"
        );
    }

    #[test]
    fn the_store_url_needs_a_text_title() {
        assert_eq!(
            format_epic_store_url(Some(&Json::Str("Oracle Normal".into()))).unwrap(),
            "https://www.epicgames.com/store/product/oracle-normal"
        );
        assert_eq!(format_epic_store_url(None), Err(Thrown));
        assert_eq!(format_epic_store_url(Some(&Json::Null)), Err(Thrown));
        assert_eq!(format_epic_store_url(Some(&Json::Bool(true))), Err(Thrown));
    }

    #[test]
    fn number_conversion_follows_javascript() {
        let n = |text: &str| to_number(Some(&gamelib_store::json::parse(text.as_bytes()).unwrap()));
        assert_eq!(n("123"), 123.0);
        assert_eq!(n("\"2048\""), 2048.0);
        assert!(n("\"abc\"").is_nan());
        assert!(n("{}").is_nan());
        assert_eq!(n("[]"), 0.0);
        assert_eq!(n("true"), 1.0);
    }
}
