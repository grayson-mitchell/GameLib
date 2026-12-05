//! The update-state cache and the pure decision behind the update badge (D-03 group 3, D-24).
//!
//! `updateDetection.ts` classifies each installed app (reads its ACF, bridge or native), asks Steam's
//! anonymous PICS service for the branch builds, and then decides per app what the badge says. The TS
//! keeps the first two (they are I/O and a 20 s timeout) and sends the Rust owner one
//! [`UpdateObservation`] per app. [`decide`] is the third step, ported branch for branch, and the owner
//! holds what it decides: the state, the time PICS was last answered for the app, and the estimate.
//! A bridge app whose bottle holds it but whose ACF did not read is sent too, with no candidate, and
//! is decided `unknown`/`acf-unreadable` (quick 261203-qaq: the TS used to drop it).
//!
//! The decision needs the cache (a PICS answer inside the TTL is reused, a failure keeps the prior state),
//! so it lives with the cache and not in the TS. Because the owner decides whether PICS has to be asked
//! at all, [`Owner::update_needs_pics`] tells the TS which apps to put in its one batched call before it
//! makes it.
//!
//! `UpdateState` serialises to the TS `SteamUpdateState` (camelCase, an absent option is an absent key).
//! The cache is per boot and is never persisted.

use std::collections::HashMap;

use gamelib_steampoll::acf_state::{is_acf_update_pending, AcfUpdateFields};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mirror::{MirrorFrame, UpdateChange};
use crate::owner::Owner;

/// How long a PICS answer for an app is reused (`STEAM_UPDATE_PICS_TTL_MS`).
pub const STEAM_UPDATE_PICS_TTL_MS: u64 = 600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateKind {
    /// An ACF in a bridge bottle.
    Bridge,
    /// An ACF in a native Steam library root.
    Registered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateStateValue {
    Stale,
    Current,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateReason {
    BranchUnresolved,
    PicsTimeout,
    PicsFailed,
    AcfUnreadable,
}

/// The ACF's download counters while Steam has an update pending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePending {
    pub bytes_to_download: u64,
    pub bytes_downloaded: u64,
    pub scheduled_auto_update: u64,
}

/// `SteamUpdateEstimate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEstimate {
    pub target_build: String,
    pub download_bytes: u64,
    pub peak_bytes: u64,
    pub old_manifest_available: bool,
    pub computed_at: u64,
}

/// `SteamUpdateState`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    pub app_id: String,
    pub kind: UpdateKind,
    pub state: UpdateStateValue,
    pub installed_build: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_build: Option<String>,
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<UpdateReason>,
    pub checked_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<UpdatePending>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate: Option<UpdateEstimate>,
}

/// What the TS got from PICS for one detection pass.
#[derive(Debug, Clone, PartialEq)]
pub enum PicsInput {
    /// No call was made (nothing in the pass needed one).
    NotAsked,
    /// The call answered. `branches` is `apps[appId].appinfo.depots.branches` for this app, or `None`
    /// when the answer had no such entry.
    Answer { branches: Option<Value> },
    /// The call failed, or there was no client to make it.
    Failed,
    /// The call hit the pass's timeout.
    Timeout,
}

/// One app of one detection pass, as the TS saw it.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateObservation {
    pub app_id: String,
    pub kind: UpdateKind,
    /// The ACF's update fields. `None` is the TS wire `candidate: null`: a bridge app whose bridge bottle
    /// holds it and whose ACF did not read. [`decide`] makes it `unknown`/`acf-unreadable`, and PICS is
    /// never asked about it.
    pub candidate: Option<AcfUpdateFields>,
    pub pics: PicsInput,
    /// Steam was probed and no Steam process is running (`false` when it was not probed or is running).
    pub steam_not_running: bool,
    /// The pass bypasses the TTL.
    pub force: bool,
    /// The clock at the start of the pass.
    pub now_ms: u64,
}

/// What a [`Decision`] does to the app's PICS time in the cache.
///
/// A time stands in the cache only while the app's state carries that PICS answer as its target: it is
/// what lets [`reusable_target`] hand the target back inside the TTL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PicsAt {
    /// Leave the recorded time as it is (the TS `cache.set(s, undefined)`).
    Keep,
    /// Record this time as the app's PICS answer.
    Set(u64),
    /// Remove the recorded time: the new state was not produced by a PICS answer (a pending ACF's target,
    /// or an ACF that did not read). Left in place, the time would let the next pass inside the TTL reuse
    /// the state's target as if PICS had said it.
    Clear,
}

/// What [`decide`] settles: the state, and what becomes of the app's PICS time.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub state: UpdateState,
    pub pics_at: PicsAt,
}

/// The branch the app is on: its beta key, else `public`.
fn branch_of(c: &AcfUpdateFields) -> String {
    c.beta_key
        .as_deref()
        .filter(|k| !k.is_empty())
        .unwrap_or("public")
        .to_string()
}

/// Whether the app's state can come from PICS at all: a bridge install always can; a Steam-registered one
/// only when Steam is definitely not running and the ACF does not already say an update is pending. An
/// app whose ACF did not read never can: there is no installed build or branch to compare with.
fn wants_pics(obs: &UpdateObservation) -> bool {
    match &obs.candidate {
        None => false,
        Some(c) => {
            obs.kind == UpdateKind::Bridge || (obs.steam_not_running && !is_acf_update_pending(c))
        }
    }
}

