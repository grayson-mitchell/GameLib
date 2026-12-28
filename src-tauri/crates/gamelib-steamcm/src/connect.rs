//! Try the next one: the bounded loop both network steps of a connect run through (the server list,
//! then the Steam server), the server order, and the fixed words a failure is logged with. No Steam
//! client import; those live in `vent.rs`.
//!
//! The logon is NOT covered: once one is sent it is never sent again by the connect.

use std::collections::HashSet;
use std::error::Error;
use std::future::Future;
use std::net::SocketAddr;
use std::time::Duration;

use tokio::time::Instant;

use crate::anon::ANON_CONNECT_TIMEOUT;
use crate::error::{diag, CmError};

/// Tries per step.
pub(crate) const MAX_TRIES: usize = 3;
/// One try.
pub(crate) const TRY_BOUND: Duration = Duration::from_secs(5);
/// Both steps together. Under every caller's own timeout, with room left for the logon.
pub(crate) const CONNECT_BUDGET: Duration = Duration::from_secs(12);

// Raising a bound past a caller's timeout fails the build: 3 s are kept for the logon, and a second
// try must fit in the budget after a first that used all of its time.
const _: () = assert!(CONNECT_BUDGET.as_millis() + 3_000 <= ANON_CONNECT_TIMEOUT.as_millis());
const _: () = assert!(TRY_BOUND.as_millis() * 2 <= CONNECT_BUDGET.as_millis());

/// A failed try: what the connect returns if this was the last one, and the word the log gets
/// (`certificate`, `tls`, `timeout`, `network` or `bad-list`, never error text).
pub(crate) struct Failed {
    pub error: CmError,
    pub cause: &'static str,
}

/// Run `attempt(0)`, `attempt(1)`, ... until one succeeds, at most `tries` times and never past
/// `deadline`. One log line, and only when a try failed.
pub(crate) async fn first_ok<T, Fut>(
    step: &'static str,
    tries: usize,
    deadline: Instant,
    mut attempt: impl FnMut(usize) -> Fut,
) -> Result<T, CmError>
where
    Fut: Future<Output = Result<T, Failed>>,
{
    let mut causes = Vec::new();
    let mut last = CmError::Timeout;
    for n in 0..tries {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let failed = match tokio::time::timeout(TRY_BOUND.min(left), attempt(n)).await {
            Ok(Ok(value)) => {
                if !causes.is_empty() {
                    let tries = causes.len() + 1;
                    let causes = causes.join(",");
                    diag(&format!(
                        "CM connect step={step} tries={tries} causes={causes} result=ok"
                    ));
                }
                return Ok(value);
            }
            Ok(Err(failed)) => failed,
            Err(_) => Failed {
                error: CmError::Timeout,
                cause: "timeout",
            },
        };
        causes.push(failed.cause);
        last = failed.error;
    }
    if !causes.is_empty() {
        let tries = causes.len();
        let causes = causes.join(",");
        // The shell logs a line that contains "failed" as a warning.
        diag(&format!(
            "CM connect step={step} failed tries={tries} causes={causes}"
        ));
    }
    Err(last)
}

/// The list order without repeats, one entry per host first, then those hosts' other ports.
pub(crate) fn distinct_hosts_first(servers: Vec<String>) -> Vec<String> {
    let mut entries = HashSet::new();
    let mut hosts = HashSet::new();
    let mut first = Vec::new();
    let mut others = Vec::new();
    for server in servers {
        if !entries.insert(server.clone()) {
            continue;
        }
        let host = server.rsplit_once(':').map_or(server.as_str(), |(h, _)| h);
        if hosts.insert(host.to_string()) {
            first.push(server);
        } else {
            others.push(server);
        }
    }
    first.append(&mut others);
    first
}

/// The addresses sorted, without repeats, rotated so that each retry starts somewhere else.
pub(crate) fn starting_at(mut addrs: Vec<SocketAddr>, attempt: usize) -> Vec<SocketAddr> {
    addrs.sort();
    addrs.dedup();
    if !addrs.is_empty() {
        let first = attempt % addrs.len();
        addrs.rotate_left(first);
    }
    addrs
}

