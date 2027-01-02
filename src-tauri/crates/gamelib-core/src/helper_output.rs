//! What legendary, gogdl and nile print when a run failed or ran to its end (quick 261228-8i2). All three can exit 0 after a
//! run that failed, so the exit code decides nothing on its own.
//!
//! Every line is read from the source of the pinned versions: legendary 0.21.0, gogdl 1.4.1 and nile 1.2.0. A version bump in
//! `meta/releaseTags.ts` must check every line here again. So must a change of a `resume-downloads.patch` in
//! `meta/legendary/`, `meta/gogdl/` or `meta/nile/`. The patched gogdl changes none of its lines here;
//! the patched legendary stops at the first `Writing for ... failed!`, says nothing of an end then, and still exits 0.
//!
//! A line counts only from its first character, at the helper's own marker, and only on its own pipe, so a game title or a
//! file name in the middle of a line says nothing.

use serde_json::{json, Value};

use crate::process::Pipe;

/// The last line of an uncaught Python error for a full disk, on any helper's stderr.
pub const PYTHON_DISK_FULL: &str = "OSError: [Errno 28]";

/// The mark Python's `ssl` module puts in the text of a server certificate it refused. On its own it says nothing:
/// a line must also start in one of the ways below (quick 261231-dm2, seen in the bundled helpers' output).
pub const CERTIFICATE_VERIFY_FAILED: &str = "[SSL: CERTIFICATE_VERIFY_FAILED]";
/// The last line of an uncaught Python error for a refused certificate, on any helper's stderr.
pub const PYTHON_SSL_ERROR: &str = "ssl.SSLCertVerificationError:";
/// The last line of the error `requests` raises over it, on any helper's stderr.
pub const PYTHON_REQUESTS_SSL_ERROR: &str = "requests.exceptions.SSLError:";

/// legendary's lines.
///
/// `[cli] ERROR: Game "..." is not installed!` is not one of the failures: legendary prints it for a DLC that is not
/// installed during a repair-and-update whose base game was fine.
pub mod legendary {
    /// `cli.py`, stderr: another legendary holds `installed.json`.
    pub const LOCK_HELD: &str = "[cli] CRITICAL: Failed to acquire installed data lock";
    /// `cli.py`, stderr: the title is another store's to install.
    pub const THIRD_PARTY_STORE: &str =
        "[cli] ERROR: The selected title has to be installed via a third-party store";
    /// `cli.py`, stderr: a repair with no install manifest.
    pub const MANIFEST_MISSING: &str = "[cli] ERROR: To repair a game with a missing manifest";
    /// `cli.py`, stderr: the download manager gave up.
    pub const INSTALL_FAILED: &str = "[cli] INFO: Installation failed after ";
    /// `downloader/mp/manager.py`, stderr: the traceback head of a download manager process that died.
    pub const MANAGER_DIED: &str = "Process DLManager:";
    /// `downloader/mp/manager.py`, stderr: the start of the line for a file that was not written.
    pub const WRITE_FAILED_HEAD: &str = "[DLManager] CRITICAL: Writing for ";
    /// `downloader/mp/manager.py`, stderr: the end of that line.
    pub const WRITE_FAILED_TAIL: &str = " failed!";
    /// `downloader/mp/manager.py`, stderr: the download manager ran to its end.
    pub const DOWNLOADED: &str = "[DLManager] INFO: All done! Download manager quitting";
    /// `cli.py`, stderr: there was nothing to download.
    pub const NOTHING_TO_DOWNLOAD: &str = "[cli] INFO: Download size is 0, the game is either";
    /// `downloader/mp/workers.py`, stderr: the start of a file writer's warning.
    pub const WRITER_WARNING: &str = "[FileWorker] WARNING: ";
    /// `downloader/mp/workers.py`, stderr: a full disk, inside that warning.
    pub const ERRNO_NO_SPACE: &str = "OSError(28,";
    /// `cli.py`, stdout: the check before the download found too little space.
    pub const NOT_ENOUGH_SPACE: &str = " ! Failure: Not enough available disk space!";
    /// `core.py`, stderr: the login request got no answer. The reason follows on the same line.
    pub const LOGIN_REQUEST_FAILED: &str = "[Core] ERROR: HTTP request for login failed:";
    /// `core.py`, stderr: one manifest address got no answer. The reason follows on the same line.
    pub const MANIFEST_DOWNLOAD_FAILED: &str = "[Core] WARNING: Unable to download manifest from ";
}