/// The cached PICS build to reuse for this pass, if there is one: not forced, the same branch and kind,
/// and answered less than `ttl_ms` ago.
fn reusable_target(
    prior: Option<&UpdateState>,
    prior_pics_at: Option<u64>,
    obs: &UpdateObservation,
    branch: &str,
    ttl_ms: u64,
) -> Option<String> {
    if obs.force || !wants_pics(obs) {
        return None;
    }
    let prior = prior?;
    let at = prior_pics_at?;
    let target = prior.target_build.as_deref().filter(|t| !t.is_empty())?;
    let age = i128::from(obs.now_ms) - i128::from(at);
    (prior.branch == branch && prior.kind == obs.kind && age < i128::from(ttl_ms))
        .then(|| target.to_string())
}

/// Whether the TS has to ask PICS about this app in this pass (the TS `needPics` membership).
pub fn needs_pics(
    prior: Option<&UpdateState>,
    prior_pics_at: Option<u64>,
    obs: &UpdateObservation,
    ttl_ms: u64,
) -> bool {
    let Some(c) = obs.candidate.as_ref() else {
        return false;
    };
    wants_pics(obs) && reusable_target(prior, prior_pics_at, obs, &branch_of(c), ttl_ms).is_none()
}

/// The decision for a bridge app whose ACF did not read: `unknown`/`acf-unreadable`, with the installed
/// build and branch the owner last held (or `""` and `public`), and no target, pending or estimate.
///
/// It answers [`PicsAt::Clear`] because it replaces the prior with a state no PICS answer produced: a PICS
/// time left beside it would let a later pass reuse a target this state no longer carries.
fn unreadable(prior: Option<&UpdateState>, obs: &UpdateObservation) -> Decision {
    Decision {
        state: UpdateState {
            app_id: obs.app_id.clone(),
            kind: obs.kind,
            state: UpdateStateValue::Unknown,
            installed_build: prior.map_or_else(String::new, |p| p.installed_build.clone()),
            target_build: None,
            branch: prior.map_or_else(|| "public".to_string(), |p| p.branch.clone()),
            reason: Some(UpdateReason::AcfUnreadable),
            checked_at: obs.now_ms,
            pending: None,
            estimate: None,
        },
        pics_at: PicsAt::Clear,
    }
}

/// The TS `isGated`: a branch that wants a password.
fn is_gated(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !(s.is_empty() || s == "0"),
        Some(_) => true,
    }
}

/// `String(buildid)` for the values PICS sends: a string as it is, an integer-valued number in plain digits.
fn build_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                Some(u.to_string())
            } else if let Some(i) = n.as_i64() {
                Some(i.to_string())
            } else {
                let f = n.as_f64()?;
                (f.is_finite() && f.fract() == 0.0 && f.abs() < 1e21).then(|| format!("{f:.0}"))
            }
        }
        _ => None,
    }
}

/// `resolveBuild`: the PICS build for `branch`, or `None` when it cannot be read anonymously (no entry, a
/// password-gated branch, no build id, or one that is not a plain positive number).
fn resolve_build(branches: Option<&Value>, branch: &str) -> Option<String> {
    let entry = branches?.get(branch)?.as_object()?;
    if is_gated(entry.get("pwdrequired")) {
        return None;
    }
    let text = build_text(entry.get("buildid")?)?;
    let plain = (1..=20).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    (plain && text != "0").then_some(text)
}

