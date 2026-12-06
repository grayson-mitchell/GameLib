//! Phase 90.3 install defects with no recorded TypeScript to compare against (so no golden):
//!
//! - todo 1 (D-01), install half: an install with no registered Steam library shows its own copy saying the
//!   library folder could not be found, never "Steam pre-download timed out";
//! - todo 19, install half: the unsafe-installdir answer is the unsafe-path copy, and the untrusted candidate
//!   never reaches the result.
//!
//! Pure functions over a default (English-default) catalog: nothing here touches the network, a process or
//! the real profile.

use gamelib_i18n::Catalog;
use gamelib_steaminstall::install::location_error_result;
use gamelib_steaminstall::location::{sanitize_installdir, LocationError};
use std::path::Path;

const NO_LIBRARY_COPY: &str = "Your Steam library folder couldn't be found. Check that Steam is installed and has been opened at least once, and that the library's drive is connected.";

#[test]
fn no_registered_library_answers_its_own_copy_with_no_action() {
    let error = LocationError::NoLibraries {
        app_id: "440".to_string(),
    };
    let result = location_error_result(&Catalog::default(), "440", &error);
    assert_eq!(result["status"], "error");
    assert_eq!(result["error"], NO_LIBRARY_COPY);
    assert!(
        result.get("errorAction").is_none(),
        "the no-library copy offers no affordance: {result}"
    );
    let text = result.to_string();
    assert!(
        !text.contains("timed out"),
        "must not read as a timeout: {text}"
    );
}

#[test]
fn an_unsafe_installdir_answers_the_unsafe_path_copy_and_never_the_candidate() {
    // `..` is an installdir the denylist rejects; its message carries the candidate and "traversal".
    let unsafe_dir = sanitize_installdir(Some(".."), "440", Path::new("/steamapps"))
        .expect_err("`..` is rejected");
    assert!(
        unsafe_dir.message.contains(".."),
        "the rejection names the candidate"
    );
    let result = location_error_result(
        &Catalog::default(),
        "440",
        &LocationError::Unsafe(unsafe_dir),
    );
    assert_eq!(result["status"], "error");
    assert_eq!(
        result["error"],
        "The download contained an unsafe file path and was stopped."
    );
    assert!(
        !result["error"].as_str().unwrap_or_default().contains(".."),
        "the untrusted candidate must not reach the dialog: {result}"
    );
}
