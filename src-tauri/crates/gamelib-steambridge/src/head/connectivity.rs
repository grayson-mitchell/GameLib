//! G25: a fresh, bounded "is this machine offline right now?" check for the Play (`connectivityNow.ts`, 97-08), ported
//! dark (D-13) and held to its TypeScript unit test case for case (the `#[cfg(test)]` module below: one test per `it`).
//!
//! The online monitor's own status is not enough: it only leaves `online` through the renderer's connectivity listener,
//! fed by the webview's DOM `offline` event, so Wi-Fi switched off just before a Play can still read `online`. This
//! check asks the OS instead.
//!
//! CR-01: only a definite monitor `offline` short-circuits. `Unknown` (every boot until the first probe answers, and
//! after each recheck) falls through to the OS check, so a Play is never refused while the machine is online. A DNS
//! lookup that does not settle within the cap is reported as NOT offline (unknown): a slow resolver must never cause a
//! refusal, and neither does any internal error. WR-01: `dns-failed` needs EVERY probe host to fail; one resolving host
//! means online.
//!
//! The wait is bounded by [`FRESH_DNS_CAP_MS`], holds a [`Shutdown`] registrant only while it waits, and ends at once as
//! "not offline" when the shutdown token is cancelled (T-97-19: a quit never waits on a resolver). An abandoned lookup
//! holds no registrant; it ends when the OS resolver gives up (IN-01), and runs at a Play, never at boot.
//!
//! IN-02: VPN `utun`, `bridge100`, `vnic`/`vmnet` and `fd00::/8` ULA addresses count as routable, so on such machines the
//! decision falls to DNS and a hanging resolver reads as `dns-timeout`, a deliberate fail-open.

use std::future::Future;
use std::pin::pin;
use std::task::Poll;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::{self, Shutdown};

use super::ports::ConnectivityPort;

/// The DNS wait's cap (`FRESH_DNS_CAP_MS`): a lookup that has not settled by then is "unknown", never "offline".
pub const FRESH_DNS_CAP_MS: u64 = 1500;

/// The hosts probed, in order (`defaultDeps.hosts`).
pub const PROBE_HOSTS: [&str; 2] = ["github.com", "gog.com"];

/// The name the wait holds on the shutdown registry.
const HOLDER: &str = "steambridge-connectivity";

/// The online monitor's three-state status (`ConnectivityStatus`, with `check-online` read as [`Unknown`]).
///
/// [`Unknown`]: MonitorStatus::Unknown
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorStatus {
    Online,
    Offline,
    /// Not yet probed, or just re-checking: not a reason to refuse anything.
    Unknown,
}

/// Where a fresh answer came from (`FreshConnectivity.source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectivitySource {
    /// The monitor said offline.
    Monitor,
    /// No interface has a routable address.
    NoInterface,
    /// Every probe host failed to resolve.
    DnsFailed,
    /// One probe host resolved.
    DnsOk,
    /// No lookup settled within the cap.
    DnsTimeout,
    /// Something inside the check failed; the answer is "not offline".
    Error,
}

impl ConnectivitySource {
    /// The wire word the log line and the recheck hook carry.
    pub fn as_str(self) -> &'static str {
        match self {
            ConnectivitySource::Monitor => "monitor",
            ConnectivitySource::NoInterface => "no-interface",
            ConnectivitySource::DnsFailed => "dns-failed",
            ConnectivitySource::DnsOk => "dns-ok",
            ConnectivitySource::DnsTimeout => "dns-timeout",
            ConnectivitySource::Error => "error",
        }
    }
}

/// What a fresh check found (`FreshConnectivity`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshConnectivity {
    pub offline: bool,
    pub source: ConnectivitySource,
    /// The lookup's failure code or text for `dns-failed`, the reason for `error`.
    pub detail: Option<String>,
    pub elapsed_ms: u64,
}