/// The decision tree of `detectSteamUpdates` for one app, as a pure function.
///
/// `prior` and `prior_pics_at` are what the cache held for the app. In order, the branches are:
///
/// 0. a bridge app whose ACF did not read (no candidate) is `unknown`/`acf-unreadable`, and its PICS time
///    is cleared (see [`unreadable`]);
/// 1. a Steam-registered app whose ACF says an update is pending is `stale` from the ACF alone. The
///    target is the ACF's, so the app's PICS time is cleared, and the next pass that is not pending asks
///    PICS again instead of reusing a build PICS never said (quick 261203-qaq);
/// 2. a build to reuse (inside the TTL, same branch and kind, not forced) is the target;
/// 3. an app PICS was asked about takes the build for its branch from the answer, and an answer that
///    cannot be read is `branch-unresolved`; a timeout or a failure is `pics-timeout` or `pics-failed`;
/// 4. with a target the state is `stale` or `current` by comparing it with the installed build;
/// 5. without one, a PICS failure (`pics-failed` or `pics-timeout`) never invents a state. A registered
///    app with a prior keeps what it had (or, if the ACF reached the known target, becomes `current`; if
///    the ACF moved to another build, keeps its state and fixes the build); a bridge app keeps its prior
///    state with the reason; with no prior, either kind is `unknown` with the reason (quick 261203-qaq:
///    the TS made a registered one `current`);
/// 6. a registered app whose PICS was not asked (Steam running) or whose answer left the branch
///    unresolved is `current` from its ACF; a bridge app is `unknown`/`branch-unresolved`.
///
/// The estimate is carried over when the new target is the one it was computed for.
pub fn decide(
    prior: Option<&UpdateState>,
    prior_pics_at: Option<u64>,
    obs: &UpdateObservation,
    ttl_ms: u64,
) -> Decision {
    let Some(c) = obs.candidate.as_ref() else {
        return unreadable(prior, obs);
    };
    let branch = branch_of(c);
    let now = obs.now_ms;
    let base = UpdateState {
        app_id: obs.app_id.clone(),
        kind: obs.kind,
        state: UpdateStateValue::Unknown,
        installed_build: c.buildid.clone(),
        target_build: None,
        branch: branch.clone(),
        reason: None,
        checked_at: now,
        pending: None,
        estimate: None,
    };
    let mut pics_at = PicsAt::Keep;

    let mut next = if obs.kind == UpdateKind::Registered && is_acf_update_pending(c) {
        // The ACF's `TargetBuildID` is not a PICS answer: no PICS time may stand beside it.
        pics_at = PicsAt::Clear;
        UpdateState {
            state: UpdateStateValue::Stale,
            target_build: c
                .target_build_id
                .clone()
                .filter(|t| !t.is_empty() && t != "0"),
            pending: Some(UpdatePending {
                bytes_to_download: c.bytes_to_download,
                bytes_downloaded: c.bytes_downloaded,
                scheduled_auto_update: c.scheduled_auto_update,
            }),
            ..base
        }
    } else {
        let known = reusable_target(prior, prior_pics_at, obs, &branch, ttl_ms);
        let was_queried = wants_pics(obs) && known.is_none();
        let mut target = known.clone();
        let mut fail: Option<UpdateReason> = None;
        if known.is_some() {
            pics_at = prior_pics_at.map_or(PicsAt::Keep, PicsAt::Set);
        } else if was_queried {
            match &obs.pics {
                PicsInput::Answer { branches } => {
                    target = resolve_build(branches.as_ref(), &branch);
                    if target.is_none() {
                        fail = Some(UpdateReason::BranchUnresolved);
                    } else {
                        pics_at = PicsAt::Set(now);
                    }
                }
                PicsInput::Timeout => fail = Some(UpdateReason::PicsTimeout),
                // Asked about but not answered: the TS could only have got here by a failure.
                PicsInput::Failed | PicsInput::NotAsked => fail = Some(UpdateReason::PicsFailed),
            }
        }
        let pics_failed = matches!(
            fail,
            Some(UpdateReason::PicsTimeout | UpdateReason::PicsFailed)
        );

        if let Some(target) = target {
            let state = if target != c.buildid {
                UpdateStateValue::Stale
            } else {
                UpdateStateValue::Current
            };
            UpdateState {
                state,
                target_build: Some(target),
                ..base
            }
        } else if let (UpdateKind::Registered, Some(prior), true) = (obs.kind, prior, pics_failed) {
            if prior.installed_build == c.buildid {
                // Nothing changed locally: keep the last known state.
                UpdateState {
                    reason: fail,
                    checked_at: now,
                    ..prior.clone()
                }
            } else if prior.target_build.as_deref() == Some(c.buildid.as_str()) {
                // The ACF shows the known target was reached: the one failure case that may write
                // `current`, because the ACF, not PICS, proves it.
                UpdateState {
                    state: UpdateStateValue::Current,
                    target_build: prior.target_build.clone(),
                    ..base
                }
            } else {
                // The ACF moved to some other build: keep the state and target, fix the build.
                UpdateState {
                    pending: None,
                    installed_build: c.buildid.clone(),
                    reason: fail,
                    checked_at: now,
                    ..prior.clone()
                }
            }
        } else if pics_failed {
            // Last known state wins; never invent stale or current from a failure. A registered app
            // with a prior was settled above, so a prior here is a bridge app's.
            match prior {
                Some(prior) => UpdateState {
                    reason: fail,
                    checked_at: now,
                    ..prior.clone()
                },
                None => UpdateState {
                    state: UpdateStateValue::Unknown,
                    reason: fail,
                    ..base
                },
            }
        } else if obs.kind == UpdateKind::Registered {
            // Steam running (PICS not asked), or PICS answered and the branch was not readable: the ACF
            // alone says current.
            UpdateState {
                state: UpdateStateValue::Current,
                ..base
            }
        } else {
            UpdateState {
                state: UpdateStateValue::Unknown,
                reason: Some(UpdateReason::BranchUnresolved),
                ..base
            }
        }
    };

    if let (Some(estimate), Some(target)) = (
        prior.and_then(|p| p.estimate.as_ref()),
        next.target_build.as_ref(),
    ) {
        if estimate.target_build == *target {
            next.estimate = Some(estimate.clone());
        }
    }
    Decision {
        state: next,
        pics_at,
    }
}

/// The per-boot cache: the states, and when PICS last answered for each app.
#[derive(Debug, Default)]
pub struct UpdateCache {
    states: HashMap<String, UpdateState>,
    pics_at: HashMap<String, u64>,
}

impl UpdateCache {
    pub fn new() -> UpdateCache {
        UpdateCache::default()
    }

    pub fn get(&self, app_id: &str) -> Option<&UpdateState> {
        self.states.get(app_id)
    }

    pub fn pics_fetched_at(&self, app_id: &str) -> Option<u64> {
        self.pics_at.get(app_id).copied()
    }

    /// Every state held, by appId.
    pub fn states(&self) -> Vec<UpdateState> {
        let mut all: Vec<UpdateState> = self.states.values().cloned().collect();
        all.sort_by(|a, b| a.app_id.cmp(&b.app_id));
        all
    }

    /// Stores a decision. Returns whether the cache changed.
    fn set(&mut self, d: Decision) -> bool {
        let mut changed = false;
        let app_id = d.state.app_id.clone();
        match d.pics_at {
            PicsAt::Keep => {}
            PicsAt::Set(at) => changed |= self.pics_at.insert(app_id.clone(), at) != Some(at),
            PicsAt::Clear => changed |= self.pics_at.remove(&app_id).is_some(),
        }
        changed |= self.states.get(&app_id) != Some(&d.state);
        self.states.insert(app_id, d.state);
        changed
    }

