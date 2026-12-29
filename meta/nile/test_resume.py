"""Tests of the patched nile against a real HTTP server on 127.0.0.1.

Usage: python test_resume.py <nile source folder> [unittest options]

build.py runs this with the locked packages, on the patched source, and with
--unpatched on upstream's, where every test of ResumeTests must fail and every
test of ControlTests must pass.
"""

import contextlib
import gzip
import hashlib
import io
import logging
import os
import re
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from types import SimpleNamespace
from unittest import mock

if len(sys.argv) < 2 or not os.path.isdir(os.path.join(sys.argv[1], "nile")):
    sys.exit(__doc__)
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.abspath(sys.argv.pop(1)))

# Set before nile is imported: nile/constants.py reads the config path then. The
# real nile config is never read, and no proxy sits between us and the server.
_CONFIG = tempfile.TemporaryDirectory()
os.environ["NILE_CONFIG_PATH"] = _CONFIG.name
os.environ["NETRC"] = os.path.join(_CONFIG.name, "netrc")
os.environ["NO_PROXY"] = os.environ["no_proxy"] = "127.0.0.1"

import requests  # noqa: E402
from nile.downloading import progress as progress_module  # noqa: E402
from nile.downloading.manager import DownloadManager  # noqa: E402
from nile.downloading.progress import ProgressBar  # noqa: E402
from nile.downloading.worker import DownloadWorker  # noqa: E402

SIZE = 3 * 1024 * 1024 + 123
HAVE = 1024 * 1024 + 7

# GameLib's five patterns (src-tauri/crates/gamelib-nile/src/parse/progress.rs).
GAMELIB_PATTERNS = [
    r"Progress: ([0-9]+[.][0-9]+) ",
    r"ETA: ([0-9][0-9]:[0-9][0-9]:[0-9][0-9])",
    r"Downloaded: (\S+) MiB",
    r"Download\t- (\S+.) MiB",
    r"Disk\t- (\S+.) MiB",
]


# --- The server ------------------------------------------------------------


def send(handler, status, body, headers=(), length=True):
    """Answers with `body`. `length` is the Content-Length: True for the body's
    own, None for none, or a number that the body does not have to reach."""
    handler.send_response(status)
    for name, value in headers:
        handler.send_header(name, value)
    if length is True:
        length = len(body)
    if length is not None:
        handler.send_header("Content-Length", str(length))
    handler.end_headers()
    if handler.server.release is not None:
        handler.server.release.wait(30)
    handler.server.sent += len(body)
    handler.wfile.write(body)


def whole(handler, content):
    send(handler, 200, content)


def range_start(handler):
    header = handler.headers.get("Range")
    return int(re.fullmatch(r"bytes=([0-9]+)-", header).group(1))


def partial(handler, content, start=None, total=None, body=None, headers=()):
    """A 206. The arguments let a test make it wrong."""
    start = range_start(handler) if start is None else start
    total = len(content) if total is None else total
    content_range = f"bytes {start}-{len(content) - 1}/{total}"
    send(
        handler,
        206,
        content[start:] if body is None else body,
        [("Content-Range", content_range), *headers],
    )


def honest(handler, content):
    """A server that continues a file."""
    if handler.headers.get("Range") is None:
        whole(handler, content)
    elif range_start(handler) >= len(content):
        send(handler, 416, b"", [("Content-Range", f"bytes */{len(content)}")])
    else:
        partial(handler, content)


def to_range(answer):
    """`answer` for a Range request, the whole file for a plain one."""

    def answering(handler, content):
        if handler.headers.get("Range") is None:
            whole(handler, content)
        else:
            answer(handler, content)

    return answering


def status(code):
    def answering(handler, content):
        send(handler, code, b"<html>the server has a problem</html>" * 50)

    return answering


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.headers.get("Range"))
        self.server.encodings.append(self.headers.get("Accept-Encoding"))
        self.server.answer(self, self.server.files[self.path])

    def log_message(self, *args):
        pass


class Server(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self):
        super().__init__(("127.0.0.1", 0), Handler)
        self.files = {}
        self.answer = honest
        self.requests = []
        self.encodings = []
        self.sent = 0
        self.release = None

    def handle_error(self, request, client_address):
        pass  # nile closes a response it does not want to read