/// The TLS library's error inside `root`'s chain, if there is one.
pub(crate) fn rustls_error<'a>(root: &'a (dyn Error + 'static)) -> Option<&'a rustls::Error> {
    let mut next = Some(root);
    while let Some(link) = next {
        if let Some(found) = link.downcast_ref::<rustls::Error>() {
            return Some(found);
        }
        next = match link.downcast_ref::<std::io::Error>() {
            // `io::Error::source()` skips the error it wraps and answers with that one's source.
            Some(io) => io.get_ref().map(|inner| inner as &(dyn Error + 'static)),
            None => link.source(),
        };
    }
    None
}

/// The log word for a TLS failure, `None` for any other failure.
pub(crate) fn tls_cause(root: &(dyn Error + 'static)) -> Option<&'static str> {
    match rustls_error(root)? {
        rustls::Error::InvalidCertificate(_) => Some("certificate"),
        _ => Some("tls"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::test_capture;

    fn failed(cause: &'static str) -> Failed {
        Failed {
            error: CmError::Closed,
            cause,
        }
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// Run `first_ok` over attempts that each answer from `script`; `None` never answers.
    async fn run(
        script: Vec<Option<Result<u8, Failed>>>,
        budget: Duration,
    ) -> (Result<u8, CmError>, Vec<usize>, Duration) {
        let mut script: Vec<_> = script.into_iter().map(Some).collect();
        let mut seen = Vec::new();
        let start = Instant::now();
        let out = tokio::time::timeout(
            secs(600),
            first_ok("server", MAX_TRIES, start + budget, |n| {
                seen.push(n);
                let answer = script.get_mut(n).and_then(Option::take).flatten();
                async move {
                    match answer {
                        Some(a) => a,
                        None => std::future::pending().await,
                    }
                }
            }),
        )
        .await
        .expect("first_ok has no bound of its own");
        (out, seen, start.elapsed())
    }

    #[tokio::test(start_paused = true)]
    async fn a_failure_then_success_tries_twice_and_logs_one_line() {
        test_capture::take();
        let (out, seen, _) = run(
            vec![Some(Err(failed("certificate"))), Some(Ok(7))],
            CONNECT_BUDGET,
        )
        .await;
        assert_eq!(out, Ok(7));
        assert_eq!(seen, vec![0, 1]);
        assert_eq!(
            test_capture::take(),
            vec!["CM connect step=server tries=2 causes=certificate result=ok"]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn success_on_the_first_try_logs_nothing() {
        test_capture::take();
        let (out, seen, _) = run(vec![Some(Ok(7))], CONNECT_BUDGET).await;
        assert_eq!(out, Ok(7));
        assert_eq!(seen, vec![0]);
        assert!(test_capture::take().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn three_failures_return_the_last_error_and_log_every_cause() {
        test_capture::take();
        let last = Failed {
            error: CmError::Io("last".into()),
            cause: "certificate",
        };
        let (out, seen, _) = run(
            vec![
                Some(Err(failed("certificate"))),
                Some(Err(failed("network"))),
                Some(Err(last)),
                Some(Ok(7)),
            ],
            CONNECT_BUDGET,
        )
        .await;
        assert_eq!(out, Err(CmError::Io("last".into())));
        assert_eq!(seen, vec![0, 1, 2]);
        assert_eq!(
            test_capture::take(),
            vec!["CM connect step=server failed tries=3 causes=certificate,network,certificate"]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_try_that_never_answers_is_cut_after_five_seconds() {
        test_capture::take();
        let (out, seen, took) = run(vec![None, Some(Ok(7))], CONNECT_BUDGET).await;
        assert_eq!(out, Ok(7));
        assert_eq!(seen, vec![0, 1]);
        assert_eq!(took, secs(5));
        assert_eq!(
            test_capture::take(),
            vec!["CM connect step=server tries=2 causes=timeout result=ok"]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn silent_tries_end_at_the_shared_deadline() {
        let (out, seen, took) = run(vec![None, None, None], secs(12)).await;
        assert_eq!(out, Err(CmError::Timeout));
        assert_eq!(seen, vec![0, 1, 2]);
        assert_eq!(took, secs(12));
    }

    #[tokio::test(start_paused = true)]
    async fn a_deadline_already_past_runs_no_attempt() {
        test_capture::take();
        let mut ran = 0;
        let past = Instant::now() - secs(1);
        let out: Result<u8, CmError> = first_ok("server", MAX_TRIES, past, |_| {
            ran += 1;
            async { Ok(7) }
        })
        .await;
        assert_eq!(out, Err(CmError::Timeout));
        assert_eq!(ran, 0);
        assert!(test_capture::take().is_empty());
    }

    #[test]
    fn hosts_come_first_and_repeats_go() {
        let list = ["a:443", "a:27018", "a:443", "b:443", "a:27018", "b:27018"];
        assert_eq!(
            distinct_hosts_first(list.map(String::from).to_vec()),
            ["a:443", "b:443", "a:27018", "b:27018"]
        );
    }

    #[test]
    fn two_retries_start_at_different_addresses() {
        let a: SocketAddr = "192.0.2.1:443".parse().unwrap();
        let b: SocketAddr = "192.0.2.2:443".parse().unwrap();
        for input in [vec![a, b], vec![b, a], vec![b, a, b]] {
            let one = starting_at(input.clone(), 1);
            let two = starting_at(input, 2);
            assert_eq!((one.len(), two.len()), (2, 2));
            assert_ne!(one[0], two[0]);
        }
        assert!(starting_at(Vec::new(), 1).is_empty());
    }

    #[test]
    fn a_tls_error_is_found_through_nested_io_errors() {
        use std::io::{Error as IoError, ErrorKind};
        let expired = rustls::Error::InvalidCertificate(rustls::CertificateError::Expired);
        let nested = IoError::other(IoError::new(ErrorKind::InvalidData, expired));
        assert_eq!(tls_cause(&nested), Some("certificate"));
        let alert = rustls::Error::AlertReceived(rustls::AlertDescription::HandshakeFailure);
        assert_eq!(
            tls_cause(&IoError::new(ErrorKind::InvalidData, alert)),
            Some("tls")
        );
        assert_eq!(
            tls_cause(&IoError::from(ErrorKind::ConnectionRefused)),
            None
        );
    }
}