    /// Drops the app's state and its PICS time. Returns whether there was anything.
    fn invalidate(&mut self, app_id: &str) -> bool {
        let had_state = self.states.remove(app_id).is_some();
        let had_at = self.pics_at.remove(app_id).is_some();
        had_state || had_at
    }

    /// Attaches an estimate to a state the cache holds; an app it does not hold is left alone. Returns
    /// whether the cache changed.
    fn set_estimate(&mut self, app_id: &str, estimate: UpdateEstimate) -> bool {
        match self.states.get_mut(app_id) {
            Some(state) if state.estimate.as_ref() != Some(&estimate) => {
                state.estimate = Some(estimate);
                true
            }
            _ => false,
        }
    }
}

/// What an update op reports: the owner's `rev` after it and the app's state (read-your-writes).
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateReply {
    pub rev: u64,
    pub app_id: String,
    /// `None` when the owner holds no state for the app.
    pub state: Option<UpdateState>,
}

impl Owner {
    /// Appends the frame that says the app's update state is now what the cache holds (or gone).
    fn push_update_change(&self, st: &crate::owner::State, app_id: &str) {
        let frame = MirrorFrame {
            rev: st.rev,
            updates: Some(vec![UpdateChange {
                app_id: app_id.to_string(),
                state: st.updates.get(app_id).cloned(),
            }]),
            ..MirrorFrame::default()
        };
        self.inner.mirror_push(st, frame);
    }

    /// Decides one app of a detection pass and stores the result (`steamlib_update_observe`).
    pub fn update_observe(&self, obs: &UpdateObservation) -> UpdateReply {
        let mut st = self.inner.lock();
        let decision = decide(
            st.updates.get(&obs.app_id),
            st.updates.pics_fetched_at(&obs.app_id),
            obs,
            STEAM_UPDATE_PICS_TTL_MS,
        );
        if st.updates.set(decision) {
            st.rev += 1;
            self.push_update_change(&st, &obs.app_id);
        }
        UpdateReply {
            rev: st.rev,
            app_id: obs.app_id.clone(),
            state: st.updates.get(&obs.app_id).cloned(),
        }
    }

    /// Whether the TS has to ask PICS about `obs`'s app in this pass. `obs.pics` is not read.
    pub fn update_needs_pics(&self, obs: &UpdateObservation) -> bool {
        let st = self.inner.lock();
        needs_pics(
            st.updates.get(&obs.app_id),
            st.updates.pics_fetched_at(&obs.app_id),
            obs,
            STEAM_UPDATE_PICS_TTL_MS,
        )
    }

    /// Forgets the app's state and PICS time (`steamlib_update_invalidate`).
    pub fn update_invalidate(&self, app_id: &str) -> UpdateReply {
        let mut st = self.inner.lock();
        if st.updates.invalidate(app_id) {
            st.rev += 1;
            self.push_update_change(&st, app_id);
        }
        UpdateReply {
            rev: st.rev,
            app_id: app_id.to_string(),
            state: None,
        }
    }

    /// Attaches an estimate to the app's state (`steamlib_update_set_estimate`). An app with no state is
    /// left without one: the owner never fabricates a state.
    pub fn update_set_estimate(&self, app_id: &str, estimate: UpdateEstimate) -> UpdateReply {
        let mut st = self.inner.lock();
        if st.updates.set_estimate(app_id, estimate) {
            st.rev += 1;
            self.push_update_change(&st, app_id);
        }
        UpdateReply {
            rev: st.rev,
            app_id: app_id.to_string(),
            state: st.updates.get(app_id).cloned(),
        }
    }

    /// The last state decided for the app.
    pub fn update_state(&self, app_id: &str) -> Option<UpdateState> {
        self.inner.lock().updates.get(app_id).cloned()
    }

