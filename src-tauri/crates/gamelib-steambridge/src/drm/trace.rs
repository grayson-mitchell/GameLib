//! The DRM trace grammar and the evidence the census reads out of an app log (Phase 97.1-02), ported from
//! `src/backend/storeManagers/steam/bridge/drm/drmTrace.ts` (and, from the second task of 97.1-02, the writer and relog
//! halves of `gameDrmLaunch.ts`).
//!
//! DRM mode has no GameLib shim, so there is no `HELLO shim attached` line. The evidence is instead:
//! - a `[bridge-drm] ...` launch anchor, written by GameLib's own head and only PARSED here, and
//! - `[drm-trace] ...` lines the patched `lsteamclient` writes inside the Wine process, which GameLib re-logs as
//!   `bridge drm [<appId>]: ...`.
//!
//! Every trace line carries `role=game|helper`: `lsteamclient` also initialises inside the GameLib helper `steam.exe`, so
//! an untagged "CreateInterface was logged" line would pass for the helper (strict bridge-verified criterion, D-56-15/16).
//! A `role=helper` line is counted apart and never as evidence.
//!
//! Trace-file and app-log contents are untrusted input. Every function here is pure, never panics on its input, and caps
//! the input size before any pattern runs.
//!
//! **Lengths are UTF-16 code units.** The TypeScript caps are `String.length`, which counts UTF-16 units, so the caps here
//! count the same: a path with an astral character is two units there and must be two here.
//!
//! **The patterns.** They spell `[0-9]` and the JS whitespace set out ([`JS_SPACE`]) and never use `\d`, `\s` or `\w`,
//! whose Rust sets differ. The build does not enforce this: the crate asks for `regex` without Unicode tables, but
//! feature unification turns them on in the shell build, and a shorthand compiles there.
//!
//! Secret hygiene (T-28-04): nothing here logs a path, a pid or trace text.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::head::wine_log::trace_roots;

/// The environment variable the patched `lsteamclient` reads for the trace file it writes.
pub const DRM_TRACE_ENV: &str = "GAMELIB_DRM_TRACE_FILE";

/// The most bytes (UTF-16 units of the decoded text) of a trace file that is relogged.
pub const MAX_DRM_TRACE_BYTES: usize = 262_144;
/// The most non-blank lines of a trace file that are read; the rest count as rejected.
pub const MAX_DRM_TRACE_LINES: usize = 1024;
/// The longest trace line (UTF-16 units) the parser reads.
pub const MAX_DRM_TRACE_LINE_CHARS: usize = 512;
/// The most legacy-P2P events one evidence read keeps.
pub const MAX_DRM_P2P_EVENTS: usize = 256;
/// Anchor payloads carry a trace path of up to 1024 chars.
const MAX_DRM_ANCHOR_CHARS: usize = 1280;
/// The most chars after the slash of an anchor's `trace=` path.
const MAX_ANCHOR_TRACE_TAIL: usize = 1023;

/// The most files one census read names (`MAX_APP_LOGS` of `meta/bridgeCensus.ts`): `gamelib.log` and its rotations.
pub const MAX_APP_LOG_FILES: usize = 12;
/// The most bytes read from the tail of one app log (`MAX_APP_LOG_BYTES` of `meta/bridgeCensus.ts`).
pub const MAX_APP_LOG_BYTES: u64 = 32 * 1024 * 1024;
/// How many launches' trace files one app keeps once the new one is counted (`DRM_TRACE_KEEP_PER_APP`).
const DRM_TRACE_KEEP_PER_APP: usize = 8;

const MAX_U32: u64 = 4_294_967_295;

/// The JS `\s` set (WhiteSpace and LineTerminator), spelled out for the lean `regex` build.
const JS_SPACE: &str = "[\\t\\n\\x0B\\x0C\\r \\x{A0}\\x{1680}\\x{2000}-\\x{200A}\\x{2028}\\x{2029}\\x{202F}\\x{205F}\\x{3000}\\x{FEFF}]";

/// The head every trace line shares: `appId`, `pid` (nonzero) and `role`, as capture groups 1 to 3.
const TRACE_HEAD: &str =
    "^\\[drm-trace\\] appId=([0-9]{1,10}) pid=([1-9][0-9]{0,9}) role=(game|helper) event=";

struct Grammar {
    create: Regex,
    call: Regex,
    callback: Regex,
    p2p: Regex,
    apps: Regex,
    anchor: Regex,
    header: Regex,
}

