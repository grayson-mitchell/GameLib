"""Tests of the patched legendary's download manager, with its real processes,
against a real HTTP server on 127.0.0.1.

Usage: PYTHONPATH=<legendary source folder> python test_resume.py

build.py runs this with the locked packages, on the patched source, and with
--unpatched on upstream's, where every test of ResumeTests must fail and every
test of ControlTests must pass.

A download runs in a process of its own (this file with --download), because a
stop is a kill of that process and its children, as GameLib's Pause does it.
multiprocessing imports this file in the children too, so what the tests change
in legendary (`apply_changes`) is done on import.
"""

import errno
import hashlib
import json
import logging
import logging.handlers
import multiprocessing
import os
import random
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from types import SimpleNamespace

sys.dont_write_bytecode = True
os.environ["NO_PROXY"] = os.environ["no_proxy"] = "127.0.0.1"

from legendary.downloader.mp import workers  # noqa: E402
from legendary.downloader.mp.manager import DLManager  # noqa: E402
from legendary.models.chunk import Chunk  # noqa: E402
from legendary.models.manifest import (  # noqa: E402
    CDL,
    FML,
    ChunkInfo,
    ChunkPart,
    FileManifest,
    Manifest,
)

try:
    from legendary.downloader.mp import partial
except ImportError:
    partial = None  # upstream's source

MIB = 1024 * 1024
APP = "app"

# The lines GameLib reads (src-tauri/crates/gamelib-core/src/helper_output.rs).
WRITE_FAILED = r"(?m)^\[DLManager\] CRITICAL: Writing for .* failed!$"
DISK_FULL = r"(?m)^\[FileWorker\] WARNING: .*OSError\(28,"
DOWNLOADED = "[DLManager] INFO: All done! Download manager quitting"


def apply_changes():
    """Changes in legendary for a test, in each of its processes."""
    if partial and "TEST_STRETCH" in os.environ:
        # a stretch for every chunk, so that what is journaled is exact
        partial.MAX_SECONDS = 0
    if "TEST_DISK_SPACE" in os.environ:
        left = [int(os.environ["TEST_DISK_SPACE"])]

        class FullDisk:
            def __init__(self, file):
                self.file = file

            def write(self, data):
                if len(data) > left[0]:
                    # a full disk takes what still fits
                    self.file.write(data[: left[0]])
                    left[0] = 0
                    raise OSError(errno.ENOSPC, "No space left on device")
                left[0] -= len(data)
                return self.file.write(data)

            def __getattr__(self, name):
                return getattr(self.file, name)

        def opening(path, mode="r", **options):
            file = open(path, mode, **options)
            return FullDisk(file) if mode in ("wb", "r+b") else file

        workers.open = opening


apply_changes()


# --- The game --------------------------------------------------------------


def make_chunk(number):
    """Chunk `number`: 1 MiB that only depends on the number."""
    chunk = Chunk()
    chunk.guid = (1, 2, 3, number)
    chunk._data = random.Random(number).randbytes(MIB)
    chunk.sha_hash = hashlib.sha1(chunk._data).digest()
    chunk.hash = number
    chunk.hash_type = 0x2
    return chunk


def chunk_info(number):
    info = ChunkInfo()
    info.guid = (1, 2, 3, number)
    info.hash = number
    info.group_num = 0
    info.window_size = MIB
    info.file_size = MIB
    return info


# {file: [(chunk, offset, size), ...]}. The big file starts and ends inside a
# chunk, and has one chunk in common with the last file.
BIG = [(10, 1000, MIB - 1000)] + [(n, 0, MIB) for n in range(11, 21)] + [(21, 0, 777)]
GAME = {
    "a.txt": [(1, 0, 500)],
    "Data/big.pak": BIG,
    "z.bin": [(12, 5, 100), (30, 0, MIB)],
}
# An old version, with two of the big file's chunks at other places
OLD_GAME = {"a.txt": GAME["a.txt"], "Data/big.pak": [(40, 0, 99), BIG[9], BIG[2]]}


