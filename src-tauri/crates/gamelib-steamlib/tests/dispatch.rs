//! The op table the shell routes the `steamlib_*` channels to (Phase 89 plan 12, D-19).
//!
//! The facade is process-wide, so the tests that install an owner take one lock and reset it.

mod common;

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_steamlib::dispatch::{dispatch, facade, OPS};
use gamelib_steamlib::owner::{HostPlatform, Owner};
use serde_json::{json, Value};

static FACADE: Mutex<()> = Mutex::new(());

/// Serialises the tests that touch the process-wide facade, and leaves it empty on the way out.
struct FacadeGuard(#[allow(dead_code)] MutexGuard<'static, ()>);

impl FacadeGuard {
    fn take() -> FacadeGuard {
        let guard = FacadeGuard(FACADE.lock().unwrap_or_else(|e| e.into_inner()));
        facade::reset_for_test();
        guard
    }
}

impl Drop for FacadeGuard {
    fn drop(&mut self) {
        facade::reset_for_test();
    }
}

fn open_with(fx: &Fixture, games: &[&str]) -> Owner {
    let library: Vec<_> = games.iter().map(|id| game(id)).collect();
    fx.seed(&library, None);
    fx.open_with_shutdown(tokio::runtime::Handle::current(), Shutdown::new())
}

fn install_args(app_id: &str) -> Vec<Value> {
    vec![json!({
        "appId": app_id,
        "installPath": "/games/steamapps/common/Test",
        "sizeOnDisk": "1048576",
        "buildid": "9000",
        "source": "native",
    })]
}

#[test]
fn ops_are_sorted_and_unique() {
    let mut sorted = OPS.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted, OPS, "OPS is sorted, without a repeat");
}

#[tokio::test]
async fn install_set_replies_with_the_rev_and_the_entry_and_queues_one_frame() {
    let _guard = FacadeGuard::take();
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_with(&fx, &["100"]);
    facade::install_for_test(owner.clone());
    let before = owner.rev();

    let reply = dispatch("steamlib_install_set", &install_args("100")).expect("the op answers");
    let rev = reply["rev"].as_u64().expect("rev");
    assert_eq!(rev, before + 1, "one op moves the rev once");
    assert_eq!(reply["entry"]["is_installed"], json!(true));
    assert_eq!(
        reply["entry"]["install"]["install_path"],
        json!("/games/steamapps/common/Test")
    );
    assert_eq!(reply["entry"]["install"]["version"], json!("9000"));

    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    let frames = fx.recording.take_mirror_frames();
    assert_eq!(frames.len(), 1, "one op, one frame");
    assert_eq!(
        frames[0]["rev"], reply["rev"],
        "the frame carries the reply's rev"
    );
    assert_eq!(frames[0]["full"], json!(false));
    assert_eq!(frames[0]["upserts"], json!([reply["entry"].clone()]));
    assert_eq!(frames[0]["removed"], json!([]));
}

#[tokio::test]
async fn install_set_for_an_entry_the_owner_does_not_hold_fabricates_none() {
    let _guard = FacadeGuard::take();
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_with(&fx, &["100"]);
    facade::install_for_test(owner.clone());
    let before = owner.rev();

    let reply = dispatch("steamlib_install_set", &install_args("200")).expect("answers");
    assert_eq!(reply, json!({ "rev": before, "entry": null }));
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    assert!(
        fx.recording.take_mirror_frames().is_empty(),
        "no change, no frame"
    );
}

#[test]
fn install_set_without_an_owner_answers_no_owner() {
    let _guard = FacadeGuard::take();
    assert_eq!(
        dispatch("steamlib_install_set", &install_args("100")),
        Err("steamlib_install_set:no-owner".to_string())
    );
}

#[test]
fn a_bad_argument_answers_bad_args_whether_or_not_an_owner_exists() {
    let _guard = FacadeGuard::take();
    let bad = |args: Vec<Value>| dispatch("steamlib_install_set", &args);
    let want = Err("steamlib_install_set:bad-args".to_string());

    let mut extra = install_args("100");
    extra[0]["surprise"] = json!(1);
    assert_eq!(bad(extra), want, "an extra field");

    assert_eq!(
        bad(install_args("12345678901")),
        want,
        "an appId over ten digits"
    );
    assert_eq!(bad(install_args("")), want, "an empty appId");
    assert_eq!(bad(install_args("10a")), want, "a non-numeric appId");
    assert_eq!(bad(install_args("-1")), want, "a signed appId");
    assert_eq!(bad(Vec::new()), want, "no argument");

    let mut long_path = install_args("100");
    long_path[0]["installPath"] = json!("x".repeat(65_537));
    assert_eq!(bad(long_path), want, "a path over the bound");

    let mut long_size = install_args("100");
    long_size[0]["sizeOnDisk"] = json!("9".repeat(257));
    assert_eq!(bad(long_size), want, "a size over the bound");

    let mut bad_source = install_args("100");
    bad_source[0]["source"] = json!("steam");
    assert_eq!(
        bad(bad_source),
        want,
        "a source that is not native, bottle or bridge"
    );
}

#[tokio::test]
async fn a_bad_argument_leaves_the_owner_untouched() {
    let _guard = FacadeGuard::take();
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_with(&fx, &["100"]);
    facade::install_for_test(owner.clone());
    let before = owner.rev();

    let mut args = install_args("100");
    args[0]["surprise"] = json!(1);
    assert!(dispatch("steamlib_install_set", &args).is_err());
    assert_eq!(owner.rev(), before);
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    assert!(fx.recording.take_mirror_frames().is_empty());
}

#[test]
fn an_unknown_op_is_refused() {
    let _guard = FacadeGuard::take();
    assert_eq!(
        dispatch("steamlib_nope", &[json!({})]),
        Err("steamlib_nope:unknown-op".to_string())
    );
}