class Case(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = folder.name

        self.server = Server()
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"
        thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)

        self.content = os.urandom(SIZE)
        self.data = self.serve("data.bin", self.content)
        self.path = os.path.join(self.folder, "data.bin")
        self.patch = self.path + ".patch"

    def serve(self, name, content):
        """Puts a file on the server and returns its manifest entry."""
        digest = hashlib.sha256(content).hexdigest()
        self.server.files[f"/files/{digest}"] = content
        return SimpleNamespace(
            path=name,
            size=len(content),
            hash=SimpleNamespace(value=digest, algorithm="sha256"),
        )

    def write(self, path, content):
        with open(path, "wb") as file:
            file.write(content)

    def read(self, path):
        with open(path, "rb") as file:
            return file.read()

    def fetch(self):
        """Runs one real worker over the file, as one run of nile would."""
        bar = ProgressBar(self.data.size, "")
        session = requests.Session()
        self.addCleanup(session.close)
        worker = DownloadWorker(
            f"{self.url}/files/{self.data.hash.value}",
            self.data,
            self.folder,
            SimpleNamespace(session=session),
            bar,
        )
        output = io.StringIO()
        error = None
        with contextlib.redirect_stdout(output):
            try:
                worker.execute()
            except Exception as raised:
                error = raised
        counted = bar.downloaded + bar.downloaded_since_last_update
        return SimpleNamespace(output=output.getvalue(), error=error, counted=counted)

    def assert_right_file(self, result):
        self.assertIsNone(result.error)
        self.assertEqual(result.output, "")
        self.assertEqual(self.read(self.path), self.content)
        self.assertFalse(os.path.exists(self.patch))

    def one_tick(self, bar, clock):
        """The lines of one progress print at the time of `clock`."""

        def stop(_):
            bar.completed = True

        with mock.patch.object(progress_module, "time", lambda: clock[0]):
            with mock.patch.object(progress_module, "sleep", stop):
                with self.assertLogs("PROGRESS", "INFO") as logs:
                    bar.print_progressbar()
        return logs.output