def contents(parts):
    return b"".join(make_chunk(n).data[start : start + size] for n, start, size in parts)


def make_manifest(game):
    manifest = Manifest()
    manifest.chunk_data_list = CDL()
    manifest.file_manifest_list = FML()
    numbers = sorted({part[0] for parts in game.values() for part in parts})
    manifest.chunk_data_list.elements = [chunk_info(n) for n in numbers]
    for name, parts in game.items():
        file = FileManifest()
        file.filename = name
        file.chunk_parts = [ChunkPart((1, 2, 3, n), o, s) for n, o, s in parts]
        file.file_size = sum(size for _, _, size in parts)
        file.hash = hashlib.sha1(contents(parts)).digest()
        manifest.file_manifest_list.elements.append(file)
    return manifest


def big_ends():
    """Where each part of the big file ends."""
    ends, end = [], 0
    for _, _, size in BIG:
        end += size
        ends.append(end)
    return ends


# --- One download ----------------------------------------------------------


def download(folder, url, update):
    """What legendary's install command does with its download manager."""
    queue = multiprocessing.Queue(-1)
    printer = logging.StreamHandler(sys.stderr)
    printer.setFormatter(logging.Formatter("[%(name)s] %(levelname)s: %(message)s"))
    listener = logging.handlers.QueueListener(queue, printer)
    listener.start()
    logging.getLogger().setLevel(logging.INFO)
    logging.getLogger().addHandler(printer)

    manager = DLManager(
        os.path.join(folder, "game"),
        url,
        {},
        resume_file=os.path.join(folder, f"{APP}.resume"),
        max_workers=2,
        update_interval=0.05,
        max_shared_memory=64 * MIB,
    )
    old_manifest = make_manifest(OLD_GAME) if update else None
    analysis = manager.run_analysis(make_manifest(GAME), old_manifest)
    print(
        json.dumps({"dl_size": analysis.dl_size, "space": analysis.disk_space_delta}),
        flush=True,
    )
    manager.logging_queue = queue
    manager.start()
    manager.join()
    listener.stop()
    sys.exit(manager.exitcode)


# --- The server ------------------------------------------------------------


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        number = int(re.search(r"([0-9A-F]{8})\.chunk$", self.path).group(1), 16)
        with self.server.lock:
            self.server.chunks.append(number)
            held = number in self.server.held
        if held:
            self.server.release.wait(60)
            return
        body = make_chunk(number).write(compress=False)
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


class Server(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self):
        super().__init__(("127.0.0.1", 0), Handler)
        self.lock = threading.Lock()
        self.release = threading.Event()
        self.chunks = []
        self.held = set()

    def handle_error(self, request, client_address):
        pass  # a killed download closes its connections


# --- The tests -------------------------------------------------------------