fn grammar() -> &'static Grammar {
    static GRAMMAR: OnceLock<Grammar> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        let compile = |pattern: String| {
            Regex::new(&pattern).unwrap_or_else(|e| panic!("drm trace pattern {pattern}: {e}"))
        };
        Grammar {
            create: compile(format!(
                "{TRACE_HEAD}create-interface iface=([A-Za-z0-9_]{{1,64}})$"
            )),
            call: compile(format!("{TRACE_HEAD}call name=([A-Za-z0-9_]{{1,128}})$")),
            callback: compile(format!(
                "{TRACE_HEAD}callback id=([1-9][0-9]{{0,4}})(?: (?:(resp|state)=(-?[0-9]{{1,3}})|peer=([1-9][0-9]?)))?$"
            )),
            p2p: compile(format!(
                "{TRACE_HEAD}p2p op=(?:(accept) peer=([1-9][0-9]?) ok=([01])|(send|read) peer=([1-9][0-9]?) bytes=([0-9]{{1,10}}))$"
            )),
            apps: compile(format!(
                "{TRACE_HEAD}apps op=(build-id|build-id-given) ret=(-?[0-9]{{1,10}})$"
            )),
            // `trace=` is the LAST field and runs to the end of the line, spaces included (the macOS app folder holds
            // `Application Support`). Its length cap is checked by hand, in UTF-16 units.
            anchor: compile(
                "^\\[bridge-drm\\] appId=([0-9]{1,10}) mode=steamclient-layer crossover=([0-9]{1,4}(?:\\.[0-9]{1,6}){2,4}) client=([0-9]{1,20}) trace=(/[^\\x00-\\x1f\\x7f]*)$"
                    .to_string(),
            ),
            header: compile(format!(
                "^\\([0-9]{{2}}:[0-9]{{2}}:[0-9]{{2}}\\) \\[[A-Z]+\\]:{JS_SPACE}+(?:\\[[A-Za-z]+\\]:{JS_SPACE}+)?"
            )),
        }
    })
}

/// `String.length` of the JS twin: UTF-16 code units.
pub fn js_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Which process wrote a trace line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrmRole {
    Game,
    Helper,
}

/// The `resp` or `state` a callback line may carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrmDetailKey {
    Resp,
    State,
}

/// A callback's `resp=<n>` (only on 504) or `state=<n>` (only on 1221).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrmCallbackDetail {
    pub key: DrmDetailKey,
    pub value: i64,
}

/// The legacy P2P operation of a `p2p` line (Phase 58 D-08a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum DrmP2pOp {
    Accept { peer: String, ok: u8 },
    Send { peer: String, bytes: u64 },
    Read { peer: String, bytes: u64 },
}

/// The `apps` event's operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DrmAppsOp {
    BuildId,
    BuildIdGiven,
}

/// What a trace line says, tagged by its `event` word.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum DrmEventKind {
    CreateInterface {
        iface: String,
    },
    Call {
        name: String,
    },
    Callback {
        id: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<DrmCallbackDetail>,
        /// Per-launch peer ordinal (1..99, never a SteamID64); only on id 1202.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        peer: Option<String>,
    },
    P2p(DrmP2pOp),
    Apps {
        op: DrmAppsOp,
        ret: i64,
    },
}

/// One parsed `[drm-trace]` line, under the TypeScript's field names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrmTraceEvent {
    pub app_id: String,
    pub pid: u64,
    pub role: DrmRole,
    #[serde(flatten)]
    pub kind: DrmEventKind,
}

/// What the `[bridge-drm]` anchor says (`mode` is always `steamclient-layer`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrmLaunchAnchor {
    pub app_id: String,
    pub mode: &'static str,
    pub crossover: String,
    pub client: String,
    pub trace: String,
}

/// The kind of one legacy-P2P evidence event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrmP2pKind {
    Request,
    Accept,
    Send,
    Read,
}

/// Phase 58 D-08a: one ordered game-role 1202 / accept / send / read event that names a peer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrmP2pEvent {
    /// Order of the line among the game's trace events (ascending, from 1).
    pub seq: u64,
    pub kind: DrmP2pKind,
    pub peer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
}

/// What the census reads out of one app-log segment, under the TypeScript's field names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrmEvidence {
    pub anchored: bool,
    pub game_interfaces: Vec<String>,
    pub game_calls: Vec<String>,
    pub game_callbacks: Vec<u32>,
    pub game_lobby_enter_ok: bool,
    pub game_conn_states: Vec<i64>,
    /// D-08a: ordered game-role 1202 / accept / send / read events that name a peer.
    pub game_p2p: Vec<DrmP2pEvent>,
    pub helper_events: u64,
    pub pid_conflict: bool,
}

impl DrmEvidence {
    /// No anchor, no event: what an unreadable or unanchored log answers.
    pub fn empty() -> DrmEvidence {
        DrmEvidence {
            anchored: false,
            game_interfaces: Vec::new(),
            game_calls: Vec::new(),
            game_callbacks: Vec::new(),
            game_lobby_enter_ok: false,
            game_conn_states: Vec::new(),
            game_p2p: Vec::new(),
            helper_events: 0,
            pid_conflict: false,
        }
    }
}

fn all_zeros(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b == b'0')
}

fn number(text: &str) -> u64 {
    text.parse().unwrap_or(u64::MAX)
}

fn role_of(word: &str) -> DrmRole {
    if word == "game" {
        DrmRole::Game
    } else {
        DrmRole::Helper
    }
}

