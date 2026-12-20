//! The product API is sent the UI language as GOG spells a locale (`pt-BR`, `zh-Hans`, `nb-NO`), not as the shipped
//! catalog directory is named (quick 261220-gsn, 92.2 WR-31). English is still `en`, which every recorded golden uses.
#![cfg(feature = "harness")]

use std::path::Path;
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::http::{Http, HttpFuture, Request, Response};
use gamelib_gog::library::install_info::ui_languages;
use gamelib_gog::library::reads::product_api;
use gamelib_i18n::Catalog;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_store::host::StoreHost;
use gamelib_wine::ctx::WineCtx;

/// A transport that records each request's URL and answers an empty object.
#[derive(Default)]
struct Capture {
    urls: Mutex<Vec<String>>,
}

impl Capture {
    fn urls(&self) -> Vec<String> {
        self.urls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Http for Capture {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        self.urls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(request.url);
        Box::pin(async move {
            Ok(Response {
                status: 200,
                headers: Vec::new(),
                body: b"{}".to_vec(),
            })
        })
    }
}

/// A GOG context under `root` whose UI is in `language` (`None`: the default, English, catalog).
fn ctx_in(language: Option<&str>, root: &Path, http: Arc<dyn Http>) -> GogCtx {
    let engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        EnginePlatform::Linux,
        EnginePaths {
            app_folder: root.to_path_buf(),
            user_data: root.to_path_buf(),
            tools_path: root.join("tools"),
            user_home: root.join("home"),
            temp: root.join("temp"),
        },
        Shutdown::new(),
    );
    let engine = Arc::new(match language {
        Some(language) => {
            engine.with_i18n(Arc::new(Catalog::load(&root.join("locales"), language)))
        }
        None => engine,
    });
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        InfoPlatform::Linux,
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: root.to_path_buf(),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.11.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    let launch = Arc::new(LaunchCtx::new(engine, knownfix, wine, info));
    GogCtx::new(
        launch,
        GogPaths::derive(root, root, &root.join("tools")),
        Platform::Linux,
    )
    .with_http(http)
}

#[tokio::test]
async fn the_product_api_is_sent_the_ui_language_as_gog_spells_it() {
    for (language, locale) in [
        ("pt_BR", "pt-BR"),
        ("zh_Hans", "zh-Hans"),
        ("zh_Hant", "zh-Hant"),
        ("nb_NO", "nb-NO"),
    ] {
        let root = tempfile::tempdir().expect("tempdir");
        let capture = Arc::new(Capture::default());
        let ctx = ctx_in(Some(language), root.path(), capture.clone());

        let answer = product_api(&ctx, "1207658930", &["changelog"], None).await;

        assert!(answer.is_some(), "no answer for {language}");
        assert_eq!(
            capture.urls(),
            [format!(
                "https://api.gog.com/products/1207658930?locale={locale}&expand=changelog"
            )],
            "for a {language} UI"
        );
    }
}

#[tokio::test]
async fn an_english_ui_still_sends_en() {
    let root = tempfile::tempdir().expect("tempdir");
    let capture = Arc::new(Capture::default());
    let ctx = ctx_in(None, root.path(), capture.clone());

    let answer = product_api(&ctx, "1207658930", &["changelog"], None).await;

    assert!(answer.is_some());
    assert_eq!(
        capture.urls(),
        ["https://api.gog.com/products/1207658930?locale=en&expand=changelog"]
    );
}

#[test]
fn the_install_info_languages_use_the_same_spelling() {
    let root = tempfile::tempdir().expect("tempdir");
    let capture = Arc::new(Capture::default());

    let brazilian = ctx_in(Some("pt_BR"), root.path(), capture.clone());
    assert_eq!(ui_languages(&brazilian), ["pt-BR", "en"]);

    let english = ctx_in(None, root.path(), capture);
    assert_eq!(ui_languages(&english), ["en", "en"]);
}