/// An interface address family, as `os.networkInterfaces` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IfaceFamily {
    V4,
    V6,
    /// A family the TypeScript did not route on (it answered "not routable" for it).
    Other,
    /// An interface this host could not describe (a platform without `getifaddrs`): counted routable when it is not
    /// internal, so DNS decides and the check fails open.
    Undescribed,
}

impl IfaceFamily {
    /// `family: 'IPv4' | 'IPv6'`; any other word is [`IfaceFamily::Other`].
    pub fn from_word(word: &str) -> IfaceFamily {
        match word {
            "IPv4" => IfaceFamily::V4,
            "IPv6" => IfaceFamily::V6,
            _ => IfaceFamily::Other,
        }
    }

    /// `family: 4 | 6` (older Node spelled it as a number); any other number is [`IfaceFamily::Other`].
    pub fn from_number(number: u8) -> IfaceFamily {
        match number {
            4 => IfaceFamily::V4,
            6 => IfaceFamily::V6,
            _ => IfaceFamily::Other,
        }
    }
}

/// One interface address (`os.NetworkInterfaceInfo`, the members the check reads).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfaceInfo {
    pub address: String,
    pub internal: bool,
    pub family: IfaceFamily,
}

/// `fe80::/10` is `fe80` to `febf`: `fe` then `8`, `9`, `a` or `b`, one more hex digit and a colon.
fn is_link_local_v6(address: &str) -> bool {
    let b = address.as_bytes();
    b.len() >= 5
        && b[0] == b'f'
        && b[1] == b'e'
        && matches!(b[2], b'8'..=b'b')
        && b[3].is_ascii_hexdigit()
        && b[4] == b':'
}

/// `hasRoutableAddress`: whether any interface carries an address that could reach beyond the machine. Internal
/// (loopback) interfaces, IPv4 link-local (`169.254/16`), IPv6 loopback and IPv6 link-local do not count.
pub fn has_routable_address(ifaces: &[IfaceInfo]) -> bool {
    ifaces.iter().any(|info| {
        if info.internal {
            return false;
        }
        let address = info.address.to_lowercase();
        match info.family {
            IfaceFamily::V4 => !address.starts_with("169.254."),
            IfaceFamily::V6 => address != "::1" && !is_link_local_v6(&address),
            IfaceFamily::Undescribed => true,
            IfaceFamily::Other => false,
        }
    })
}

/// How the probe lookups ended.
enum Settled {
    /// One host resolved.
    Ok,
    /// Every host failed: each one's error, in host order.
    Failed(Vec<Option<String>>),
}

/// How the wait ended.
enum Raced {
    Lookups(Settled),
    Timeout,
    Shutdown,
}

/// Polls every host's lookup together: the first success settles at once, and all failing settles with every error.
async fn wait_for_lookups(port: &dyn ConnectivityPort, hosts: &[String]) -> Settled {
    let mut slots: Vec<Option<BoxFuture<Result<(), String>>>> =
        hosts.iter().map(|host| Some(port.lookup(host))).collect();
    let mut errors: Vec<Option<String>> = vec![None; slots.len()];
    std::future::poll_fn(|cx| {
        let mut waiting = false;
        for (index, slot) in slots.iter_mut().enumerate() {
            let Some(lookup) = slot.as_mut() else {
                continue;
            };
            match lookup.as_mut().poll(cx) {
                Poll::Ready(Ok(())) => return Poll::Ready(Settled::Ok),
                Poll::Ready(Err(error)) => {
                    errors[index] = Some(error);
                    *slot = None;
                }
                Poll::Pending => waiting = true,
            }
        }
        if waiting {
            Poll::Pending
        } else {
            Poll::Ready(Settled::Failed(std::mem::take(&mut errors)))
        }
    })
    .await
}