/// Parses one `[drm-trace]` line (one trailing `\r` is stripped first). `None` for anything outside the grammar: a line
/// longer than [`MAX_DRM_TRACE_LINE_CHARS`], a `resp` off 504, a `state` off 1221, a `peer=` off 1202 or all zeros, a P2P
/// peer of all zeros, or a send/read byte count above `u32::MAX`.
pub fn parse_drm_trace_line(line: &str) -> Option<DrmTraceEvent> {
    if js_len(line) > MAX_DRM_TRACE_LINE_CHARS {
        return None;
    }
    let l = line.strip_suffix('\r').unwrap_or(line);
    let g = grammar();
    let head = |m: &regex::Captures<'_>| (m[1].to_string(), number(&m[2]), role_of(&m[3]));
    if let Some(m) = g.create.captures(l) {
        let (app_id, pid, role) = head(&m);
        return Some(DrmTraceEvent {
            app_id,
            pid,
            role,
            kind: DrmEventKind::CreateInterface {
                iface: m[4].to_string(),
            },
        });
    }
    if let Some(m) = g.call.captures(l) {
        let (app_id, pid, role) = head(&m);
        return Some(DrmTraceEvent {
            app_id,
            pid,
            role,
            kind: DrmEventKind::Call {
                name: m[4].to_string(),
            },
        });
    }
    if let Some(m) = g.callback.captures(l) {
        let id = u32::try_from(number(&m[4])).ok()?;
        let key = m.get(5).map(|k| k.as_str());
        if key == Some("resp") && id != 504 {
            return None;
        }
        if key == Some("state") && id != 1221 {
            return None;
        }
        let cb_peer = m.get(7).map(|p| p.as_str());
        if let Some(peer) = cb_peer {
            if id != 1202 || all_zeros(peer) {
                return None;
            }
        }
        let (app_id, pid, role) = head(&m);
        let (detail, peer) = match (cb_peer, key) {
            (Some(peer), _) => (None, Some(peer.to_string())),
            (None, Some(key)) => (
                Some(DrmCallbackDetail {
                    key: if key == "resp" {
                        DrmDetailKey::Resp
                    } else {
                        DrmDetailKey::State
                    },
                    value: m[6].parse().ok()?,
                }),
                None,
            ),
            (None, None) => (None, None),
        };
        return Some(DrmTraceEvent {
            app_id,
            pid,
            role,
            kind: DrmEventKind::Callback { id, detail, peer },
        });
    }
    if let Some(m) = g.p2p.captures(l) {
        let (app_id, pid, role) = head(&m);
        if m.get(4).is_some() {
            let peer = m.get(5)?.as_str();
            if all_zeros(peer) {
                return None;
            }
            return Some(DrmTraceEvent {
                app_id,
                pid,
                role,
                kind: DrmEventKind::P2p(DrmP2pOp::Accept {
                    peer: peer.to_string(),
                    ok: u8::from(&m[6] == "1"),
                }),
            });
        }
        let op = m.get(7)?.as_str();
        let peer = m.get(8)?.as_str();
        let bytes = number(&m[9]);
        if all_zeros(peer) || bytes > MAX_U32 {
            return None;
        }
        let peer = peer.to_string();
        return Some(DrmTraceEvent {
            app_id,
            pid,
            role,
            kind: DrmEventKind::P2p(if op == "send" {
                DrmP2pOp::Send { peer, bytes }
            } else {
                DrmP2pOp::Read { peer, bytes }
            }),
        });
    }
    if let Some(m) = g.apps.captures(l) {
        let (app_id, pid, role) = head(&m);
        return Some(DrmTraceEvent {
            app_id,
            pid,
            role,
            kind: DrmEventKind::Apps {
                op: if &m[4] == "build-id" {
                    DrmAppsOp::BuildId
                } else {
                    DrmAppsOp::BuildIdGiven
                },
                ret: m[5].parse().ok()?,
            },
        });
    }
    None
}

/// The canonical text of one event: the grammar the relog writes, never raw file bytes.
pub fn format_drm_trace_line(ev: &DrmTraceEvent) -> String {
    let role = match ev.role {
        DrmRole::Game => "game",
        DrmRole::Helper => "helper",
    };
    let head = format!("[drm-trace] appId={} pid={} role={role}", ev.app_id, ev.pid);
    match &ev.kind {
        DrmEventKind::CreateInterface { iface } => {
            format!("{head} event=create-interface iface={iface}")
        }
        DrmEventKind::Call { name } => format!("{head} event=call name={name}"),
        DrmEventKind::Callback { id, detail, peer } => {
            let mut out = format!("{head} event=callback id={id}");
            if let Some(detail) = detail {
                let key = match detail.key {
                    DrmDetailKey::Resp => "resp",
                    DrmDetailKey::State => "state",
                };
                out.push_str(&format!(" {key}={}", detail.value));
            }
            if let Some(peer) = peer {
                out.push_str(&format!(" peer={peer}"));
            }
            out
        }
        DrmEventKind::P2p(DrmP2pOp::Accept { peer, ok }) => {
            format!("{head} event=p2p op=accept peer={peer} ok={ok}")
        }
        DrmEventKind::P2p(DrmP2pOp::Send { peer, bytes }) => {
            format!("{head} event=p2p op=send peer={peer} bytes={bytes}")
        }
        DrmEventKind::P2p(DrmP2pOp::Read { peer, bytes }) => {
            format!("{head} event=p2p op=read peer={peer} bytes={bytes}")
        }
        DrmEventKind::Apps { op, ret } => {
            let op = match op {
                DrmAppsOp::BuildId => "build-id",
                DrmAppsOp::BuildIdGiven => "build-id-given",
            };
            format!("{head} event=apps op={op} ret={ret}")
        }
    }
}

