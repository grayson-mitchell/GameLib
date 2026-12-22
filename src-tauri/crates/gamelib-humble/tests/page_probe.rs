//! 98.5-30 (gap G-98.5-17): the temporary page probe, end to end over a scripted transport. A debug-only
//! module, so these tests exist only with debug assertions; the plan 98.5-31 removes them with it.
//!
//! This file is its own test binary (its own process), so it can switch the probe on through the
//! environment without racing the other suites; the probe-off case lives in `http_replay.rs`.
#![cfg(debug_assertions)]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Once};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_humble::action::{
    ActionBody, ActionError, ActionFuture, ActionOpened, ActionPost, ActionReply, ActionReplyKind,
    HumbleActionTransport,
};
use gamelib_humble::adapter::action_ids::{ActionIdEntry, ServerAction};
use gamelib_humble::adapter::library_action::get_library_orders;
use gamelib_humble::adapter::{AdapterError, ServerCall};
use gamelib_humble::ctx::{HumbleCtx, HumbleLog, Platform};
use gamelib_humble::http::NoHttp;
use gamelib_store::host::StoreHost;

const TITLE: &str = "SENTINEL-TITLE-Zebra";
const ITEM_ID: &str = "sentinel-id-0123456789abcdef";
const KEY: &str = "SENTINEL-KEY-AAAAA-BBBBB";

static ENV_ON: Once = Once::new();

fn probe_on() {
    // One writer, before any post is made: the file's tests all want the probe on.
    ENV_ON.call_once(|| std::env::set_var("GAMELIB_HUMBLE_PROBE", "1"));
}

fn page(page: u32, id: &str) -> String {
    format!(
        "0:{{\"a\":\"$@1\",\"q\":\"?page={page}\",\"i\":false,\"b\":\"LdSvyxdf81Zauy5e4Jt8u\"}}\n1:{{\"results\":[{{\"id\":\"{id}\",\"title\":\"{TITLE}\",\"itemType\":\"content-entitlement\",\"type\":\"steam\",\"releaseDate\":\"$undefined\",\"choiceDate\":\"$D2030-01-01T00:00:00.000Z\",\"collection\":\"$2\",\"entitlements\":{{\"keys\":[{{\"id\":\"k1\",\"redemptionData\":{{\"keyFormatted\":\"{KEY}\"}},\"redemptionExpiryDate\":\"$undefined\",\"newKeyField\":true}}],\"downloads\":[]}}}}],\"bundlesCount\":0,\"pagination\":{{\"page\":{page},\"totalPages\":3,\"totalDocs\":12}},\"success\":true,\"requestId\":\"{page}\"}}\n"
    )
}

fn reply(status: u16, body: &str) -> ActionReply {
    ActionReply {
        status,
        body: body.to_string(),
        content_type: Some("text/x-component".to_string()),
        redirected: false,
        kind: ActionReplyKind::Basic,
    }
}

/// One recorded post: its path and its multipart parts, in order.
type Posted = (String, Vec<(String, String)>);

/// A transport that answers each post from a queue and records every post's path and parts.
struct Queue {
    replies: Mutex<VecDeque<ActionReply>>,
    posts: Mutex<Vec<Posted>>,
    closes: Mutex<usize>,
}

impl Queue {
    fn of(replies: Vec<ActionReply>) -> Arc<Queue> {
        Arc::new(Queue {
            replies: Mutex::new(replies.into()),
            posts: Mutex::new(Vec::new()),
            closes: Mutex::new(0),
        })
    }
}

impl HumbleActionTransport for Queue {
    fn open(&self, _page_url: String) -> ActionFuture<'_, ActionOpened> {
        Box::pin(async {
            Ok(ActionOpened {
                session_id: "queued".to_string(),
            })
        })
    }
    fn post(&self, post: ActionPost) -> ActionFuture<'_, ActionReply> {
        let parts = match post.body {
            ActionBody::Multipart(parts) => parts,
            ActionBody::Text(_) => Vec::new(),
        };
        self.posts.lock().unwrap().push((post.path, parts));
        let next = self.replies.lock().unwrap().pop_front();
        Box::pin(async move { next.ok_or(ActionError::FetchFailed) })
    }
    fn close(&self, _session_id: &str) -> bool {
        *self.closes.lock().unwrap() += 1;
        true
    }
}

#[derive(Default)]
struct Lines(Mutex<Vec<String>>);

impl HumbleLog for Lines {
    fn info(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_string());
    }
    fn warn(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_string());
    }
    fn error(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_string());
    }
}

fn ctx_over(queue: Arc<Queue>, log: Arc<Lines>) -> HumbleCtx {
    let ctx = HumbleCtx::new(
        Arc::new(StoreHost::new()),
        PathBuf::new(),
        Arc::new(SystemClock),
        Platform::Mac,
        Shutdown::new(),
        Arc::new(NoHttp),
    )
    .with_action(queue)
    .with_log(log);
    ctx.action_ids.set(
        ServerAction::Library,
        Some(ActionIdEntry {
            id: "a".repeat(42),
            chunk: "/_next/static/chunks/bbb.js".to_string(),
        }),
    );
    ctx
}