    /// When PICS last answered for the app, if it has.
    pub fn update_pics_at(&self, app_id: &str) -> Option<u64> {
        self.inner.lock().updates.pics_fetched_at(app_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const T0: u64 = 1_795_953_600_000;
    const TTL: u64 = STEAM_UPDATE_PICS_TTL_MS;

    fn fields(buildid: &str) -> AcfUpdateFields {
        AcfUpdateFields {
            steamapps_dir: "steamapps".into(),
            buildid: buildid.into(),
            target_build_id: None,
            state_flags: 4,
            bytes_to_download: 0,
            bytes_downloaded: 0,
            bytes_to_stage: 0,
            scheduled_auto_update: 0,
            beta_key: None,
        }
    }

    fn obs(kind: UpdateKind, f: AcfUpdateFields, pics: PicsInput) -> UpdateObservation {
        UpdateObservation {
            app_id: "1000".into(),
            kind,
            candidate: Some(f),
            pics,
            steam_not_running: true,
            force: false,
            now_ms: T0,
        }
    }

    fn answer(branches: Value) -> PicsInput {
        PicsInput::Answer {
            branches: Some(branches),
        }
    }

    fn public(buildid: Value) -> PicsInput {
        answer(json!({ "public": { "buildid": buildid } }))
    }

    /// A state the cache could hold from an earlier pass.
    fn prior(
        kind: UpdateKind,
        state: UpdateStateValue,
        installed: &str,
        target: &str,
    ) -> UpdateState {
        UpdateState {
            app_id: "1000".into(),
            kind,
            state,
            installed_build: installed.into(),
            target_build: Some(target.into()),
            branch: "public".into(),
            reason: None,
            checked_at: T0 - 1_000,
            pending: None,
            estimate: None,
        }
    }

    fn decide_now(prior: Option<&UpdateState>, at: Option<u64>, o: &UpdateObservation) -> Decision {
        decide(prior, at, o, TTL)
    }

    #[test]
    fn the_ttl_is_ten_minutes() {
        assert_eq!(STEAM_UPDATE_PICS_TTL_MS, 600_000);
    }

    #[test]
    fn registered_with_an_update_pending_is_stale_from_the_acf_alone() {
        let mut f = fields("100");
        f.target_build_id = Some("200".into());
        f.bytes_to_download = 50;
        f.bytes_downloaded = 10;
        f.scheduled_auto_update = 7;
        // PICS would say something else; it is never read.
        let d = decide_now(
            None,
            None,
            &obs(UpdateKind::Registered, f, public(json!("999"))),
        );
        assert_eq!(d.state.state, UpdateStateValue::Stale);
        assert_eq!(d.state.target_build.as_deref(), Some("200"));
        assert_eq!(
            d.state.pending,
            Some(UpdatePending {
                bytes_to_download: 50,
                bytes_downloaded: 10,
                scheduled_auto_update: 7
            })
        );
        assert_eq!(
            d.pics_at,
            PicsAt::Clear,
            "the ACF's target is not a PICS answer, so no PICS time may stand beside it"
        );
    }

    #[test]
    fn a_pending_pass_between_two_answers_clears_the_pics_time_so_the_next_pass_asks_again() {
        let mut cache = UpdateCache::new();
        let first = decide_now(
            None,
            None,
            &obs(UpdateKind::Registered, fields("100"), public(json!("200"))),
        );
        assert_eq!(first.state.target_build.as_deref(), Some("200"));
        cache.set(first);
        assert_eq!(cache.pics_fetched_at("1000"), Some(T0));

        let mut f = fields("100");
        f.target_build_id = Some("300".into());
        let mut pending = obs(UpdateKind::Registered, f, PicsInput::NotAsked);
        pending.now_ms = T0 + 500;
        let d = decide(
            cache.get("1000"),
            cache.pics_fetched_at("1000"),
            &pending,
            TTL,
        );
        assert_eq!(d.state.target_build.as_deref(), Some("300"));
        assert!(cache.set(d));
        assert_eq!(
            cache.pics_fetched_at("1000"),
            None,
            "the stored target is the ACF's, so the PICS time goes"
        );

        let mut next = obs(UpdateKind::Registered, fields("100"), public(json!("200")));
        next.now_ms = T0 + 1_000;
        assert!(
            needs_pics(cache.get("1000"), cache.pics_fetched_at("1000"), &next, TTL),
            "inside the TTL, but the target held is not a PICS answer"
        );
        let d = decide(cache.get("1000"), cache.pics_fetched_at("1000"), &next, TTL);
        assert_eq!(d.state.state, UpdateStateValue::Stale);
        assert_eq!(
            d.state.target_build.as_deref(),
            Some("200"),
            "PICS's, not the ACF's 300"
        );
        assert_eq!(d.state.pending, None);
        assert_eq!(d.pics_at, PicsAt::Set(T0 + 1_000));
    }

    #[test]
    fn registered_pending_with_target_zero_is_stale_without_a_target() {
        let mut f = fields("100");
        f.state_flags = 6; // UpdateRequired
        f.target_build_id = Some("0".into());
        let d = decide_now(
            None,
            None,
            &obs(UpdateKind::Registered, f, PicsInput::NotAsked),
        );
        assert_eq!(d.state.state, UpdateStateValue::Stale);
        assert_eq!(d.state.target_build, None);
    }

    #[test]
    fn bridge_answer_is_stale_when_the_build_differs_and_current_when_it_does_not() {
        let stale = decide_now(
            None,
            None,
            &obs(UpdateKind::Bridge, fields("100"), public(json!("200"))),
        );
        assert_eq!(stale.state.state, UpdateStateValue::Stale);
        assert_eq!(stale.state.target_build.as_deref(), Some("200"));
        assert_eq!(stale.pics_at, PicsAt::Set(T0), "an answer is recorded");
        let current = decide_now(
            None,
            None,
            &obs(UpdateKind::Bridge, fields("100"), public(json!("100"))),
        );
        assert_eq!(current.state.state, UpdateStateValue::Current);
        assert_eq!(current.state.target_build.as_deref(), Some("100"));
    }

    #[test]
    fn the_branch_is_the_beta_key_else_public() {
        let mut f = fields("100");
        f.beta_key = Some("beta".into());
        let o = obs(
            UpdateKind::Bridge,
            f,
            answer(json!({ "public": { "buildid": "300" }, "beta": { "buildid": "400" } })),
        );
        let d = decide_now(None, None, &o);
        assert_eq!(d.state.branch, "beta");
        assert_eq!(d.state.target_build.as_deref(), Some("400"));
        let mut empty = fields("100");
        empty.beta_key = Some(String::new());
        assert_eq!(branch_of(&empty), "public");
    }

    #[test]
    fn an_unreadable_branch_is_unknown_never_stale() {
        let cases = [
            (
                "a gated branch",
                json!({ "public": { "buildid": "300", "pwdrequired": "1" } }),
            ),
            ("a build of 0", json!({ "public": { "buildid": "0" } })),
            (
                "a build that is not a number",
                json!({ "public": { "buildid": "abc" } }),
            ),
            (
                "a build with no digits to speak of",
                json!({ "public": { "buildid": "" } }),
            ),
            (
                "twenty-one digits",
                json!({ "public": { "buildid": "123456789012345678901" } }),
            ),
            ("no build", json!({ "public": {} })),
            ("no such branch", json!({ "beta": { "buildid": "300" } })),
        ];
        for (what, branches) in cases {
            let d = decide_now(
                None,
                None,
                &obs(UpdateKind::Bridge, fields("100"), answer(branches)),
            );
            assert_eq!(d.state.state, UpdateStateValue::Unknown, "{what}");
            assert_eq!(
                d.state.reason,
                Some(UpdateReason::BranchUnresolved),
                "{what}"
            );
            assert_eq!(d.pics_at, PicsAt::Keep, "{what}");
        }
        let none = decide_now(
            None,
            None,
            &obs(
                UpdateKind::Bridge,
                fields("100"),
                PicsInput::Answer { branches: None },
            ),
        );
        assert_eq!(none.state.reason, Some(UpdateReason::BranchUnresolved));
    }

    #[test]
    fn a_password_flag_of_zero_does_not_gate_and_a_numeric_build_reads() {
        for pwd in [json!("0"), json!(0), json!(false), json!(""), json!(null)] {
            let o = obs(
                UpdateKind::Bridge,
                fields("100"),
                answer(json!({ "public": { "buildid": "300", "pwdrequired": pwd } })),
            );
            assert_eq!(
                decide_now(None, None, &o).state.target_build.as_deref(),
                Some("300"),
                "{pwd}"
            );
        }
        let numeric = decide_now(
            None,
            None,
            &obs(UpdateKind::Bridge, fields("100"), public(json!(400))),
        );
        assert_eq!(numeric.state.target_build.as_deref(), Some("400"));
        let gated = obs(
            UpdateKind::Bridge,
            fields("100"),
            answer(json!({ "public": { "buildid": "300", "pwdrequired": 1 } })),
        );
        assert_eq!(
            decide_now(None, None, &gated).state.state,
            UpdateStateValue::Unknown
        );
    }

    #[test]
    fn a_fresh_answer_inside_the_ttl_is_reused_and_keeps_its_time() {
        let p = prior(UpdateKind::Bridge, UpdateStateValue::Stale, "100", "200");
        let mut o = obs(UpdateKind::Bridge, fields("100"), PicsInput::NotAsked);
        o.now_ms = T0 + TTL - 1;
        assert!(!needs_pics(Some(&p), Some(T0), &o, TTL));
        let d = decide_now(Some(&p), Some(T0), &o);
        assert_eq!(d.state.target_build.as_deref(), Some("200"));
        assert_eq!(d.state.checked_at, T0 + TTL - 1);
        assert_eq!(
            d.pics_at,
            PicsAt::Set(T0),
            "the answer's own time, not this pass's"
        );
    }

    #[test]
    fn an_answer_at_the_ttl_is_asked_again() {
        let p = prior(UpdateKind::Bridge, UpdateStateValue::Stale, "100", "200");
        let mut o = obs(UpdateKind::Bridge, fields("100"), public(json!("999")));
        o.now_ms = T0 + TTL;
        assert!(needs_pics(Some(&p), Some(T0), &o, TTL));
        let d = decide_now(Some(&p), Some(T0), &o);
        assert_eq!(d.state.target_build.as_deref(), Some("999"));
        assert_eq!(d.pics_at, PicsAt::Set(T0 + TTL));
    }

    #[test]
    fn force_bypasses_the_ttl() {
        let p = prior(UpdateKind::Bridge, UpdateStateValue::Stale, "100", "200");
        let mut o = obs(UpdateKind::Bridge, fields("100"), public(json!("300")));
        o.now_ms = T0 + 1;
        o.force = true;
        assert!(needs_pics(Some(&p), Some(T0), &o, TTL));
        assert_eq!(
            decide_now(Some(&p), Some(T0), &o)
                .state
                .target_build
                .as_deref(),
            Some("300")
        );
    }

    #[test]
    fn a_changed_branch_or_kind_or_no_recorded_time_is_not_reused() {
        let p = prior(UpdateKind::Bridge, UpdateStateValue::Stale, "100", "200");
        let mut other_branch = fields("100");
        other_branch.beta_key = Some("beta".into());
        let o = obs(UpdateKind::Bridge, other_branch, PicsInput::NotAsked);
        assert!(needs_pics(Some(&p), Some(T0), &o, TTL), "branch changed");
        let o = obs(UpdateKind::Registered, fields("100"), PicsInput::NotAsked);
        assert!(needs_pics(Some(&p), Some(T0), &o, TTL), "kind changed");
        let o = obs(UpdateKind::Bridge, fields("100"), PicsInput::NotAsked);
        assert!(
            needs_pics(Some(&p), None, &o, TTL),
            "no recorded answer time"
        );
        let mut no_target = p.clone();
        no_target.target_build = None;
        assert!(
            needs_pics(Some(&no_target), Some(T0), &o, TTL),
            "nothing to reuse"
        );
    }

    #[test]
    fn a_pics_timeout_or_failure_keeps_a_bridge_apps_prior_state_with_the_reason() {
        let p = prior(UpdateKind::Bridge, UpdateStateValue::Stale, "100", "200");
        for (input, reason) in [
            (PicsInput::Timeout, UpdateReason::PicsTimeout),
            (PicsInput::Failed, UpdateReason::PicsFailed),
        ] {
            let mut o = obs(UpdateKind::Bridge, fields("100"), input);
            o.force = true;
            let d = decide_now(Some(&p), Some(T0 - 5), &o);
            assert_eq!(d.state.state, UpdateStateValue::Stale);
            assert_eq!(d.state.target_build.as_deref(), Some("200"));
            assert_eq!(d.state.reason, Some(reason));
            assert_eq!(d.state.checked_at, T0);
            assert_eq!(d.pics_at, PicsAt::Keep);
        }
    }

    #[test]
    fn a_pics_failure_with_no_prior_is_unknown_with_the_reason() {
        for (input, reason) in [
            (PicsInput::Timeout, UpdateReason::PicsTimeout),
            (PicsInput::Failed, UpdateReason::PicsFailed),
            // Asked about and not answered: only a failure can leave the TS here.
            (PicsInput::NotAsked, UpdateReason::PicsFailed),
        ] {
            let d = decide_now(None, None, &obs(UpdateKind::Bridge, fields("100"), input));
            assert_eq!(d.state.state, UpdateStateValue::Unknown);
            assert_eq!(d.state.reason, Some(reason));
            assert_eq!(d.state.target_build, None);
        }
    }

    #[test]
    fn registered_failure_with_an_unchanged_build_keeps_the_prior_state_and_its_pending() {
        let mut p = prior(
            UpdateKind::Registered,
            UpdateStateValue::Stale,
            "100",
            "200",
        );
        p.pending = Some(UpdatePending {
            bytes_to_download: 5,
            bytes_downloaded: 1,
            scheduled_auto_update: 2,
        });
        let mut o = obs(UpdateKind::Registered, fields("100"), PicsInput::Failed);
        o.force = true;
        let d = decide_now(Some(&p), Some(T0 - 5), &o);
        assert_eq!(d.state.state, UpdateStateValue::Stale);
        assert_eq!(d.state.pending, p.pending, "the prior is kept whole");
        assert_eq!(d.state.reason, Some(UpdateReason::PicsFailed));
    }

    #[test]
    fn registered_failure_where_the_acf_reached_the_known_target_is_current() {
        let p = prior(
            UpdateKind::Registered,
            UpdateStateValue::Stale,
            "100",
            "200",
        );
        let mut o = obs(UpdateKind::Registered, fields("200"), PicsInput::Failed);
        o.force = true;
        let d = decide_now(Some(&p), Some(T0 - 5), &o);
        assert_eq!(d.state.state, UpdateStateValue::Current);
        assert_eq!(d.state.installed_build, "200");
        assert_eq!(d.state.target_build.as_deref(), Some("200"));
        assert_eq!(
            d.state.reason, None,
            "the ACF proves it, so there is no failure to report"
        );
    }

    #[test]
    fn registered_failure_where_the_acf_moved_elsewhere_keeps_the_state_and_fixes_the_build() {
        let mut p = prior(
            UpdateKind::Registered,
            UpdateStateValue::Stale,
            "100",
            "200",
        );
        p.pending = Some(UpdatePending {
            bytes_to_download: 5,
            bytes_downloaded: 1,
            scheduled_auto_update: 2,
        });
        let mut o = obs(UpdateKind::Registered, fields("150"), PicsInput::Timeout);
        o.force = true;
        let d = decide_now(Some(&p), Some(T0 - 5), &o);
        assert_eq!(d.state.state, UpdateStateValue::Stale);
        assert_eq!(d.state.target_build.as_deref(), Some("200"));
        assert_eq!(d.state.installed_build, "150");
        assert_eq!(d.state.pending, None, "a stale counter is dropped");
        assert_eq!(d.state.reason, Some(UpdateReason::PicsTimeout));
    }

    #[test]
    fn registered_with_steam_running_or_an_unresolved_branch_is_current_from_the_acf() {
        let mut running = obs(UpdateKind::Registered, fields("100"), PicsInput::NotAsked);
        running.steam_not_running = false;
        assert!(
            !needs_pics(None, None, &running, TTL),
            "PICS is not asked while Steam runs"
        );
        let d = decide_now(None, None, &running);
        assert_eq!(d.state.state, UpdateStateValue::Current);
        assert_eq!(d.state.target_build, None);
        assert_eq!(d.state.reason, None);

        let unresolved = decide_now(
            None,
            None,
            &obs(UpdateKind::Registered, fields("100"), answer(json!({}))),
        );
        assert_eq!(
            unresolved.state.state,
            UpdateStateValue::Current,
            "PICS answered and the branch was not readable: the ACF alone says so"
        );
        assert_eq!(unresolved.state.reason, None);
    }

    #[test]
    fn registered_with_no_prior_and_a_failed_pics_read_is_unknown_with_the_reason() {
        for (input, reason) in [
            (PicsInput::Failed, UpdateReason::PicsFailed),
            (PicsInput::Timeout, UpdateReason::PicsTimeout),
        ] {
            let d = decide_now(
                None,
                None,
                &obs(UpdateKind::Registered, fields("100"), input),
            );
            assert_eq!(
                d.state.state,
                UpdateStateValue::Unknown,
                "a failed read never makes it current: {reason:?}"
            );
            assert_eq!(d.state.reason, Some(reason));
            assert_eq!(d.state.target_build, None);
            assert_eq!(d.pics_at, PicsAt::Keep);
        }
    }

    #[test]
    fn the_estimate_is_carried_only_to_the_target_it_was_computed_for() {
        let estimate = UpdateEstimate {
            target_build: "200".into(),
            download_bytes: 1,
            peak_bytes: 2,
            old_manifest_available: true,
            computed_at: T0,
        };
        let mut p = prior(UpdateKind::Bridge, UpdateStateValue::Stale, "100", "200");
        p.estimate = Some(estimate.clone());
        let mut same = obs(UpdateKind::Bridge, fields("100"), public(json!("200")));
        same.force = true;
        assert_eq!(
            decide_now(Some(&p), Some(T0 - 5), &same).state.estimate,
            Some(estimate)
        );
        let mut moved = obs(UpdateKind::Bridge, fields("100"), public(json!("300")));
        moved.force = true;
        assert_eq!(
            decide_now(Some(&p), Some(T0 - 5), &moved).state.estimate,
            None
        );
    }

    #[test]
    fn the_cache_only_ever_holds_what_decide_gave_it() {
        let mut cache = UpdateCache::new();
        let d = decide_now(
            None,
            None,
            &obs(UpdateKind::Bridge, fields("100"), public(json!("200"))),
        );
        assert!(cache.set(d.clone()));
        assert!(
            !cache.set(d),
            "storing the same decision again changes nothing"
        );
        assert_eq!(cache.pics_fetched_at("1000"), Some(T0));
        // A decision with no PICS time leaves the recorded one.
        let kept = Decision {
            state: prior(UpdateKind::Bridge, UpdateStateValue::Stale, "100", "200"),
            pics_at: PicsAt::Keep,
        };
        cache.set(kept);
        assert_eq!(cache.pics_fetched_at("1000"), Some(T0));
        let estimate = UpdateEstimate {
            target_build: "200".into(),
            download_bytes: 1,
            peak_bytes: 2,
            old_manifest_available: false,
            computed_at: T0,
        };
        assert!(
            !cache.set_estimate("2000", estimate.clone()),
            "no state, no estimate"
        );
        assert!(cache.get("2000").is_none());
        assert!(cache.set_estimate("1000", estimate));
        assert!(cache.invalidate("1000"));
        assert!(cache.get("1000").is_none() && cache.pics_fetched_at("1000").is_none());
        assert!(!cache.invalidate("1000"));
    }

    fn unreadable_obs() -> UpdateObservation {
        UpdateObservation {
            candidate: None,
            ..obs(UpdateKind::Bridge, fields("100"), PicsInput::NotAsked)
        }
    }

    #[test]
    fn an_unreadable_acf_with_no_prior_is_unknown_and_never_asks_pics() {
        let o = unreadable_obs();
        let d = decide_now(None, None, &o);
        assert_eq!(
            d.state,
            UpdateState {
                app_id: "1000".into(),
                kind: UpdateKind::Bridge,
                state: UpdateStateValue::Unknown,
                installed_build: String::new(),
                target_build: None,
                branch: "public".into(),
                reason: Some(UpdateReason::AcfUnreadable),
                checked_at: T0,
                pending: None,
                estimate: None,
            }
        );
        assert_eq!(d.pics_at, PicsAt::Clear);
        assert!(!needs_pics(None, None, &o, TTL), "not forced");
        let forced = UpdateObservation { force: true, ..o };
        assert!(!needs_pics(None, None, &forced, TTL), "forced");
    }

    #[test]
    fn an_unreadable_acf_keeps_the_priors_build_and_branch_and_drops_its_target_and_pics_time() {
        let mut p = prior(UpdateKind::Bridge, UpdateStateValue::Stale, "100", "200");
        p.branch = "beta".into();
        p.estimate = Some(UpdateEstimate {
            target_build: "200".into(),
            download_bytes: 1,
            peak_bytes: 2,
            old_manifest_available: true,
            computed_at: T0 - 5,
        });
        let o = unreadable_obs();
        let d = decide_now(Some(&p), Some(T0 - 5), &o);
        assert_eq!(d.state.state, UpdateStateValue::Unknown);
        assert_eq!(d.state.reason, Some(UpdateReason::AcfUnreadable));
        assert_eq!(d.state.installed_build, "100");
        assert_eq!(d.state.branch, "beta");
        assert_eq!(d.state.target_build, None);
        assert_eq!(
            d.state.estimate, None,
            "no target, so nothing to carry it to"
        );
        assert_eq!(d.state.checked_at, T0);

        let mut cache = UpdateCache::new();
        cache.set(Decision {
            state: p,
            pics_at: PicsAt::Set(T0 - 5),
        });
        assert!(cache.set(d));
        assert_eq!(cache.pics_fetched_at("1000"), None);
    }

    #[test]
    fn clearing_a_pics_time_that_is_not_there_with_the_same_state_changes_nothing() {
        let mut cache = UpdateCache::new();
        let d = decide_now(None, None, &unreadable_obs());
        assert!(cache.set(d.clone()));
        assert!(
            !cache.set(d),
            "no time to remove and an identical state: no rev bump"
        );
    }

    #[test]
    fn the_state_serialises_to_the_ts_shape() {
        let mut s = prior(UpdateKind::Bridge, UpdateStateValue::Stale, "100", "200");
        s.reason = Some(UpdateReason::PicsTimeout);
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            json!({
                "appId": "1000", "kind": "bridge", "state": "stale", "installedBuild": "100",
                "targetBuild": "200", "branch": "public", "reason": "pics-timeout",
                "checkedAt": T0 - 1_000
            })
        );
        s.target_build = None;
        s.reason = None;
        assert!(serde_json::to_value(&s)
            .unwrap()
            .get("targetBuild")
            .is_none());
    }
}