/// Parses a `[bridge-drm]` launch anchor payload (the logger header already stripped). `trace=` runs to the end of
/// the line and may hold spaces. There is deliberately no anchor formatter here: the head (97.1-10) is the only writer.
pub fn parse_drm_launch_anchor(payload: &str) -> Option<DrmLaunchAnchor> {
    if js_len(payload) > MAX_DRM_ANCHOR_CHARS {
        return None;
    }
    let l = payload.strip_suffix('\r').unwrap_or(payload);
    let m = grammar().anchor.captures(l)?;
    let trace = m[4].to_string();
    // `[^...]{0,1023}` after the slash, in UTF-16 units.
    if js_len(&trace) > MAX_ANCHOR_TRACE_TAIL + 1 {
        return None;
    }
    Some(DrmLaunchAnchor {
        app_id: m[1].to_string(),
        mode: "steamclient-layer",
        crossover: m[2].to_string(),
        client: m[3].to_string(),
        trace,
    })
}

/// The relog prefix every re-logged trace line starts with: `bridge drm [<appId>]: `.
pub fn drm_relog_prefix(app_id: &str) -> String {
    format!("bridge drm [{app_id}]: ")
}

/// Strips one GameLib logger header (`(HH:MM:SS) [LEVEL]:  [Prefix]:  `) if present; otherwise returns the line.
pub fn app_log_payload(line: &str) -> &str {
    match grammar().header.find(line) {
        Some(m) => &line[m.end()..],
        None => line,
    }
}

/// Appends `item` unless it is already there: the insertion-ordered set of the TypeScript.
fn push_unique(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|existing| existing == item) {
        list.push(item.to_string());
    }
}

/// Extracts the DRM evidence for `app_id` from one app-log text: the LAST `[bridge-drm]` anchor for the appId, then every
/// `bridge drm [<appId>]: ` trace line after it. A `role=helper` line is counted in `helper_events` and never as game
/// evidence; a game pid that is also a helper pid is a `pid_conflict`.
pub fn extract_drm_evidence(app_id: &str, app_log_text: &str) -> DrmEvidence {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return DrmEvidence::empty();
    }
    let lines: Vec<&str> = app_log_text.split('\n').collect();
    let mut anchor_idx: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        if js_len(line) > MAX_DRM_ANCHOR_CHARS + 128 {
            continue;
        }
        if parse_drm_launch_anchor(app_log_payload(line)).is_some_and(|a| a.app_id == app_id) {
            anchor_idx = Some(i);
        }
    }
    let Some(anchor_idx) = anchor_idx else {
        return DrmEvidence::empty();
    };

    let prefix = drm_relog_prefix(app_id);
    let mut ifaces: Vec<String> = Vec::new();
    let mut calls: Vec<String> = Vec::new();
    let mut callbacks: BTreeSet<u32> = BTreeSet::new();
    let mut conn_states: BTreeSet<i64> = BTreeSet::new();
    let mut lobby_enter_ok = false;
    let mut p2p: Vec<DrmP2pEvent> = Vec::new();
    let mut seq: u64 = 0;
    let mut game_pids: BTreeSet<u64> = BTreeSet::new();
    let mut helper_pids: BTreeSet<u64> = BTreeSet::new();
    let mut helper_events: u64 = 0;
    let mut considered: usize = 0;
    for line in &lines[anchor_idx + 1..] {
        if js_len(line) > MAX_DRM_TRACE_LINE_CHARS + 128 {
            continue;
        }
        let payload = app_log_payload(line);
        let Some(rest) = payload.strip_prefix(prefix.as_str()) else {
            continue;
        };
        let Some(ev) = parse_drm_trace_line(rest) else {
            continue;
        };
        if ev.app_id != app_id {
            continue;
        }
        considered += 1;
        if considered > MAX_DRM_TRACE_LINES {
            break;
        }
        if ev.role == DrmRole::Helper {
            helper_events += 1;
            helper_pids.insert(ev.pid);
            continue;
        }
        game_pids.insert(ev.pid);
        seq += 1;
        match &ev.kind {
            DrmEventKind::CreateInterface { iface } => push_unique(&mut ifaces, iface),
            DrmEventKind::P2p(op) => {
                if p2p.len() < MAX_DRM_P2P_EVENTS {
                    p2p.push(match op {
                        DrmP2pOp::Accept { peer, ok } => DrmP2pEvent {
                            seq,
                            kind: DrmP2pKind::Accept,
                            peer: peer.clone(),
                            bytes: None,
                            ok: Some(*ok == 1),
                        },
                        DrmP2pOp::Send { peer, bytes } => DrmP2pEvent {
                            seq,
                            kind: DrmP2pKind::Send,
                            peer: peer.clone(),
                            bytes: Some(*bytes),
                            ok: None,
                        },
                        DrmP2pOp::Read { peer, bytes } => DrmP2pEvent {
                            seq,
                            kind: DrmP2pKind::Read,
                            peer: peer.clone(),
                            bytes: Some(*bytes),
                            ok: None,
                        },
                    });
                }
            }
            DrmEventKind::Callback { id, detail, peer } => {
                callbacks.insert(*id);
                if let Some(peer) = peer {
                    if *id == 1202 && p2p.len() < MAX_DRM_P2P_EVENTS {
                        p2p.push(DrmP2pEvent {
                            seq,
                            kind: DrmP2pKind::Request,
                            peer: peer.clone(),
                            bytes: None,
                            ok: None,
                        });
                    }
                }
                if *id == 504 && detail.as_ref().is_some_and(|d| d.value == 1) {
                    lobby_enter_ok = true;
                }
                if *id == 1221 {
                    if let Some(detail) = detail {
                        conn_states.insert(detail.value);
                    }
                }
            }
            DrmEventKind::Call { name } => push_unique(&mut calls, name),
            DrmEventKind::Apps { .. } => {}
        }
    }
    DrmEvidence {
        anchored: true,
        game_interfaces: ifaces,
        game_calls: calls,
        game_callbacks: callbacks.into_iter().collect(),
        game_lobby_enter_ok: lobby_enter_ok,
        game_conn_states: conn_states.into_iter().collect(),
        game_p2p: p2p,
        helper_events,
        pid_conflict: game_pids.intersection(&helper_pids).next().is_some(),
    }
}