#[tokio::test(start_paused = true)]
async fn page_probe_a_failed_page_two_logs_the_shape_and_four_variants_and_returns_the_same_error()
{
    probe_on();
    let queue = Queue::of(vec![
        reply(200, &page(1, ITEM_ID)),
        // Page 2, the normal request: the failure under investigation (93 bytes in the field).
        reply(500, &"x".repeat(93)),
        // The four probe posts: the initial state works, two do not, page 3 works.
        reply(200, &page(2, "second")),
        reply(500, &"x".repeat(93)),
        reply(500, &"x".repeat(93)),
        reply(200, &page(3, "third")),
    ]);
    let log = Arc::new(Lines::default());
    let ctx = ctx_over(queue.clone(), log.clone());

    let got = get_library_orders(&ctx, "cookie").await;

    // The original error is returned unchanged.
    assert!(
        matches!(
            got,
            Err(AdapterError::Server {
                call: ServerCall::LibraryAction,
                status: 500
            })
        ),
        "the error is the page 2 server error"
    );
    assert_eq!(*queue.closes.lock().unwrap(), 1, "the session is closed");

    let lines = log.0.lock().unwrap().clone();
    let shapes: Vec<&String> = lines
        .iter()
        .filter(|l| l.starts_with("Humble probe: shape"))
        .collect();
    assert_eq!(shapes.len(), 1, "{lines:?}");
    assert!(shapes[0].contains("page=1"), "{}", shapes[0]);
    assert!(
        shapes[0].contains("markers=undefined:2,date:1,row-ref:1"),
        "{}",
        shapes[0]
    );
    assert!(
        shapes[0].contains("key(n=1)+[newKeyField]"),
        "{}",
        shapes[0]
    );
    let variants: Vec<&String> = lines
        .iter()
        .filter(|l| l.starts_with("Humble probe: variant="))
        .collect();
    let page_bytes = |n: u32, id: &str| page(n, id).len();
    let expected = [
        format!(
            "Humble probe: variant=initial-state page=2 status=200 bytes={} reported-page=2",
            page_bytes(2, "second")
        ),
        "Humble probe: variant=emptied-results page=2 status=500 bytes=93 reported-page=none"
            .to_string(),
        "Humble probe: variant=markers-kept page=2 status=500 bytes=93 reported-page=none"
            .to_string(),
        format!(
            "Humble probe: variant=next-page-initial page=3 status=200 bytes={} reported-page=3",
            page_bytes(3, "third")
        ),
    ];
    assert_eq!(
        variants.iter().map(|l| l.as_str()).collect::<Vec<_>>(),
        expected.iter().map(String::as_str).collect::<Vec<_>>(),
        "{lines:?}"
    );

    // Nothing private reaches the log.
    for line in &lines {
        for banned in [TITLE, ITEM_ID, KEY, "LdSvyxdf81Zauy5e4Jt8u", "cookie"] {
            assert!(!line.contains(banned), "`{line}` carries `{banned}`");
        }
    }

    // Six posts: pages 1 and 2 as always, then the probe's four, all the library action.
    let posts = queue.posts.lock().unwrap().clone();
    let paths: Vec<&str> = posts.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "/home/library",
            "/home/library?page=2",
            "/home/library?page=2",
            "/home/library?page=2",
            "/home/library?page=2",
            "/home/library?page=3",
        ]
    );
    let root = |i: usize| -> String {
        posts[i]
            .1
            .iter()
            .find(|(n, _)| n == "0")
            .map(|(_, v)| v.clone())
            .expect("part 0")
    };
    // Part 0 is last in every post.
    for (_, parts) in &posts {
        assert_eq!(parts.last().map(|(n, _)| n.as_str()), Some("0"));
    }
    assert!(
        !root(1).contains("$undefined"),
        "the shipped post drops the markers"
    );
    assert!(root(2).contains("\"pagination\":{\"page\":1,\"totalPages\":1,\"totalDocs\":0}"));
    assert!(root(3).contains("\"results\":[]"), "{}", root(3));
    assert!(root(4).contains("$undefined"), "markers kept");
    assert!(root(5).contains("\"totalDocs\":0"));
}

#[tokio::test(start_paused = true)]
async fn page_probe_a_good_run_posts_nothing_extra_and_logs_one_shape_line() {
    probe_on();
    let queue = Queue::of(vec![reply(
        200,
        &page(1, ITEM_ID).replace(
            "\"totalPages\":3,\"totalDocs\":12",
            "\"totalPages\":1,\"totalDocs\":1",
        ),
    )]);
    let log = Arc::new(Lines::default());
    let ctx = ctx_over(queue.clone(), log.clone());
    let got = get_library_orders(&ctx, "cookie").await;
    assert!(got.is_ok());
    assert_eq!(queue.posts.lock().unwrap().len(), 1);
    let lines = log.0.lock().unwrap().clone();
    assert_eq!(
        lines.iter().filter(|l| l.contains("Humble probe:")).count(),
        1,
        "{lines:?}"
    );
}