/// gogdl's lines.
pub mod gogdl {
    /// `dl/managers/task_executor.py`, stderr: a file write failed. gogdl then exits 1 (0 before 1.4.1).
    pub const WRITER_FAILED: &str = "[TASK_EXEC] CRITICAL: Task writer failed";
    /// `dl/managers/linux.py`, stderr: no game data, so the file list is empty. gogdl then exits 0.
    pub const NO_GAME_DATA: &str = "[LINUX] ERROR: Could not fetch game data";
    /// `dl/managers/v1.py`, stderr: the install is already what was asked for.
    pub const V1_NOTHING_TO_DO: &str = "[V1] INFO: Nothing to do";
    /// `dl/managers/v2.py`, stderr: the same for a generation 2 build.
    pub const V2_NOTHING_TO_DO: &str = "[V2] INFO: Nothing to do";
    /// `dl/workers/task_executor.py`, stdout: the writer's full disk.
    pub const WRITER_NO_SPACE: &str = "Writer exception [Errno 28]";
    /// `dl/managers/v1.py` and `v2.py`, stdout: the check before the download found too little space.
    pub const NOT_ENOUGH_SPACE: &str = "Unable to proceed, Not enough disk space";
}

/// nile's lines.
pub mod nile {
    /// `cli.py`, stderr: the start of an error of the command itself.
    pub const CLI_ERROR: &str = "ERROR [CLI]:";
    /// `cli.py`, stderr: nile holds no such game.
    pub const NOT_FOUND: &str = "Couldn't find what you are looking for";
    /// `downloading/manager.py`, stderr: the start of an error of the download manager.
    pub const DOWNLOAD_ERROR: &str = "ERROR [DOWNLOAD]:";
    /// `downloading/manager.py`, stderr: no manifest to download from.
    pub const NO_MANIFEST: &str = "Unable to load manifest";
    /// `downloading/manager.py`, stderr: the check before the download found too little space.
    pub const NOT_ENOUGH_SPACE: &str = "Not enough space available";
    /// `downloading/workers`, stdout: a downloaded file is not what the manifest says.
    pub const CHECKSUM_ERROR: &str = "Checksum error for ";
    /// `cli.py`, stderr: the start of a line of the command itself.
    pub const CLI_INFO: &str = "INFO [CLI]:";
    /// `cli.py`, stderr: the run is over, also after a refusal.
    pub const DOWNLOAD_COMPLETE: &str = "Download complete";
}

/// The store helper whose output is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Helper {
    Legendary,
    Gogdl,
    Nile,
}

/// What was heard in a run's output. A caller lets `failed` win over `finished`, and reads `certificate` only for a
/// run that gave no usable answer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Heard {
    /// A line by which the helper says it gave up.
    pub failed: bool,
    /// A line that names a full disk.
    pub disk_full: bool,
    /// A line by which the helper says it ran to its end.
    pub finished: bool,
    /// A line by which the helper says it refused a server's certificate.
    pub certificate: bool,
}

/// Why a run failed, where GameLib knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailCause {
    DiskFull,
    /// Files are missing or not what the store says they are.
    Incomplete,
}

impl FailCause {
    /// The word a store answer carries.
    pub fn as_str(self) -> &'static str {
        match self {
            FailCause::DiskFull => "diskFull",
            FailCause::Incomplete => "incomplete",
        }
    }

    /// The cause `word` stands for; `None` for any other word.
    pub fn parse(word: &str) -> Option<FailCause> {
        [FailCause::DiskFull, FailCause::Incomplete]
            .into_iter()
            .find(|cause| cause.as_str() == word)
    }
}

/// The fixed word an install-info error ends in when a server's certificate was refused.
pub const CERTIFICATE_REJECTED: &str = "certificate-rejected";