/// The flags of the best candidate peer (`score_legacy_p2p_join`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyP2pScore {
    pub request: bool,
    pub accepted: bool,
    pub send: bool,
    pub read: bool,
    pub complete: bool,
}

/// Phase 58 D-08a over one launch's game-role events. For some peer X ALL of: a 1202 delivery naming X, a later
/// `AcceptP2PSessionWithUser(X)`, a send to X with nonzero bytes, a read from X with nonzero bytes. Answers the flags of
/// the best candidate peer (most clauses met, the first met on a tie) so a failure can say which clause is missing. The
/// peer is never answered: callers print fixed phrases only.
pub fn score_legacy_p2p_join(events: &[DrmP2pEvent]) -> LegacyP2pScore {
    let none = LegacyP2pScore {
        request: false,
        accepted: false,
        send: false,
        read: false,
        complete: false,
    };
    let mut best = none;
    let mut best_score: i32 = -1;
    let mut peers: Vec<&str> = Vec::new();
    for e in events {
        if !peers.contains(&e.peer.as_str()) {
            peers.push(&e.peer);
        }
    }
    for peer in peers {
        let mine: Vec<&DrmP2pEvent> = events.iter().filter(|e| e.peer == peer).collect();
        let req_seq = mine
            .iter()
            .find(|e| e.kind == DrmP2pKind::Request)
            .map(|e| e.seq);
        let request = req_seq.is_some();
        let accepted = req_seq.is_some_and(|req| {
            mine.iter()
                .any(|e| e.kind == DrmP2pKind::Accept && e.seq > req)
        });
        let send = mine
            .iter()
            .any(|e| e.kind == DrmP2pKind::Send && e.bytes.unwrap_or(0) > 0);
        let read = mine
            .iter()
            .any(|e| e.kind == DrmP2pKind::Read && e.bytes.unwrap_or(0) > 0);
        let score = [request, accepted, send, read]
            .iter()
            .filter(|flag| **flag)
            .count() as i32;
        if score > best_score {
            best_score = score;
            best = LegacyP2pScore {
                request,
                accepted,
                send,
                read,
                complete: request && accepted && send && read,
            };
        }
    }
    best
}

// ---------------------------------------------------------------------------------------------
// The trace file
// ---------------------------------------------------------------------------------------------

/// What [`parse_drm_trace_file`] made of a trace file's text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum ParsedDrmTrace {
    Ok {
        events: Vec<DrmTraceEvent>,
        rejected: usize,
    },
    Oversize,
}