class Case(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = folder.name
        self.resume = os.path.join(self.folder, f"{APP}.resume")
        self.journal = f"{self.resume}.partial"
        os.mkdir(os.path.join(self.folder, "game"))

        self.server = Server()
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        self.addCleanup(self.server.release.set)

    def path(self, name):
        return os.path.join(self.folder, "game", *name.split("/"))

    def read(self, name):
        with open(self.path(name), "rb") as file:
            return file.read()

    def write(self, name, content):
        os.makedirs(os.path.dirname(self.path(name)), exist_ok=True)
        with open(self.path(name), "wb") as file:
            file.write(content)

    def start(self, update=False, **changes):
        env = dict(os.environ, TEST_STRETCH="1", PYTHONUNBUFFERED="1", **changes)
        url = f"http://127.0.0.1:{self.server.server_address[1]}"
        command = [sys.executable, os.path.abspath(__file__), "--download"]
        output = tempfile.TemporaryFile("w+", encoding="utf-8")
        self.addCleanup(output.close)
        process = subprocess.Popen(
            command + [self.folder, url, "update" if update else "install"],
            env=env,
            stdout=output,
            stderr=subprocess.STDOUT,
            start_new_session=os.name != "nt",
        )
        process.output = output
        self.addCleanup(self.kill, process)
        return process

    def kill(self, process):
        """Ends the download and its children, with no warning."""
        if os.name == "nt":
            if process.poll() is None:
                subprocess.run(
                    ["taskkill", "/F", "/T", "/PID", str(process.pid)],
                    capture_output=True,
                )
        else:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        process.wait(30)

    def run_to_end(self, **options):
        self.server.held = set()
        self.server.chunks = []
        started = time.monotonic()
        process = self.start(**options)
        process.wait(60)
        process.output.seek(0)
        text = process.output.read()
        found = re.search(r'(?m)^\{"dl_size".*\}$', text)
        self.assertIsNotNone(found, text)
        return SimpleNamespace(
            status=process.returncode,
            text=text,
            chunks=sorted(self.server.chunks),
            seconds=time.monotonic() - started,
            **json.loads(found.group()),
        )

    def stop_in_big_file(self, chunk, written_as="Data/big.pak", **options):
        """Runs a download that gets no further than `chunk`, and kills it.
        Returns how much of the big file is there."""
        self.server.held = set(range(chunk, 40))
        size = big_ends()[chunk - 11]
        process = self.start(**options)
        deadline = time.monotonic() + 60
        while time.monotonic() < deadline:
            # Nothing that is in the writer's buffer counts
            path = self.path(written_as)
            if os.path.exists(path) and os.path.getsize(path) >= size - 8192:
                time.sleep(0.5)
                break
            self.assertIsNone(process.poll())
            time.sleep(0.05)
        else:
            self.fail("The download did not get to the chunk")
        self.kill(process)
        return size

    def assert_done(self, result):
        self.assertEqual(result.status, 0, result.text)
        self.assertIn(DOWNLOADED, result.text)
        self.assertNotIn("Traceback", result.text)
        for name, parts in GAME.items():
            self.assertEqual(self.read(name), contents(parts), name)
        found = sorted(
            os.path.relpath(os.path.join(at, name), self.path("")).replace("\\", "/")
            for at, _, names in os.walk(self.path(""))
            for name in names
        )
        self.assertEqual(found, sorted(GAME))
        self.assertFalse(os.path.exists(self.resume))
        self.assertFalse(os.path.exists(self.journal))


class ResumeTests(Case):
    """What upstream's legendary does not do. Each of these fails on 0.21.0."""

    def test_a_stopped_download_goes_on_inside_the_file(self):
        size = self.stop_in_big_file(16)
        result = self.run_to_end()
        # 12 is there in the big file, but the last file needs a part of it
        self.assertEqual(result.chunks, [12, 16, 17, 18, 19, 20, 21, 30])
        self.assertEqual(result.dl_size, 8 * MIB)
        total = sum(part[2] for name in GAME for part in GAME[name])
        self.assertEqual(result.space, total - size - 500)
        self.assert_done(result)

    def test_a_download_stopped_twice(self):
        self.stop_in_big_file(14)
        self.stop_in_big_file(18)
        result = self.run_to_end()
        self.assertEqual(result.chunks, [12, 18, 19, 20, 21, 30])
        self.assert_done(result)

    def test_it_goes_on_before_the_first_byte_that_is_wrong(self):
        self.stop_in_big_file(18)
        content = bytearray(self.read("Data/big.pak"))
        content[big_ends()[3] + 5] ^= 1
        self.write("Data/big.pak", content)
        result = self.run_to_end()
        self.assertEqual(result.chunks, [12, *range(14, 22), 30])
        self.assert_done(result)

    def test_a_file_cut_short(self):
        self.stop_in_big_file(18)
        self.write("Data/big.pak", self.read("Data/big.pak")[: big_ends()[3] + 5])
        result = self.run_to_end()
        self.assertEqual(result.chunks, [12, *range(14, 22), 30])
        self.assert_done(result)

    def test_a_journal_line_cut_short(self):
        self.stop_in_big_file(18)
        with open(self.journal, "r+b") as file:
            file.truncate(os.path.getsize(self.journal) - 10)
        self.stop_in_big_file(19)
        result = self.run_to_end()
        self.assertEqual(result.chunks, [12, 19, 20, 21, 30])
        self.assert_done(result)

    def test_a_whole_file_that_was_not_closed(self):
        content = contents(BIG)
        self.write("Data/big.pak", content)
        file_hash, start = hashlib.sha1(content).hexdigest(), 0
        with open(self.journal, "w", encoding="utf-8") as file:
            for end in big_ends():
                sha1 = hashlib.sha1(content[start:end]).hexdigest()
                line = ["Data/big.pak", file_hash, start, end, sha1]
                file.write("\n" + json.dumps(line))
                start = end
        result = self.run_to_end()
        # never nothing to do: legendary would not record the game as installed
        self.assertEqual(result.chunks, [1, 12, 21, 30])
        self.assert_done(result)

    def test_an_update_goes_on_inside_the_new_file(self):
        for name, parts in OLD_GAME.items():
            self.write(name, contents(parts))
        # chunks 12 and 19 come from the old file
        self.stop_in_big_file(16, "Data/big.pak.tmp", update=True)
        self.assertEqual(self.read("Data/big.pak"), contents(OLD_GAME["Data/big.pak"]))
        result = self.run_to_end(update=True)
        self.assertEqual(result.chunks, [12, 16, 17, 18, 20, 21, 30])
        self.assert_done(result)

    def test_a_full_disk_stops_the_download_and_keeps_what_is_there(self):
        full = self.run_to_end(TEST_DISK_SPACE=str(500 + big_ends()[4] + 1000))
        self.assertEqual(full.status, 1, full.text)
        self.assertEqual(len(re.findall(WRITE_FAILED, full.text)), 1, full.text)
        self.assertEqual(len(re.findall(DISK_FULL, full.text)), 1, full.text)
        self.assertNotIn(DOWNLOADED, full.text)
        self.assertNotIn("Traceback", full.text)
        self.assertLess(full.seconds, 25)
        with open(self.resume, encoding="utf-8") as file:
            listed = [line.strip().partition(":")[2] for line in file]
        self.assertEqual(listed, ["a.txt"])

        result = self.run_to_end()
        self.assertEqual(result.chunks, [12, *range(15, 22), 30])
        self.assert_done(result)


class ControlTests(Case):
    """What upstream's legendary does right. These pass before and after."""

    def test_a_fresh_download(self):
        result = self.run_to_end()
        self.assertEqual(result.chunks, [1, *range(10, 22), 30])
        self.assert_done(result)

    def test_an_update(self):
        for name, parts in OLD_GAME.items():
            self.write(name, contents(parts))
        result = self.run_to_end(update=True)
        self.assertEqual(result.chunks, [10, 11, *range(12, 19), 20, 21, 30])
        self.assert_done(result)

    def test_a_half_written_file_with_no_journal_starts_again(self):
        self.write("Data/big.pak", contents(BIG)[: 3 * MIB])
        result = self.run_to_end()
        self.assertEqual(result.chunks, [1, *range(10, 22), 30])
        self.assert_done(result)

    def test_a_journal_of_another_version_is_not_used(self):
        content = contents(BIG)[: big_ends()[2]]
        self.write("Data/big.pak", content)
        sha1 = hashlib.sha1(content).hexdigest()
        with open(self.journal, "w", encoding="utf-8") as file:
            line = ["Data/big.pak", "0" * 40, 0, len(content), sha1]
            file.write("\n" + json.dumps(line))
        result = self.run_to_end()
        self.assertEqual(result.chunks, [1, *range(10, 22), 30])
        if partial:
            self.assert_done(result)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--download"]:
        download(sys.argv[2], sys.argv[3], sys.argv[4] == "update")
    else:
        unittest.main(verbosity=2)