/// Whether an op's error text ends with [`CERTIFICATE_REJECTED`] straight after a colon, with or without one space.
pub fn is_certificate_rejection(error: &str) -> bool {
    error
        .strip_suffix(CERTIFICATE_REJECTED)
        .is_some_and(|head| head.strip_suffix(' ').unwrap_or(head).ends_with(':'))
}

/// The key a store's answer carries a [`FileCheck`] under.
pub const FILE_CHECK_FIELD: &str = "check";

/// The key an Amazon Verify's answer carries the free space nile asks for under, in bytes. Only after a run that named a
/// full disk, and only where the manifest could be read.
pub const NEEDED_BYTES_FIELD: &str = "neededBytes";

/// What a comparison of an Amazon game's files with its manifest found around a Verify, because nile never says whether it
/// repaired anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileCheck {
    /// The files that were damaged or missing before the Verify.
    pub damaged: u64,
    /// The files that still are after it.
    pub left: u64,
}

impl FileCheck {
    pub fn to_value(self) -> Value {
        json!({ "damaged": self.damaged, "left": self.left })
    }

    /// The check `value` holds; `None` unless both counts are whole numbers from zero.
    pub fn from_value(value: &Value) -> Option<FileCheck> {
        Some(FileCheck {
            damaged: value.get("damaged")?.as_u64()?,
            left: value.get("left")?.as_u64()?,
        })
    }
}

/// The most bytes of one unfinished line that are kept. A longer line keeps its head.
const LINE_CAP: usize = 8 * 1024;

/// The line of one pipe that has not ended yet.
#[derive(Debug, Default)]
struct Unfinished {
    text: String,
    /// The line outgrew [`LINE_CAP`]: the rest of it is dropped.
    cut: bool,
}

/// Reads a run's output as it arrives. Lines end at `\n` or `\r`, and may be cut anywhere by the chunks.
#[derive(Debug)]
pub struct OutputWatch {
    helper: Helper,
    stdout: Unfinished,
    stderr: Unfinished,
    heard: Heard,
    /// Anything but white space arrived, on either pipe.
    spoke: bool,
}

impl OutputWatch {
    pub fn new(helper: Helper) -> OutputWatch {
        OutputWatch {
            helper,
            stdout: Unfinished::default(),
            stderr: Unfinished::default(),
            heard: Heard::default(),
            spoke: false,
        }
    }

    /// Takes the next piece of one pipe.
    pub fn chunk(&mut self, pipe: Pipe, text: &str) {
        self.spoke |= !text.trim().is_empty();
        let line = match pipe {
            Pipe::Stdout => &mut self.stdout,
            Pipe::Stderr => &mut self.stderr,
        };
        let mut rest = text;
        while let Some(end) = rest.find(['\n', '\r']) {
            line.push(&rest[..end]);
            read_line(self.helper, pipe, &line.text, &mut self.heard);
            line.text.clear();
            line.cut = false;
            rest = &rest[end + 1..];
        }
        line.push(rest);
    }

    /// Whether the run has printed nothing at all, on either pipe.
    pub fn silent(&self) -> bool {
        !self.spoke
    }

    /// What was heard so far, the unfinished last line of each pipe included.
    pub fn heard(&self) -> Heard {
        let mut heard = self.heard;
        read_line(self.helper, Pipe::Stdout, &self.stdout.text, &mut heard);
        read_line(self.helper, Pipe::Stderr, &self.stderr.text, &mut heard);
        heard
    }
}