/// Parses a trace file's text for `app_id`: at most [`MAX_DRM_TRACE_BYTES`] (UTF-16 units) of text and
/// [`MAX_DRM_TRACE_LINES`] non-blank lines are read, a line outside the grammar or for another appId is `rejected`, and
/// a blank line (or a lone `\r`) is skipped.
pub fn parse_drm_trace_file(text: &str, app_id: &str) -> ParsedDrmTrace {
    if js_len(text) > MAX_DRM_TRACE_BYTES {
        return ParsedDrmTrace::Oversize;
    }
    let mut events = Vec::new();
    let mut rejected = 0;
    let mut seen = 0;
    for line in text.split('\n') {
        if line.is_empty() || line == "\r" {
            continue;
        }
        seen += 1;
        if seen > MAX_DRM_TRACE_LINES {
            rejected += 1;
            continue;
        }
        match parse_drm_trace_line(line) {
            Some(ev) if ev.app_id == app_id => events.push(ev),
            _ => rejected += 1,
        }
    }
    ParsedDrmTrace::Ok { events, rejected }
}

/// `read_to_end` over an already opened file, capped at `limit + 1` bytes so a file that grew past `limit` is seen to.
fn read_capped(file: &mut fs::File, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Opens the regular file at `path` without following a link at the final component. On unix the open is `O_NOFOLLOW` (a
/// link there fails, `ELOOP`) and `O_NONBLOCK` (a FIFO there never blocks the open), and the opened file's own `fstat` must
/// say regular file: nothing is checked by name first, so there is no window between a check and the open.
pub(crate) fn open_regular_nofollow(path: &Path) -> std::io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::other("not a regular file"));
    }
    Ok(file)
}

/// The trailing `min(size, MAX_APP_LOG_BYTES)` bytes of the app log at `path`, ending at `size` (the size the census
/// observed when it listed the file), decoded as `Buffer.toString('utf-8')` does (invalid sequences become U+FFFD).
/// `None` when the path is a link or not a regular file, cannot be opened, is now shorter than `size`, or cannot be
/// read. Never writes.
pub fn read_app_log_tail(path: &Path, size: u64) -> Option<String> {
    let mut file = open_regular_nofollow(path).ok()?;
    if file.metadata().ok()?.len() < size {
        return None;
    }
    let len = size.min(MAX_APP_LOG_BYTES);
    file.seek(SeekFrom::Start(size - len)).ok()?;
    let mut bytes = vec![0u8; usize::try_from(len).ok()?];
    file.read_exact(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

// ---------------------------------------------------------------------------------------------
// The segment of an app log one launch wrote
// ---------------------------------------------------------------------------------------------

/// One app-log file as the segment rules see it: when it was last written and what it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct AppLogText {
    pub mtime_ms: f64,
    pub text: String,
}

/// Where a DRM launch segment starts: the file (an index into the files as given) and the line of its last anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrmSegment {
    pub file_index: usize,
    pub line_index: usize,
}