class ResumeTests(Case):
    """What upstream's nile does not do. Each of these fails on v1.2.0."""

    def test_a_half_finished_file_goes_on_from_its_bytes(self):
        self.write(self.patch, self.content[:HAVE])
        result = self.fetch()
        self.assertEqual(self.server.requests, [f"bytes={HAVE}-"])
        self.assertEqual(self.server.encodings, ["identity"])
        self.assertEqual(self.server.sent, SIZE - HAVE)
        self.assert_right_file(result)
        self.assertEqual(result.counted, SIZE)

    def test_a_partial_of_the_full_size_needs_no_request(self):
        self.write(self.patch, self.content)
        result = self.fetch()
        self.assertEqual(self.server.requests, [])
        self.assert_right_file(result)
        self.assertEqual(result.counted, SIZE)

    def test_a_whole_file_leaves_no_partial_behind(self):
        # GameLib reads a leftover .patch as "this file did not end"
        self.write(self.path, self.content)
        self.write(self.patch, self.content)
        result = self.fetch()
        self.assertEqual(self.server.requests, [])
        self.assert_right_file(result)

    def assert_range_then_whole(self):
        result = self.fetch()
        self.assertEqual(self.server.requests, [f"bytes={HAVE}-", None])
        self.assert_right_file(result)
        self.assertEqual(result.counted, SIZE)

    def test_a_partial_of_another_version_is_fetched_whole(self):
        self.write(self.patch, os.urandom(HAVE))
        self.assert_range_then_whole()

    def test_416_to_the_range_request(self):
        self.write(self.patch, self.content[:HAVE])
        self.server.answer = to_range(lambda h, c: send(h, 416, b""))
        self.assert_range_then_whole()

    def test_206_with_a_wrong_start(self):
        self.write(self.patch, self.content[:HAVE])
        self.server.answer = to_range(lambda h, c: partial(h, c, start=HAVE + 1))
        self.assert_range_then_whole()

    def test_206_with_a_wrong_total(self):
        self.write(self.patch, self.content[:HAVE])
        self.server.answer = to_range(lambda h, c: partial(h, c, total=SIZE + 1))
        self.assert_range_then_whole()

    def test_206_with_a_content_encoding(self):
        self.write(self.patch, self.content[:HAVE])
        body = gzip.compress(self.content[HAVE:])
        self.server.answer = to_range(
            lambda h, c: partial(
                h, c, body=body, headers=[("Content-Encoding", "gzip")]
            )
        )
        self.assert_range_then_whole()

    def test_500_to_the_range_request_but_200_to_the_plain_one(self):
        self.write(self.patch, self.content[:HAVE])
        self.server.answer = to_range(status(500))
        self.assert_range_then_whole()

    def test_a_refetch_that_is_also_wrong_says_so_once(self):
        self.write(self.patch, os.urandom(HAVE))
        wrong = os.urandom(SIZE)
        self.server.files[f"/files/{self.data.hash.value}"] = wrong
        result = self.fetch()
        self.assertEqual(self.server.requests, [f"bytes={HAVE}-", None])
        self.assertIsNone(result.error)
        self.assertEqual(result.output, f"Checksum error for {self.path}\n")
        self.assertEqual(self.read(self.path), wrong)
        self.assertEqual(result.counted, SIZE)

    def assert_failed_and_kept(self, result, kept):
        self.assertIsNotNone(result.error)
        self.assertEqual(result.output, f"Checksum error for {self.path}\n")
        self.assertFalse(os.path.exists(self.path))
        self.assertEqual(self.read(self.patch), kept)

    def assert_server_that_only_fails(self, code):
        self.write(self.patch, self.content[:HAVE])
        self.server.answer = status(code)
        result = self.fetch()
        self.assertEqual(self.server.requests, [f"bytes={HAVE}-", None])
        self.assert_failed_and_kept(result, self.content[:HAVE])

    def test_500_to_everything_keeps_the_partial(self):
        self.assert_server_that_only_fails(500)

    def test_403_to_everything_keeps_the_partial(self):
        self.assert_server_that_only_fails(403)

    def test_an_error_with_no_partial_leaves_an_empty_one(self):
        self.server.answer = status(500)
        self.assert_failed_and_kept(self.fetch(), b"")

    def assert_cut_off_then_resumed(self, length):
        """A first run whose body stops in the middle, then a second run."""
        self.server.answer = lambda h, c: send(h, 200, c[: SIZE // 2], length=length)
        first = self.fetch()
        self.assertIsNotNone(first.error)
        self.assertEqual(first.output, f"Checksum error for {self.path}\n")
        self.assertFalse(os.path.exists(self.path))
        kept = self.read(self.patch)
        self.assertGreater(len(kept), 0)
        self.assertEqual(kept, self.content[: len(kept)])

        self.server.answer = honest
        self.server.requests = []
        second = self.fetch()
        self.assertEqual(self.server.requests, [f"bytes={len(kept)}-"])
        self.assert_right_file(second)
        self.assertEqual(second.counted, SIZE)

    def test_a_body_cut_off_is_continued_by_the_next_run(self):
        self.assert_cut_off_then_resumed(SIZE)

    def test_a_body_without_a_length_that_ends_early(self):
        self.assert_cut_off_then_resumed(None)

    def test_the_whole_path_counts_the_disk_and_ends_at_100(self):
        contents = [os.urandom(SIZE), os.urandom(SIZE), os.urandom(SIZE)]
        files = [
            self.serve(name, content)
            for name, content in zip(["whole", "partial", "missing"], contents)
        ]
        self.write(os.path.join(self.folder, "whole"), contents[0])
        self.write(os.path.join(self.folder, "partial.patch"), contents[1][:HAVE])
        total = sum(f.size for f in files)

        session = requests.Session()
        self.addCleanup(session.close)
        config = SimpleNamespace(
            get=lambda *args, **kwargs: None, write=lambda *args, **kwargs: None
        )
        library = SimpleNamespace(get_installed_game_info=lambda game_id: {})
        game = {"id": "entitlement", "product": {"id": "product", "title": "Game"}}
        manager = DownloadManager(
            config, library, SimpleNamespace(session=session), game
        )

        def get_manifest():
            manager.version = "1"
            manager.downloadUrl = self.url
            manager.protobuff_manifest = b""
            return SimpleNamespace(packages=[SimpleNamespace(files=files)])

        manager.get_manifest = get_manifest

        # The server sends no body before the first progress line is out.
        self.server.release = threading.Event()
        lines = []

        class Capture(logging.Handler):
            def emit(handler, record):
                line = record.getMessage()
                if "Progress:" in line:
                    lines.append(line)
                    self.server.release.set()

        logger = logging.getLogger("PROGRESS")
        capture = Capture()
        logger.addHandler(capture)
        self.addCleanup(logger.removeHandler, capture)
        self.addCleanup(logger.setLevel, logger.level)
        logger.setLevel(logging.INFO)

        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            manager.download(install_path=self.folder)
        manager.progress_bar.join(10)

        self.assertEqual(output.getvalue(), "")
        for name, content in zip(["whole", "partial", "missing"], contents):
            self.assertEqual(self.read(os.path.join(self.folder, name)), content)
        first = int(re.search(r"Progress: \S+ (-?[0-9]+)/", lines[0]).group(1))
        self.assertGreaterEqual(first, SIZE + HAVE)
        self.assertIn(f"Progress: 100.00 {total}/{total},", lines[-1])

    def test_the_eta_uses_only_the_bytes_of_this_run(self):
        clock = [0]
        with mock.patch.object(progress_module, "time", lambda: clock[0]):
            bar = ProgressBar(1000, "")
            bar.update_downloaded_size(900)
            clock[0] = 100
            bar.update_download_speed(5)
            clock[0] = 110
            bar.update_download_speed(5)
        lines = self.one_tick(bar, clock)
        self.assertIn("Progress: 91.00 910/1000,", lines[0])
        self.assertIn("ETA: 00:01:30", lines[0])

    def test_the_eta_never_has_three_digits_of_hours(self):
        clock = [0]
        with mock.patch.object(progress_module, "time", lambda: clock[0]):
            bar = ProgressBar(10**9, "")
            bar.update_download_speed(1)
        clock[0] = 100
        lines = self.one_tick(bar, clock)
        self.assertIn("ETA: 99:59:59", lines[0])


class ControlTests(Case):
    """What upstream's nile does right. These pass before and after."""

    def test_a_fresh_download(self):
        result = self.fetch()
        self.assertEqual(self.server.requests, [None])
        self.assertEqual(
            self.server.encodings,
            [requests.utils.default_headers()["Accept-Encoding"]],
        )
        self.assert_right_file(result)
        self.assertEqual(result.counted, SIZE)

    def test_200_to_the_range_request(self):
        self.write(self.patch, self.content[:HAVE])
        self.server.answer = whole
        result = self.fetch()
        self.assertEqual(len(self.server.requests), 1)
        self.assert_right_file(result)
        self.assertEqual(result.counted, SIZE)

    def test_a_partial_longer_than_the_file(self):
        self.write(self.patch, self.content + b"more")
        result = self.fetch()
        self.assertEqual(self.server.requests, [None])
        self.assert_right_file(result)

    def test_a_wrong_partial_of_the_full_size(self):
        self.write(self.patch, os.urandom(SIZE))
        result = self.fetch()
        self.assertEqual(self.server.requests, [None])
        self.assert_right_file(result)
        self.assertEqual(result.counted, SIZE)

    def test_a_file_fetched_whole_with_a_wrong_hash(self):
        wrong = os.urandom(SIZE)
        self.server.files[f"/files/{self.data.hash.value}"] = wrong
        result = self.fetch()
        self.assertEqual(self.server.requests, [None])
        self.assertIsNone(result.error)
        self.assertEqual(result.output, f"Checksum error for {self.path}\n")
        self.assertEqual(self.read(self.path), wrong)
        self.assertFalse(os.path.exists(self.patch))

    def test_a_whole_file_is_not_fetched_again(self):
        self.write(self.path, self.content)
        result = self.fetch()
        self.assertEqual(self.server.requests, [])
        self.assert_right_file(result)

    def test_every_line_of_a_tick_is_one_gamelib_reads(self):
        clock = [0]
        with mock.patch.object(progress_module, "time", lambda: clock[0]):
            bar = ProgressBar(5 * 1024 * 1024, "")
            bar.update_download_speed(1024 * 1024)
            bar.update_bytes_written(1024 * 1024)
        clock[0] = 1
        lines = self.one_tick(bar, clock)
        self.assertEqual(len(lines), 4)
        for pattern in GAMELIB_PATTERNS:
            matches = [line for line in lines if re.search(pattern, line)]
            self.assertEqual(len(matches), 1, pattern)


if __name__ == "__main__":
    unittest.main(verbosity=2)
