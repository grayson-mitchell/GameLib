//! The `gamepage` namespace (98-11): the launch-option picker's `launch.default` renders in every shipped language the catalog has it
//! in, and in `en` (then the inline default) where it does not.

use std::fs;
use std::path::{Path, PathBuf};

use gamelib_i18n::{Catalog, SHIPPED_LANGUAGES};
use serde_json::{Map, Value};

const KEY: &str = "gamepage:launch.default";

fn locales_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales")
}

fn catalog_text(language: &str) -> Option<String> {
    let path = locales_dir().join(language).join("gamepage.json");
    let json: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    json["launch"]["default"]
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

#[test]
fn launch_default_renders_the_catalog_text_in_every_shipped_language() {
    let english = catalog_text("en").expect("en has launch.default");
    assert_eq!(english, "Default");
    let mut translated = 0;
    for language in SHIPPED_LANGUAGES {
        let catalog = Catalog::load(&locales_dir(), language);
        let got = catalog.t(KEY, "Default", &Map::new());
        // A language that lacks the key falls back to English.
        let want = catalog_text(language).unwrap_or_else(|| english.clone());
        assert_eq!(got, want, "[{language}]");
        if want != english {
            translated += 1;
        }
    }
    assert!(translated >= 10, "only {translated} translated languages");
    assert_eq!(
        Catalog::load(&locales_dir(), "de").t(KEY, "Default", &Map::new()),
        "Standard"
    );
}

#[test]
fn launch_default_is_the_inline_default_for_an_unshipped_language_and_for_no_catalog() {
    let unshipped = Catalog::load(&locales_dir(), "xx");
    assert_eq!(unshipped.t(KEY, "Default", &Map::new()), "Default");
    let nowhere = Catalog::load(Path::new("/nonexistent/locales"), "de");
    assert_eq!(nowhere.t(KEY, "Default", &Map::new()), "Default");
    assert_eq!(Catalog::default().t(KEY, "Default", &Map::new()), "Default");
}