/// Orders file indexes newest first, a tie keeping the order given (`Array.prototype.sort` is stable).
fn newest_first(files: &[AppLogText]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by(|a, b| {
        files[*b]
            .mtime_ms
            .partial_cmp(&files[*a].mtime_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    order
}

/// Phase 56 (D-15): where the DRM launch segment for `app_id` starts. The launch anchor is a genuine
/// `[bridge-drm] appId=<appid> ...` payload (logger header stripped, anchored at the payload start). Takes the newest
/// file holding one and the line of its LAST anchor. `None` when no file has an anchor or `app_id` is not all digits.
pub fn drm_app_log_segment_for(app_id: &str, files: &[AppLogText]) -> Option<DrmSegment> {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    for index in newest_first(files) {
        let mut last = None;
        for (line_index, line) in files[index].text.split('\n').enumerate() {
            if parse_drm_launch_anchor(app_log_payload(line)).is_some_and(|a| a.app_id == app_id) {
                last = Some(line_index);
            }
        }
        if let Some(line_index) = last {
            return Some(DrmSegment {
                file_index: index,
                line_index,
            });
        }
    }
    None
}

/// The text of the segment: the located file from its anchor line, then (WR-06) the full text of every newer file in
/// ascending mtime order, so evidence written after a `gamelib.log` rotation is still read.
pub fn segment_text(files: &[AppLogText], segment: &DrmSegment) -> String {
    let Some(file) = files.get(segment.file_index) else {
        return String::new();
    };
    let mut newer: Vec<&AppLogText> = files
        .iter()
        .filter(|other| other.mtime_ms > file.mtime_ms)
        .collect();
    newer.sort_by(|x, y| {
        x.mtime_ms
            .partial_cmp(&y.mtime_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut out = file
        .text
        .split('\n')
        .skip(segment.line_index)
        .collect::<Vec<_>>()
        .join("\n");
    for other in newer {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&other.text);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// The trace-file writer
// ---------------------------------------------------------------------------------------------

/// A prepared per-launch trace file: its path (not yet created: the patched `lsteamclient` creates it) and the launch id
/// its name carries, which is the stamp [`crate::head::wine_log::drm_wine_log_path`] must also be given so the wine log
/// sits beside its trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedDrmTrace {
    pub path: PathBuf,
    pub launch_id: u64,
}

/// `<appId>-<digits>` with the suffix, the name shape retention matches: `Some(id)` for `<app_id>-<1..16 digits>.log` or
/// `.wine.log`. The `.stage.wine.log` suffix cannot match: `.stage` follows the digits.
pub(crate) fn retained_launch_id(name: &str, app_id: &str) -> Option<u64> {
    let stem = name.strip_suffix(".log")?;
    let stem = stem.strip_suffix(".wine").unwrap_or(stem);
    let digits = stem.strip_prefix(app_id)?.strip_prefix('-')?;
    if !(1..=16).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Removes the trace files of all but the newest `DRM_TRACE_KEEP_PER_APP - 1` launches of `app_id` under `root`. A launch's
/// `<appId>-<id>.log` and `<appId>-<id>.wine.log` are one group, so an orphan wine log (the game died before it wrote a
/// trace) is pruned too. Only regular files (lstat, never a link) whose name matched are removed. A removal that fails is
/// a warning, never an error; answers how many failed. A listing that fails is a warning and removes nothing.
fn prune_old_launches(
    root: &Path,
    app_id: &str,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> usize {
    let Ok(entries) = fs::read_dir(root) else {
        log::warn!("SteamGame: DRM trace retention failed for appId {app_id}");
        return 0;
    };
    let mut by_id: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Some(id) = retained_launch_id(&name, app_id) else {
            continue;
        };
        if !fs::symlink_metadata(root.join(&name)).is_ok_and(|m| m.is_file()) {
            continue;
        }
        by_id.entry(id).or_default().push(name);
    }
    let mut failed = 0;
    for (_, names) in by_id.iter().rev().skip(DRM_TRACE_KEEP_PER_APP - 1) {
        for name in names {
            if let Err(e) = remove(&root.join(name)) {
                failed += 1;
                log::warn!(
                    "SteamGame: DRM log removal failed for {name} ({:?})",
                    e.kind()
                );
            }
        }
    }
    failed
}

/// Prepares the per-launch trace file for `app_id` under `app_folder`: makes `<appFolder>/steam-bridge/drm/trace` (mode
/// 0700, a real directory, never a link), prunes the old launches' files (the newest seven stay, eight with this one), and
/// names this launch's trace file `<appId>-<launchId>.log`, the launch id being `now_ms` (a launch stamp in milliseconds).
/// Every error is a fixed word, never a path.
pub fn prepare_drm_trace_file(
    app_folder: &Path,
    app_id: &str,
    now_ms: u64,
) -> Result<PreparedDrmTrace, &'static str> {
    if !app_folder.is_absolute() || app_folder.to_string_lossy().chars().any(|c| c < ' ') {
        return Err("invalid app folder for DRM trace");
    }
    let [root, _] = trace_roots(app_folder);
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&root)
        .map_err(|_| "trace dir could not be created")?;
    let meta = fs::symlink_metadata(&root).map_err(|_| "trace dir could not be read")?;
    if !meta.is_dir() {
        return Err("trace dir is a symlink or not a directory");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700))
            .map_err(|_| "trace dir permissions could not be set")?;
    }
    if app_id.is_empty() || app_id.len() > 10 || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("invalid DRM trace file name");
    }
    prune_old_launches(&root, app_id, &|path| fs::remove_file(path));
    Ok(PreparedDrmTrace {
        path: root.join(format!("{app_id}-{now_ms}.log")),
        launch_id: now_ms,
    })
}

// ---------------------------------------------------------------------------------------------
// The relog writer
// ---------------------------------------------------------------------------------------------

/// The `not relogged` line: a status word and a fixed detail, never a path.
fn not_relogged(app_id: &str, status: &str, detail: &str) -> Vec<String> {
    vec![format!(
        "SteamGame: DRM trace for appId {app_id} not relogged ({status}: {detail})"
    )]
}

/// Relogs the trace file the patched `lsteamclient` wrote for `app_id`: answers the log lines (the caller writes them at
/// info level, under the `[Steam]` prefix), one `bridge drm [<appId>]: <canonical event line>` per accepted event, then the
/// `SteamGame: DRM trace for appId <id> relogged events=<n> rejected=<m>` summary. A file that is missing, not a regular
/// file, larger than [`MAX_DRM_TRACE_BYTES`] or unreadable answers one `not relogged (<status>: <detail>)` line.
///
/// It never relogs raw file bytes: every event is parsed and re-formatted through the canonical grammar, so a game cannot
/// forge a `[bridge-drm]` anchor or a `role=game` event by what it writes (strict bridge-verified criterion). The read is
/// bounded and `O_NOFOLLOW`; a detail is a fixed word or a byte count, never the path or an OS message.
pub fn relog_drm_trace(app_id: &str, trace_file: &Path) -> Vec<String> {
    let meta = match fs::symlink_metadata(trace_file) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return not_relogged(app_id, "missing", "no trace file")
        }
        Err(_) => return not_relogged(app_id, "error", "stat failed"),
    };
    if !meta.is_file() {
        return not_relogged(app_id, "refused", "not a regular file");
    }
    if meta.len() > MAX_DRM_TRACE_BYTES as u64 {
        return not_relogged(app_id, "oversize", &format!("{} bytes", meta.len()));
    }
    let mut file = match open_regular_nofollow(trace_file) {
        Ok(file) => file,
        Err(_) => return not_relogged(app_id, "refused", "not a regular file"),
    };
    let Ok(bytes) = read_capped(&mut file, MAX_DRM_TRACE_BYTES as u64) else {
        return not_relogged(app_id, "error", "read failed");
    };
    let text = String::from_utf8_lossy(&bytes);
    match parse_drm_trace_file(&text, app_id) {
        ParsedDrmTrace::Oversize => not_relogged(app_id, "oversize", "text too large"),
        ParsedDrmTrace::Ok { events, rejected } => {
            let prefix = drm_relog_prefix(app_id);
            let mut lines: Vec<String> = events
                .iter()
                .map(|ev| format!("{prefix}{}", format_drm_trace_line(ev)))
                .collect();
            lines.push(format!(
                "SteamGame: DRM trace for appId {app_id} relogged events={} rejected={rejected}",
                events.len()
            ));
            lines
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retention_names_are_the_two_log_shapes_of_a_launch_and_nothing_else() {
        assert_eq!(retained_launch_id("219990-5.log", "219990"), Some(5));
        assert_eq!(retained_launch_id("219990-5.wine.log", "219990"), Some(5));
        assert_eq!(
            retained_launch_id("219990-5.stage.wine.log", "219990"),
            None
        );
        assert_eq!(
            retained_launch_id("219990-5.overlay.wine.log", "219990"),
            None
        );
        assert_eq!(retained_launch_id("219990-.log", "219990"), None);
        assert_eq!(retained_launch_id("219990-x.log", "219990"), None);
        assert_eq!(retained_launch_id("2199900-5.log", "219990"), None);
        assert_eq!(
            retained_launch_id("219990-12345678901234567.log", "219990"),
            None
        );
        assert_eq!(
            retained_launch_id("219990-1234567890123456.log", "219990"),
            Some(1_234_567_890_123_456)
        );
    }

    #[test]
    fn a_failed_removal_is_counted_and_does_not_stop_the_others() {
        let dir = tempfile::tempdir().expect("temp dir");
        for id in 1..=9u64 {
            fs::write(dir.path().join(format!("7-{id}.log")), "x").expect("write");
        }
        let attempts = std::cell::Cell::new(0);
        let failed = prune_old_launches(dir.path(), "7", &|_| {
            attempts.set(attempts.get() + 1);
            Err(std::io::Error::other("removal refused"))
        });
        // Nine launches, the newest seven stay: two names are tried, both fail, the run goes on.
        assert_eq!(attempts.get(), 2);
        assert_eq!(failed, 2);
    }

    #[test]
    fn the_launch_id_is_the_stamp_the_wine_log_shares() {
        let dir = tempfile::tempdir().expect("temp dir");
        let prepared = prepare_drm_trace_file(dir.path(), "219990", 1_795_953_600_123)
            .expect("prepares under an absolute folder");
        assert_eq!(prepared.launch_id, 1_795_953_600_123);
        let wine =
            crate::head::wine_log::drm_wine_log_path(dir.path(), "219990", prepared.launch_id)
                .expect("a wine log path");
        assert_eq!(
            wine.to_string_lossy().replace(".wine.log", ".log"),
            prepared.path.to_string_lossy()
        );
    }

    #[test]
    fn a_tail_read_ends_at_the_observed_size_and_refuses_a_shorter_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("gamelib.log");
        fs::write(&path, "0123456789").expect("write");
        assert_eq!(read_app_log_tail(&path, 10).as_deref(), Some("0123456789"));
        // The file has grown past what the census saw: the window still ends at the observed size.
        assert_eq!(read_app_log_tail(&path, 4).as_deref(), Some("0123"));
        assert_eq!(read_app_log_tail(&path, 0).as_deref(), Some(""));
        // The file is now shorter than the census saw.
        assert_eq!(read_app_log_tail(&path, 11), None);
        assert_eq!(read_app_log_tail(&dir.path().join("absent"), 1), None);
        assert_eq!(read_app_log_tail(dir.path(), 0), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_tail_read_never_follows_a_link() {
        let dir = tempfile::tempdir().expect("temp dir");
        let real = dir.path().join("real.log");
        let link = dir.path().join("gamelib.log");
        fs::write(&real, "secret").expect("write");
        std::os::unix::fs::symlink(&real, &link).expect("symlink");
        assert_eq!(read_app_log_tail(&link, 6), None);
        assert_eq!(read_app_log_tail(&real, 6).as_deref(), Some("secret"));
    }
}
