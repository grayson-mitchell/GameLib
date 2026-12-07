//! The `gamelib-art` URI scheme (quick 261204-pn0): the renderer's door to the offline art cache.
//!
//! `CachedImage` (with `offlineCache`) turns an https art URL into
//! `convertFileSrc(url, 'gamelib-art')`: `gamelib-art://localhost/<encoded>` on macOS and Linux,
//! `http://gamelib-art.localhost/<encoded>` on Windows. This handler decodes the URL back out of the
//! request path and hands it to `gamelib_info::spawn_art_serve`, which answers from
//! `<app_folder>/art-cache/` or fetches and stores the art (`gamelib_info::art_cache`). The scheme
//! name is pinned across this file, `main.rs`, `CachedImage` and the CSP's `img-src` by
//! `src/backend/__tests__/tauriConf.test.ts`.
//!
//! The handler runs on the webview's thread (the main thread on macOS), so it never blocks: the serve
//! runs on the info crate's own runtime, and its reply callback answers the responder exactly once.

use std::sync::Arc;

use gamelib_info::art_cache::{self, ArtReply};
use tauri::http::{header::CONTENT_TYPE, Method, Request, Response, StatusCode};

/// The scheme the webview's art requests arrive on.
pub(crate) const ART_SCHEME: &str = "gamelib-art";

/// The art URL of a request: 405 for anything but a GET, 400 for a path that does not decode to a
/// URL (`art_cache::url_from_request_path`).
pub(crate) fn request_url(method: &Method, path: &str) -> Result<String, u16> {
    if *method != Method::GET {
        return Err(405);
    }
    art_cache::url_from_request_path(path).ok_or(400)
}

/// The webview response for an art reply: its status, `Content-Type` only when the reply carries
/// one, and its body.
pub(crate) fn response_for(reply: ArtReply) -> Response<Vec<u8>> {
    let mut builder = Response::builder().status(reply.status);
    if let Some(content_type) = &reply.content_type {
        builder = builder.header(CONTENT_TYPE, content_type.as_str());
    }
    builder.body(reply.body).unwrap_or_else(|_| {
        let mut fallback = Response::new(Vec::new());
        *fallback.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
        fallback
    })
}

/// The asynchronous protocol handler registered for [`ART_SCHEME`].
pub(crate) fn handle<R: tauri::Runtime>(
    _ctx: tauri::UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    let url = match request_url(request.method(), request.uri().path()) {
        Ok(url) => url,
        Err(status) => {
            responder.respond(response_for(ArtReply::status_only(status)));
            return;
        }
    };
    let Some(ctx) = crate::info_dispatch::info_ctx() else {
        responder.respond(response_for(ArtReply::status_only(503)));
        return;
    };
    gamelib_info::spawn_art_serve(Arc::clone(ctx), url, move |reply| {
        responder.respond(response_for(reply))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_url_decodes_a_get_and_refuses_the_rest() {
        assert_eq!(
            request_url(
                &Method::GET,
                "/https%3A%2F%2Fcdn.example%2Fa.jpg%3Fh%3D400%26w%3D300"
            ),
            Ok("https://cdn.example/a.jpg?h=400&w=300".to_string())
        );
        for method in [Method::POST, Method::PUT, Method::DELETE, Method::HEAD] {
            assert_eq!(
                request_url(&method, "/https%3A%2F%2Fcdn.example%2Fa.jpg"),
                Err(405),
                "{method}"
            );
        }
        for path in ["/https%G1", "/%", "/", "", "https%3A%2F%2Fcdn.example"] {
            assert_eq!(request_url(&Method::GET, path), Err(400), "{path}");
        }
    }

    #[test]
    fn response_for_copies_the_status_the_type_and_the_body() {
        let image = response_for(ArtReply {
            status: 200,
            content_type: Some("image/jpeg".to_string()),
            body: b"bytes".to_vec(),
        });
        assert_eq!(image.status(), StatusCode::OK);
        assert_eq!(image.headers().get(CONTENT_TYPE).unwrap(), "image/jpeg");
        assert_eq!(image.body(), b"bytes");

        let missing = response_for(ArtReply::status_only(504));
        assert_eq!(missing.status().as_u16(), 504);
        assert!(missing.headers().get(CONTENT_TYPE).is_none());
        assert!(missing.body().is_empty());
    }
}