/// The lookups, raced against the cap and the shutdown token. The lookups win a tie, then the token, then the cap.
async fn race(port: &dyn ConnectivityPort, hosts: &[String], shutdown: &Shutdown) -> Raced {
    let token = shutdown.token();
    let mut lookups = pin!(wait_for_lookups(port, hosts));
    let mut cap = pin!(tokio::time::sleep(port.timeout()));
    let mut cancelled = pin!(token.cancelled());
    std::future::poll_fn(|cx| {
        if let Poll::Ready(settled) = lookups.as_mut().poll(cx) {
            return Poll::Ready(Raced::Lookups(settled));
        }
        if cancelled.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Raced::Shutdown);
        }
        if cap.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Raced::Timeout);
        }
        Poll::Pending
    })
    .await
}

/// What the check decided, before the elapsed time and the log line.
struct Decision {
    offline: bool,
    source: ConnectivitySource,
    detail: Option<String>,
}

impl Decision {
    fn online(source: ConnectivitySource) -> Decision {
        Decision {
            offline: false,
            source,
            detail: None,
        }
    }

    fn offline(source: ConnectivitySource, detail: Option<String>) -> Decision {
        Decision {
            offline: true,
            source,
            detail,
        }
    }

    /// An internal failure: not offline, and says why.
    fn error(detail: impl Into<String>) -> Decision {
        Decision {
            offline: false,
            source: ConnectivitySource::Error,
            detail: Some(detail.into()),
        }
    }
}

async fn decide(port: &dyn ConnectivityPort, reason: &str, shutdown: &Shutdown) -> Decision {
    let status = port.status();
    // The recheck hook fires only when the monitor said online: a monitor already doubting itself needs no prod (WR-03:
    // a hook that fails is logged and never changes the answer).
    let notify_fresh_offline = |source: ConnectivitySource| {
        if status != MonitorStatus::Online {
            return;
        }
        if let Err(error) = port.on_fresh_offline(reason, source.as_str()) {
            port.warn(&format!("Connectivity: fresh-offline hook failed: {error}"));
        }
    };
    if status == MonitorStatus::Offline {
        return Decision::offline(ConnectivitySource::Monitor, None);
    }
    let interfaces = match port.interfaces() {
        Ok(interfaces) => interfaces,
        Err(error) => return Decision::error(error),
    };
    if !has_routable_address(&interfaces) {
        notify_fresh_offline(ConnectivitySource::NoInterface);
        return Decision::offline(ConnectivitySource::NoInterface, None);
    }
    let hosts = port.hosts();
    if hosts.is_empty() {
        // Fail open: with nothing to probe we cannot prove offline (IN-02).
        return Decision::error("no DNS probe hosts configured");
    }
    if shutdown.token().is_cancelled() {
        return Decision::error("shutdown");
    }
    let raced = {
        // Held only while waiting: a quit waits for this and for nothing else here, and the cap bounds it.
        let _holder = shutdown.register(HOLDER);
        race(port, &hosts, shutdown).await
    };
    match raced {
        Raced::Lookups(Settled::Ok) => Decision::online(ConnectivitySource::DnsOk),
        Raced::Lookups(Settled::Failed(errors)) => {
            notify_fresh_offline(ConnectivitySource::DnsFailed);
            Decision::offline(
                ConnectivitySource::DnsFailed,
                errors.into_iter().flatten().next(),
            )
        }
        Raced::Timeout => Decision::online(ConnectivitySource::DnsTimeout),
        Raced::Shutdown => Decision::error("shutdown"),
    }
}

/// `checkConnectivityNow` over the process-wide shutdown registry: one fresh check at a Play, logged as one line.
/// `reason` names what asked (`launch <appId>`). Never fails: any internal error is "not offline".
pub async fn check_now(port: &dyn ConnectivityPort, reason: &str) -> FreshConnectivity {
    check_with_shutdown(port, reason, shutdown::global()).await
}

