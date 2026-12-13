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
//! **The patterns.** The crate's `regex` is built lean (no Unicode tables): `\d`, `\s` and `\w` do not compile, so the
//! patterns spell `[0-9]` and the JS whitespace set out ([`JS_SPACE`]).
//!
//! Secret hygiene (T-28-04): nothing here logs a path, a pid or trace text.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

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