impl Unfinished {
    fn push(&mut self, text: &str) {
        if self.cut {
            return;
        }
        let mut end = text.len().min(LINE_CAP - self.text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.text.push_str(&text[..end]);
        self.cut = end < text.len();
    }
}

/// Notes in `heard` what one whole line says.
fn read_line(helper: Helper, pipe: Pipe, line: &str, heard: &mut Heard) {
    if pipe == Pipe::Stderr && line.starts_with(PYTHON_DISK_FULL) {
        heard.disk_full = true;
    }
    if pipe == Pipe::Stderr && line.contains(CERTIFICATE_VERIFY_FAILED) {
        let starts = |head: &str| line.starts_with(head);
        // legendary's update check prints the mark too and carries on: only the two requests it gives up on count.
        heard.certificate |= starts(PYTHON_SSL_ERROR)
            || starts(PYTHON_REQUESTS_SSL_ERROR)
            || (helper == Helper::Legendary
                && (starts(legendary::LOGIN_REQUEST_FAILED)
                    || starts(legendary::MANIFEST_DOWNLOAD_FAILED)));
    }
    match helper {
        Helper::Legendary => read_legendary(pipe, line, heard),
        Helper::Gogdl => read_gogdl(pipe, line, heard),
        Helper::Nile => read_nile(pipe, line, heard),
    }
}

fn read_legendary(pipe: Pipe, line: &str, heard: &mut Heard) {
    use legendary as l;
    let starts = |head: &str| line.starts_with(head);
    match pipe {
        Pipe::Stdout => heard.disk_full |= starts(l::NOT_ENOUGH_SPACE),
        Pipe::Stderr => {
            heard.failed |= starts(l::LOCK_HELD)
                || starts(l::THIRD_PARTY_STORE)
                || starts(l::MANIFEST_MISSING)
                || starts(l::INSTALL_FAILED)
                || starts(l::MANAGER_DIED)
                || (starts(l::WRITE_FAILED_HEAD)
                    && line.trim_end().ends_with(l::WRITE_FAILED_TAIL));
            heard.disk_full |= starts(l::WRITER_WARNING) && line.contains(l::ERRNO_NO_SPACE);
            heard.finished |= starts(l::DOWNLOADED) || starts(l::NOTHING_TO_DOWNLOAD);
        }
    }
}

fn read_gogdl(pipe: Pipe, line: &str, heard: &mut Heard) {
    use gogdl as g;
    let starts = |head: &str| line.starts_with(head);
    match pipe {
        Pipe::Stdout => {
            heard.disk_full |= starts(g::WRITER_NO_SPACE) || starts(g::NOT_ENOUGH_SPACE)
        }
        Pipe::Stderr => {
            heard.failed |= starts(g::WRITER_FAILED) || starts(g::NO_GAME_DATA);
            heard.finished |= starts(g::V1_NOTHING_TO_DO) || starts(g::V2_NOTHING_TO_DO);
        }
    }
}

fn read_nile(pipe: Pipe, line: &str, heard: &mut Heard) {
    use nile as n;
    let after = |marker: &str| line.strip_prefix(marker);
    match pipe {
        Pipe::Stdout => heard.failed |= line.starts_with(n::CHECKSUM_ERROR),
        Pipe::Stderr => {
            if let Some(rest) = after(n::CLI_ERROR) {
                heard.failed |= rest.contains(n::NOT_FOUND);
            }
            if let Some(rest) = after(n::DOWNLOAD_ERROR) {
                let full = rest.contains(n::NOT_ENOUGH_SPACE);
                heard.failed |= full || rest.contains(n::NO_MANIFEST);
                heard.disk_full |= full;
            }
            if let Some(rest) = after(n::CLI_INFO) {
                heard.finished |= rest.trim().starts_with(n::DOWNLOAD_COMPLETE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOTHING: Heard = Heard {
        failed: false,
        disk_full: false,
        finished: false,
        certificate: false,
    };
    const FAILED: Heard = Heard {
        failed: true,
        ..NOTHING
    };
    const DISK_FULL: Heard = Heard {
        disk_full: true,
        ..NOTHING
    };
    const FINISHED: Heard = Heard {
        finished: true,
        ..NOTHING
    };
    const CERTIFICATE: Heard = Heard {
        certificate: true,
        ..NOTHING
    };

    /// The last line of the first traceback gogdl and nile print for a refused certificate (seen live).
    const SSL_LINE: &str = "ssl.SSLCertVerificationError: [SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: unable to get local issuer certificate (_ssl.c:1131)";
    /// The last line of the second one (seen live).
    const REQUESTS_LINE: &str = "requests.exceptions.SSLError: HTTPSConnectionPool(host='gaming.amazon.com', port=443): Max retries exceeded with url: /api/distribution/v2/public (Caused by SSLError(SSLCertVerificationError(1, '[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: unable to get local issuer certificate (_ssl.c:1131)')))";
    /// legendary's login, refused (seen live).
    const LOGIN_LINE: &str = "[Core] ERROR: HTTP request for login failed: SSLError(MaxRetryError(\"HTTPSConnectionPool(host='account-public-service-prod03.ol.epicgames.com', port=443): Max retries exceeded (Caused by SSLError(SSLCertVerificationError(1, '[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed')))\"))";
    /// legendary's manifest download, refused (read from its source).
    const MANIFEST_LINE: &str = "[Core] WARNING: Unable to download manifest from \"download.epicgames.com\" (Exception: SSLError(MaxRetryError('[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed'))), trying next URL...";
    /// legendary's own update check, refused: it prints this and carries on (seen live).
    const UPDATE_CHECK_LINE: &str = "[Core] WARNING: Checking for Legendary updates failed: SSLError(MaxRetryError(\"HTTPSConnectionPool(host='api.legendary.gl', port=443): Max retries exceeded (Caused by SSLError(SSLCertVerificationError(1, '[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed')))\"))";

    fn heard(helper: Helper, pipe: Pipe, chunks: &[&str]) -> Heard {
        let mut watch = OutputWatch::new(helper);
        for chunk in chunks {
            watch.chunk(pipe, chunk);
        }
        watch.heard()
    }

    fn other(pipe: Pipe) -> Pipe {
        match pipe {
            Pipe::Stdout => Pipe::Stderr,
            Pipe::Stderr => Pipe::Stdout,
        }
    }

    #[test]
    fn a_run_is_silent_until_either_pipe_says_something() {
        for pipe in [Pipe::Stdout, Pipe::Stderr] {
            let mut watch = OutputWatch::new(Helper::Gogdl);
            assert!(watch.silent());
            watch.chunk(pipe, " \r\n");
            assert!(watch.silent(), "white space says nothing");
            watch.chunk(pipe, "x");
            assert!(!watch.silent());
            assert_eq!(watch.heard(), NOTHING);
        }
    }

    /// Each line is heard as listed, on its own pipe only, from its first character only.
    fn check(helper: Helper, pipe: Pipe, cases: &[(&str, Heard)]) {
        for (line, want) in cases {
            let text = format!("{line}\n");
            assert_eq!(heard(helper, pipe, &[&text]), *want, "{line}");
            assert_eq!(
                heard(helper, other(pipe), &[&text]),
                NOTHING,
                "other pipe: {line}"
            );
            let buried = format!("[cli] INFO: A Game {line}\n");
            assert_eq!(heard(helper, pipe, &[&buried]), NOTHING, "{buried}");
        }
    }

    #[test]
    fn legendary_lines() {
        check(
            Helper::Legendary,
            Pipe::Stderr,
            &[
                (
                    "[cli] CRITICAL: Failed to acquire installed data lock, only one instance of Legendary may install/import/move applications at a time.",
                    FAILED,
                ),
                (
                    "[cli] ERROR: The selected title has to be installed via a third-party store: Origin",
                    FAILED,
                ),
                (
                    "[cli] ERROR: To repair a game with a missing manifest you must use the Epic Games Launcher",
                    FAILED,
                ),
                ("[cli] INFO: Installation failed after 12.34 seconds.", FAILED),
                ("Process DLManager:", FAILED),
                ("[DLManager] CRITICAL: Writing for a/b.pak failed!", FAILED),
                (
                    "[DLManager] INFO: All done! Download manager quitting...",
                    FINISHED,
                ),
                (
                    "[cli] INFO: Download size is 0, the game is either already up to date or has not changed.",
                    FINISHED,
                ),
                (
                    "[FileWorker] WARNING: Writing to file failed: OSError(28, 'No space left on device')",
                    DISK_FULL,
                ),
                (
                    "[FileWorker] WARNING: Writing to file failed: OSError(13, 'Permission denied')",
                    NOTHING,
                ),
                ("[cli] INFO: Finished installation process in 3 seconds.", NOTHING),
                ("[cli] ERROR: Game \"DLC\" is not installed!", NOTHING),
                ("[DLManager] CRITICAL: Writing for a/b.pak", NOTHING),
            ],
        );
        check(
            Helper::Legendary,
            Pipe::Stdout,
            &[(
                " ! Failure: Not enough available disk space! 1 GiB / 2 GiB",
                DISK_FULL,
            )],
        );
    }

    #[test]
    fn gogdl_lines() {
        check(
            Helper::Gogdl,
            Pipe::Stderr,
            &[
                ("[TASK_EXEC] CRITICAL: Task writer failed", FAILED),
                (
                    "[LINUX] ERROR: Could not fetch game data. Check your connection or auth.",
                    FAILED,
                ),
                ("[V1] INFO: Nothing to do", FINISHED),
                ("[V2] INFO: Nothing to do", FINISHED),
                ("[V2] INFO: Success", NOTHING),
            ],
        );
        check(
            Helper::Gogdl,
            Pipe::Stdout,
            &[
                (
                    "Writer exception [Errno 28] No space left on device",
                    DISK_FULL,
                ),
                ("Unable to proceed, Not enough disk space", DISK_FULL),
                ("Writer exception [Errno 13] Permission denied", NOTHING),
            ],
        );
    }

    #[test]
    fn nile_lines() {
        check(
            Helper::Nile,
            Pipe::Stderr,
            &[
                (
                    "ERROR [CLI]:\t Couldn't find what you are looking for",
                    FAILED,
                ),
                ("ERROR [DOWNLOAD]:\t Unable to load manifest", FAILED),
                (
                    "ERROR [DOWNLOAD]:\t Not enough space available",
                    Heard {
                        failed: true,
                        disk_full: true,
                        finished: false,
                        certificate: false,
                    },
                ),
                ("INFO [CLI]:\t Download complete", FINISHED),
                ("ERROR [CLI]:\t Something else", NOTHING),
                ("INFO [CLI]:\t Not yet: Download complete", NOTHING),
            ],
        );
        check(
            Helper::Nile,
            Pipe::Stdout,
            &[("Checksum error for a/b.pak", FAILED)],
        );
    }

    #[test]
    fn a_python_full_disk_is_read_for_every_helper() {
        for helper in [Helper::Legendary, Helper::Gogdl, Helper::Nile] {
            check(
                helper,
                Pipe::Stderr,
                &[("OSError: [Errno 28] No space left on device", DISK_FULL)],
            );
        }
    }

    #[test]
    fn a_python_certificate_refusal_is_read_for_every_helper() {
        for helper in [Helper::Legendary, Helper::Gogdl, Helper::Nile] {
            check(
                helper,
                Pipe::Stderr,
                &[
                    (SSL_LINE, CERTIFICATE),
                    (REQUESTS_LINE, CERTIFICATE),
                    (
                        "ssl.SSLCertVerificationError: hostname mismatch",
                        NOTHING,
                    ),
                    (
                        "requests.exceptions.SSLError: HTTPSConnectionPool(host='gaming.amazon.com', port=443): Max retries exceeded",
                        NOTHING,
                    ),
                    (UPDATE_CHECK_LINE, NOTHING),
                ],
            );
        }
    }

    #[test]
    fn legendarys_certificate_lines_are_read_for_legendary_only() {
        check(
            Helper::Legendary,
            Pipe::Stderr,
            &[
                (LOGIN_LINE, CERTIFICATE),
                (MANIFEST_LINE, CERTIFICATE),
                (
                    "[Core] ERROR: HTTP request for login failed: ConnectionError()",
                    NOTHING,
                ),
            ],
        );
        for helper in [Helper::Gogdl, Helper::Nile] {
            check(
                helper,
                Pipe::Stderr,
                &[(LOGIN_LINE, NOTHING), (MANIFEST_LINE, NOTHING)],
            );
        }
    }

    #[test]
    fn an_error_text_ending_in_the_fixed_word_after_a_colon_is_a_certificate_rejection() {
        for text in [
            "nile_install_info:certificate-rejected",
            "Failed to parse install info for X with: certificate-rejected",
        ] {
            assert!(is_certificate_rejection(text), "{text}");
        }
        for text in [
            "",
            "nile_install_info:bad-output",
            "certificate-rejected",
            "nile_install_info:certificate-rejected, then more",
            "the certificate-rejected",
            "nile_install_info:  certificate-rejected",
            "nile_install_info:not-certificate-rejected",
        ] {
            assert!(!is_certificate_rejection(text), "{text}");
        }
    }

    #[test]
    fn a_line_cut_by_the_chunks_and_ended_any_way_is_read() {
        let line = "[TASK_EXEC] CRITICAL: Task writer failed";
        let gogdl = |chunks: &[&str]| heard(Helper::Gogdl, Pipe::Stderr, chunks);
        assert_eq!(
            gogdl(&["before\n[TASK_EXEC] CRIT", "ICAL: Task writer", " failed\n"]),
            FAILED
        );
        assert_eq!(gogdl(&["progress\r", line, "\rprogress"]), FAILED);
        assert_eq!(gogdl(&["a\r\n", line, "\r\nb\r\n"]), FAILED);
        // The last line needs no line end.
        assert_eq!(gogdl(&["a\n", line]), FAILED);
        assert_eq!(gogdl(&[]), NOTHING);
    }

    #[test]
    fn the_two_pipes_do_not_share_a_line() {
        let mut watch = OutputWatch::new(Helper::Gogdl);
        watch.chunk(Pipe::Stderr, "[TASK_EXEC] CRITICAL: Task ");
        watch.chunk(Pipe::Stdout, "Writer exception [Errno 28] full\n");
        watch.chunk(Pipe::Stderr, "writer failed\n");
        assert_eq!(
            watch.heard(),
            Heard {
                failed: true,
                disk_full: true,
                finished: false,
                certificate: false
            }
        );
    }

    #[test]
    fn a_long_line_is_cut_and_hides_nothing() {
        let long = "é".repeat(512 * 1024);
        let mut watch = OutputWatch::new(Helper::Gogdl);
        watch.chunk(Pipe::Stderr, "x");
        watch.chunk(Pipe::Stderr, &long);
        assert!(watch.stderr.text.len() <= LINE_CAP);
        // What follows on the same line is dropped, not appended where the cut left room.
        watch.chunk(Pipe::Stderr, "y");
        assert!(!watch.stderr.text.ends_with('y'));
        watch.chunk(Pipe::Stderr, "\n[TASK_EXEC] CRITICAL: Task writer failed\n");
        assert_eq!(watch.heard(), FAILED);
        // A long line keeps its head, so a line that says its piece first is still read.
        let headed = format!("[TASK_EXEC] CRITICAL: Task writer failed {long}\n");
        assert_eq!(heard(Helper::Gogdl, Pipe::Stderr, &[&headed]), FAILED);
    }

    #[test]
    fn the_cause_words_round_trip() {
        for (cause, word) in [
            (FailCause::DiskFull, "diskFull"),
            (FailCause::Incomplete, "incomplete"),
        ] {
            assert_eq!(cause.as_str(), word);
            assert_eq!(FailCause::parse(word), Some(cause));
        }
        for word in ["", "diskfull", "disk full", "other"] {
            assert_eq!(FailCause::parse(word), None, "{word}");
        }
    }

    #[test]
    fn a_file_check_round_trips_and_reads_nothing_half_there() {
        let check = FileCheck {
            damaged: 3,
            left: 1,
        };
        assert_eq!(check.to_value(), json!({ "damaged": 3, "left": 1 }));
        assert_eq!(FileCheck::from_value(&check.to_value()), Some(check));
        for value in [
            json!(null),
            json!({}),
            json!({ "damaged": 3 }),
            json!({ "left": 1 }),
            json!({ "damaged": -1, "left": 1 }),
            json!({ "damaged": 3, "left": "1" }),
            json!({ "damaged": 1.5, "left": 1 }),
        ] {
            assert_eq!(FileCheck::from_value(&value), None, "{value}");
        }
    }
}