/// [`check_now`] over a given shutdown registry (a test's own, whose token it may cancel).
pub async fn check_with_shutdown(
    port: &dyn ConnectivityPort,
    reason: &str,
    shutdown: &Shutdown,
) -> FreshConnectivity {
    let started = tokio::time::Instant::now();
    let Decision {
        offline,
        source,
        detail,
    } = decide(port, reason, shutdown).await;
    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let suffix = match detail.as_deref() {
        Some(detail) if !detail.is_empty() => format!(" ({detail})"),
        _ => String::new(),
    };
    port.info(&format!(
        "Connectivity: fresh check ({reason}) -> {} via {}{suffix} in {elapsed_ms}ms",
        if offline { "offline" } else { "online" },
        source.as_str()
    ));
    FreshConnectivity {
        offline,
        source,
        detail,
        elapsed_ms,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;

    /// What a scripted lookup does.
    #[derive(Clone)]
    enum Reply {
        Resolves,
        Fails(String),
        Never,
        /// Drains the shutdown registry when first polled, and never settles: shows what the wait holds, then cancels.
        DrainsThenNever(Shutdown, Arc<Mutex<Vec<&'static str>>>),
    }

    /// The scripted port: each dependency of `connectivityNow.test.ts`'s `makeDeps`, with the same defaults.
    struct Fake {
        status: MonitorStatus,
        interfaces: Result<Vec<IfaceInfo>, String>,
        hosts: Vec<String>,
        replies: HashMap<String, Reply>,
        hook: Result<(), String>,
        timeout: Duration,
        looked_up: Mutex<Vec<String>>,
        hooked: Mutex<Vec<(String, String)>>,
        infos: Mutex<Vec<String>>,
        warns: Mutex<Vec<String>>,
    }

    fn lan() -> Vec<IfaceInfo> {
        vec![IfaceInfo {
            address: "192.168.1.20".into(),
            internal: false,
            family: IfaceFamily::V4,
        }]
    }

    fn loopback() -> Vec<IfaceInfo> {
        vec![IfaceInfo {
            address: "127.0.0.1".into(),
            internal: true,
            family: IfaceFamily::V4,
        }]
    }

    impl Fake {
        fn new() -> Fake {
            Fake {
                status: MonitorStatus::Online,
                interfaces: Ok(lan()),
                hosts: vec!["a.test".into(), "b.test".into()],
                replies: HashMap::new(),
                hook: Ok(()),
                timeout: Duration::from_millis(FRESH_DNS_CAP_MS),
                looked_up: Mutex::new(Vec::new()),
                hooked: Mutex::new(Vec::new()),
                infos: Mutex::new(Vec::new()),
                warns: Mutex::new(Vec::new()),
            }
        }

        fn with_reply(mut self, host: &str, reply: Reply) -> Fake {
            self.replies.insert(host.to_string(), reply);
            self
        }

        /// Every host answers `reply`.
        fn all(mut self, reply: Reply) -> Fake {
            for host in &self.hosts {
                self.replies.insert(host.clone(), reply.clone());
            }
            self
        }

        fn looked_up(&self) -> Vec<String> {
            self.looked_up.lock().unwrap().clone()
        }

        fn hooked(&self) -> Vec<(String, String)> {
            self.hooked.lock().unwrap().clone()
        }
    }

    impl ConnectivityPort for Fake {
        fn status(&self) -> MonitorStatus {
            self.status
        }

        fn interfaces(&self) -> Result<Vec<IfaceInfo>, String> {
            self.interfaces.clone()
        }

        fn lookup(&self, host: &str) -> BoxFuture<Result<(), String>> {
            self.looked_up.lock().unwrap().push(host.to_string());
            let reply = self.replies.get(host).cloned().unwrap_or(Reply::Resolves);
            Box::pin(async move {
                match reply {
                    Reply::Resolves => Ok(()),
                    Reply::Fails(code) => Err(code),
                    Reply::Never => std::future::pending().await,
                    Reply::DrainsThenNever(shutdown, seen) => {
                        *seen.lock().unwrap() = shutdown.drain(Duration::ZERO);
                        std::future::pending().await
                    }
                }
            })
        }

        fn on_fresh_offline(&self, reason: &str, source: &str) -> Result<(), String> {
            self.hooked
                .lock()
                .unwrap()
                .push((reason.to_string(), source.to_string()));
            self.hook.clone()
        }

        fn hosts(&self) -> Vec<String> {
            self.hosts.clone()
        }

        fn timeout(&self) -> Duration {
            self.timeout
        }

        fn info(&self, line: &str) {
            self.infos.lock().unwrap().push(line.to_string());
        }

        fn warn(&self, line: &str) {
            self.warns.lock().unwrap().push(line.to_string());
        }
    }

    fn enotfound() -> Reply {
        Reply::Fails("ENOTFOUND".into())
    }

    async fn check(fake: &Fake) -> FreshConnectivity {
        check_with_shutdown(fake, "launch", &Shutdown::new()).await
    }

    fn iface(address: &str, family: IfaceFamily) -> IfaceInfo {
        IfaceInfo {
            address: address.into(),
            internal: false,
            family,
        }
    }

    // ---- default sources ----

    /// `reads the injected monitor for status and hands a fresh offline back to its recheck`
    #[tokio::test(start_paused = true)]
    async fn reads_the_injected_monitor_for_status_and_hands_a_fresh_offline_back_to_its_recheck() {
        let mut fake = Fake::new();
        fake.hosts = vec!["a.test".into()];
        fake.interfaces = Ok(loopback());
        check(&fake).await;
        assert_eq!(
            fake.hooked(),
            [("launch".to_string(), "no-interface".to_string())]
        );
    }

    /// `a definite monitor offline short-circuits without a recheck`
    #[tokio::test(start_paused = true)]
    async fn a_definite_monitor_offline_short_circuits_without_a_recheck() {
        let mut fake = Fake::new();
        fake.status = MonitorStatus::Offline;
        let result = check(&fake).await;
        assert!(result.offline);
        assert_eq!(result.source, ConnectivitySource::Monitor);
        assert!(fake.hooked().is_empty());
    }

    // ---- hasRoutableAddress ----

    /// `G25: loopback only is not routable`
    #[test]
    fn g25_loopback_only_is_not_routable() {
        assert!(!has_routable_address(&loopback()));
        // The IPv6 loopback, internal or spelled out, is not routable either.
        assert!(!has_routable_address(&[iface("::1", IfaceFamily::V6)]));
    }

    /// `G25: link-local only is not routable`
    #[test]
    fn g25_link_local_only_is_not_routable() {
        assert!(!has_routable_address(&[
            iface("fe80::1", IfaceFamily::V6),
            iface("fe80::2", IfaceFamily::V6),
            iface("169.254.3.4", IfaceFamily::V4),
        ]));
        // fe80::/10 runs to febf.
        for address in ["fe80::1", "fe9a::1", "fea0::1", "febf::1", "FE80::1"] {
            assert!(
                !has_routable_address(&[iface(address, IfaceFamily::V6)]),
                "{address}"
            );
        }
        assert!(has_routable_address(&[iface("fec0::1", IfaceFamily::V6)]));
    }

    /// `G25: %s is routable` (IPv4 string, global IPv6, numeric 4, numeric 6), plus the ULA and a VPN utun address
    /// IN-02 names.
    #[test]
    fn g25_these_shapes_are_routable() {
        for (name, info) in [
            (
                "IPv4 string",
                iface("192.168.1.20", IfaceFamily::from_word("IPv4")),
            ),
            (
                "global IPv6",
                iface("2001:db8::1", IfaceFamily::from_word("IPv6")),
            ),
            ("numeric 4", iface("10.0.0.2", IfaceFamily::from_number(4))),
            (
                "numeric 6",
                iface("2001:db8::2", IfaceFamily::from_number(6)),
            ),
            ("a ULA", iface("fd00::1", IfaceFamily::V6)),
            ("a utun address", iface("100.64.0.2", IfaceFamily::V4)),
            (
                "an undescribed interface",
                iface("", IfaceFamily::Undescribed),
            ),
        ] {
            assert!(has_routable_address(&[info]), "{name}");
        }
        assert!(!has_routable_address(&[iface(
            "1.2.3.4",
            IfaceFamily::from_word("AF_PACKET")
        )]));
        assert!(!has_routable_address(&[iface(
            "1.2.3.4",
            IfaceFamily::from_number(5)
        )]));
        assert!(!has_routable_address(&[IfaceInfo {
            address: String::new(),
            internal: true,
            family: IfaceFamily::Undescribed,
        }]));
        assert!(!has_routable_address(&[]));
    }

    // ---- checkConnectivityNow ----

    /// `IN-02: an empty host list fails open, no hook fired`
    #[tokio::test(start_paused = true)]
    async fn in02_an_empty_host_list_fails_open_no_hook_fired() {
        let mut fake = Fake::new();
        fake.hosts = Vec::new();
        let result = check(&fake).await;
        assert!(!result.offline);
        assert_eq!(result.source, ConnectivitySource::Error);
        assert!(result.detail.unwrap().contains("no DNS probe hosts"));
        assert!(fake.looked_up().is_empty());
        assert!(fake.hooked().is_empty());
    }

    /// `G25: monitor offline -> offline, no lookup, no recheck`
    #[tokio::test(start_paused = true)]
    async fn g25_monitor_offline_is_offline_with_no_lookup_and_no_recheck() {
        let mut fake = Fake::new();
        fake.status = MonitorStatus::Offline;
        let result = check(&fake).await;
        assert!(result.offline);
        assert_eq!(result.source, ConnectivitySource::Monitor);
        assert!(fake.looked_up().is_empty());
        assert!(fake.hooked().is_empty());
    }

    /// `G25: no routable address -> offline without a lookup, recheck once`
    #[tokio::test(start_paused = true)]
    async fn g25_no_routable_address_is_offline_without_a_lookup_and_rechecks_once() {
        let mut fake = Fake::new();
        fake.interfaces = Ok(loopback());
        let result = check(&fake).await;
        assert!(result.offline);
        assert_eq!(result.source, ConnectivitySource::NoInterface);
        assert!(fake.looked_up().is_empty());
        assert_eq!(
            fake.hooked(),
            [("launch".to_string(), "no-interface".to_string())]
        );
    }

    /// `G25: failed lookup -> offline dns-failed with the code, recheck once`
    #[tokio::test(start_paused = true)]
    async fn g25_a_failed_lookup_is_offline_dns_failed_with_the_code_and_rechecks_once() {
        let fake = Fake::new().all(enotfound());
        let result = check(&fake).await;
        assert!(result.offline);
        assert_eq!(result.source, ConnectivitySource::DnsFailed);
        assert_eq!(result.detail.as_deref(), Some("ENOTFOUND"));
        assert_eq!(fake.hooked().len(), 1);
    }

    /// `G25: resolved lookup -> online dns-ok, no recheck`
    #[tokio::test(start_paused = true)]
    async fn g25_a_resolved_lookup_is_online_dns_ok_with_no_recheck() {
        let fake = Fake::new();
        let result = check(&fake).await;
        assert!(!result.offline);
        assert_eq!(result.source, ConnectivitySource::DnsOk);
        assert!(fake.hooked().is_empty());
    }

    /// `G25: lookup that never settles -> dns-timeout, not offline, timer cleared`: the wait ends at the 1500 ms cap
    /// and releases its registrant.
    #[tokio::test(start_paused = true)]
    async fn g25_a_lookup_that_never_settles_is_dns_timeout_not_offline_and_releases_its_registrant(
    ) {
        let fake = Fake::new().all(Reply::Never);
        let shutdown = Shutdown::new();
        let result = check_with_shutdown(&fake, "launch", &shutdown).await;
        assert!(!result.offline);
        assert_eq!(result.source, ConnectivitySource::DnsTimeout);
        assert_eq!(result.elapsed_ms, FRESH_DNS_CAP_MS);
        assert!(fake.hooked().is_empty());
        assert!(
            shutdown.drain(Duration::ZERO).is_empty(),
            "the wait left no registrant behind"
        );
    }

    /// `G25: the cap timer is unref()d`, in Rust's terms: the wait holds a `Shutdown` registrant while it waits (so a
    /// quit sees it), and a cancelled token ends it at once as not offline.
    #[tokio::test(start_paused = true)]
    async fn g25_the_wait_holds_a_registrant_and_a_cancelled_shutdown_ends_it_at_once() {
        let shutdown = Shutdown::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let fake = Fake::new()
            .with_reply(
                "a.test",
                Reply::DrainsThenNever(shutdown.clone(), Arc::clone(&seen)),
            )
            .with_reply("b.test", Reply::Never);
        let result = check_with_shutdown(&fake, "launch", &shutdown).await;
        assert_eq!(*seen.lock().unwrap(), [HOLDER], "held while waiting");
        assert!(!result.offline);
        assert_eq!(result.source, ConnectivitySource::Error);
        assert_eq!(result.detail.as_deref(), Some("shutdown"));
        assert_eq!(result.elapsed_ms, 0, "ended at once, not at the cap");
        assert!(shutdown.drain(Duration::ZERO).is_empty(), "released");
    }

    /// A quit that has already begun starts no wait at all.
    #[tokio::test(start_paused = true)]
    async fn a_shutdown_already_begun_starts_no_lookup() {
        let shutdown = Shutdown::new();
        shutdown.drain(Duration::ZERO);
        let fake = Fake::new();
        let result = check_with_shutdown(&fake, "launch", &shutdown).await;
        assert!(!result.offline);
        assert_eq!(result.source, ConnectivitySource::Error);
        assert!(fake.looked_up().is_empty());
    }

    /// `G25: a throwing dep resolves error, never rejects`
    #[tokio::test(start_paused = true)]
    async fn g25_a_failing_dependency_resolves_error_never_offline() {
        let mut fake = Fake::new();
        fake.interfaces = Err("boom".into());
        let result = check(&fake).await;
        assert!(!result.offline);
        assert_eq!(result.source, ConnectivitySource::Error);
        assert_eq!(result.detail.as_deref(), Some("boom"));
    }

    /// `CR-01: check-online + routable + resolving lookup -> online dns-ok, no hook`
    #[tokio::test(start_paused = true)]
    async fn cr01_unknown_status_with_a_routable_interface_and_a_resolving_lookup_is_online_with_no_hook(
    ) {
        let mut fake = Fake::new();
        fake.status = MonitorStatus::Unknown;
        let result = check(&fake).await;
        assert!(!result.offline);
        assert_eq!(result.source, ConnectivitySource::DnsOk);
        assert!(fake.hooked().is_empty());
    }

    /// `CR-01: check-online + no routable interface -> offline, hook not called`
    #[tokio::test(start_paused = true)]
    async fn cr01_unknown_status_and_no_routable_interface_is_offline_and_the_hook_is_not_called() {
        let mut fake = Fake::new();
        fake.status = MonitorStatus::Unknown;
        fake.interfaces = Ok(loopback());
        let result = check(&fake).await;
        assert!(result.offline);
        assert_eq!(result.source, ConnectivitySource::NoInterface);
        assert!(fake.hooked().is_empty());
    }

    /// `CR-01: check-online + every lookup rejects -> dns-failed, hook not called`
    #[tokio::test(start_paused = true)]
    async fn cr01_unknown_status_and_every_lookup_rejecting_is_dns_failed_and_the_hook_is_not_called(
    ) {
        let mut fake = Fake::new().all(enotfound());
        fake.status = MonitorStatus::Unknown;
        let result = check(&fake).await;
        assert!(result.offline);
        assert_eq!(result.source, ConnectivitySource::DnsFailed);
        assert!(fake.hooked().is_empty());
    }

    /// `WR-03: throwing hook on no-interface keeps the offline result and warns`
    #[tokio::test(start_paused = true)]
    async fn wr03_a_failing_hook_on_no_interface_keeps_the_offline_result_and_warns() {
        let mut fake = Fake::new();
        fake.interfaces = Ok(loopback());
        fake.hook = Err("hook".into());
        let result = check(&fake).await;
        assert!(result.offline);
        assert_eq!(result.source, ConnectivitySource::NoInterface);
        assert_eq!(fake.warns.lock().unwrap().len(), 1);
    }

    /// `WR-03: throwing hook on dns-failed keeps the offline result`
    #[tokio::test(start_paused = true)]
    async fn wr03_a_failing_hook_on_dns_failed_keeps_the_offline_result() {
        let mut fake = Fake::new().all(enotfound());
        fake.hook = Err("hook".into());
        let result = check(&fake).await;
        assert!(result.offline);
        assert_eq!(result.source, ConnectivitySource::DnsFailed);
    }

    /// `WR-01: first host fails, second resolves -> dns-ok`
    #[tokio::test(start_paused = true)]
    async fn wr01_the_first_host_failing_and_the_second_resolving_is_dns_ok() {
        let fake = Fake::new().with_reply("a.test", enotfound());
        let result = check(&fake).await;
        assert!(!result.offline);
        assert_eq!(result.source, ConnectivitySource::DnsOk);
        assert!(fake.hooked().is_empty());
    }

    /// `WR-01: both hosts fail -> dns-failed naming the first host code`
    #[tokio::test(start_paused = true)]
    async fn wr01_both_hosts_failing_is_dns_failed_naming_the_first_hosts_code() {
        let fake = Fake::new()
            .with_reply("a.test", enotfound())
            .with_reply("b.test", Reply::Fails("ETIMEOUT".into()));
        let result = check(&fake).await;
        assert!(result.offline);
        assert_eq!(result.source, ConnectivitySource::DnsFailed);
        assert_eq!(result.detail.as_deref(), Some("ENOTFOUND"));
    }

    /// `WR-01: first fails, second never settles -> dns-timeout, timer cleared`
    #[tokio::test(start_paused = true)]
    async fn wr01_the_first_failing_and_the_second_never_settling_is_dns_timeout_and_releases_its_registrant(
    ) {
        let fake = Fake::new()
            .with_reply("a.test", enotfound())
            .with_reply("b.test", Reply::Never);
        let shutdown = Shutdown::new();
        let result = check_with_shutdown(&fake, "launch", &shutdown).await;
        assert!(!result.offline);
        assert_eq!(result.source, ConnectivitySource::DnsTimeout);
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    /// `G25: logs exactly one line per call`
    #[tokio::test(start_paused = true)]
    async fn g25_logs_exactly_one_line_per_call() {
        let fake = Fake::new();
        check(&fake).await;
        let infos = fake.infos.lock().unwrap();
        assert_eq!(infos.len(), 1);
        let line = &infos[0];
        let tail = line
            .strip_prefix("Connectivity: fresh check (launch) -> online via dns-ok in ")
            .and_then(|rest| rest.strip_suffix("ms"));
        assert!(
            tail.is_some_and(|ms| !ms.is_empty() && ms.bytes().all(|b| b.is_ascii_digit())),
            "{line}"
        );
    }

    /// The offline line names the source and the lookup's code.
    #[tokio::test(start_paused = true)]
    async fn the_log_line_names_the_source_and_the_detail() {
        let fake = Fake::new().all(enotfound());
        check(&fake).await;
        let infos = fake.infos.lock().unwrap();
        assert_eq!(
            infos[0],
            "Connectivity: fresh check (launch) -> offline via dns-failed (ENOTFOUND) in 0ms"
        );
    }

    /// The probe hosts and the cap are the TypeScript's.
    #[test]
    fn the_probe_hosts_and_the_cap_are_the_typescripts() {
        assert_eq!(PROBE_HOSTS, ["github.com", "gog.com"]);
        assert_eq!(FRESH_DNS_CAP_MS, 1500);
    }
}
