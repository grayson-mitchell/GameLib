"""Tests of the patched gogdl's download manager, with its real processes,
against a real HTTP server on 127.0.0.1.

Usage: PYTHONPATH=<gogdl source folder> python test_resume.py

build.py runs this with the locked packages, on the patched source, and with
--unpatched on upstream's, where every test of ResumeTests and SetupFileTests
must fail and every test of ControlTests must pass.

A download runs in a process of its own (this file with --download), because a
stop is a kill of that process and its children, as GameLib's Pause does it.
multiprocessing imports this file in the children too, so what the tests change
in gogdl (`apply_changes`) is done on import.
"""

import errno
import functools
import hashlib
import json
import logging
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
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from types import SimpleNamespace
from unittest import mock

sys.dont_write_bytecode = True
os.environ["NO_PROXY"] = os.environ["no_proxy"] = "127.0.0.1"

import gogdl  # noqa: E402
from gogdl.dl.managers import v1 as manager_v1, v2 as manager_v2  # noqa: E402
from gogdl.dl.managers.task_executor import ExecutingManager  # noqa: E402
from gogdl.dl.objects import generic, linux, v1, v2  # noqa: E402
from gogdl.dl.workers import task_executor as workers  # noqa: E402

try:
    from gogdl.dl import partial
except ImportError:
    partial = None  # upstream's source

MIB = 1024 * 1024
FIXTURES = os.path.join(os.path.dirname(gogdl.__file__), "..", "tests", "fixtures")

# The lines GameLib reads (src-tauri/crates/gamelib-core/src/helper_output.rs and
# gamelib-gog/src/parse/progress.rs).
WRITE_FAILED = "[TASK_EXEC] CRITICAL: Task writer failed"
DISK_FULL = "Writer exception [Errno 28]"
CONTINUING = "Attempting to continue the download"


def apply_changes():
    """Changes in gogdl for a test, in each of its processes."""
    if partial and "TEST_STRETCH" in os.environ:
        # 0: a stretch for every chunk, so that what is journaled is exact
        partial.MAX_SECONDS = float(os.environ["TEST_STRETCH"])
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

            def __enter__(self):
                return self

            def __exit__(self, *_):
                self.file.close()

            def __getattr__(self, name):
                return getattr(self.file, name)

        def opening(path, mode="r", **options):
            file = open(path, mode, **options)
            return FullDisk(file) if mode in ("wb", "r+b") else file

        workers.open = opening
    if "TEST_KEEP_CACHE" in os.environ:
        # as after a kill, which leaves the writer no time to remove it
        workers.shutil = SimpleNamespace(rmtree=lambda *args, **options: None)


apply_changes()


# --- The games -------------------------------------------------------------


@functools.lru_cache(maxsize=None)
def chunk_data(number):
    return random.Random(number).randbytes(MIB)


@functools.lru_cache(maxsize=None)
def compressed(data):
    return zlib.compress(data, 0)


def make_chunks(pieces):
    return [
        {
            "md5": hashlib.md5(piece).hexdigest(),
            "compressedMd5": hashlib.md5(compressed(piece)).hexdigest(),
            "size": len(piece),
            "compressedSize": len(compressed(piece)),
        }
        for piece in pieces
    ]


# Generation 2, {file: chunks}. The big file has one chunk in common with the last one.
GAME = {"a.txt": [1], "Data/big.pak": list(range(10, 22)), "z.bin": [12, 30]}
# An old version, with two of the big file's chunks at other places
OLD_GAME = {"a.txt": [1], "Data/big.pak": [40, 19, 12]}

# Generation 1: ranges of one big file. And a small file that Windows needs (generation 2).
BIG_SIZE = 45 * MIB
V1_START = 1000

# Patches: a small one of gogdl's own tests, cut in chunks
DELTA_PIECE = 200


def depot_file(name, pieces, **more):
    return v2.DepotFile({"path": name, "chunks": make_chunks(pieces), **more}, "game")


@functools.lru_cache(maxsize=None)
def big_data():
    return random.Random(0).randbytes(BIG_SIZE)


def deflate(data):
    packer = zlib.compressobj(0, zlib.DEFLATED, -15)
    return packer.compress(data) + packer.flush()


def fixture(name):
    with open(os.path.join(FIXTURES, name), "rb") as file:
        return file.read()


def delta_pieces():
    delta = fixture("delta.bin")
    return [delta[at : at + DELTA_PIECE] for at in range(0, len(delta), DELTA_PIECE)]


@functools.lru_cache(maxsize=None)
def blob(game):
    """What the one file holds that parts are asked from."""
    if game == "linux":
        return bytes(V1_START) + deflate(big_data()) + b"plain file"
    return bytes(V1_START) + big_data()


def make_diff(game, folder):
    diff = generic.BaseDiff()
    new = {n: depot_file(n, map(chunk_data, parts)) for n, parts in GAME.items()}
    if game == "v2":
        diff.new = list(new.values())
    elif game == "update":
        pieces = map(chunk_data, OLD_GAME["Data/big.pak"])
        old = depot_file("Data/big.pak", pieces)
        diff.changed = [v2.FileDiff.compare(new["Data/big.pak"], old)]
        diff.redist = [new["z.bin"]]  # these come last
    elif game == "patch":
        patch = v2.FilePatchDiff(
            {
                "md5_source": "",
                "md5_target": "",
                "path_source": "old.bin",
                "path_target": "old.bin",
                "md5": "",
                "chunks": make_chunks(delta_pieces()),
            }
        )
        patch.old_file = depot_file("old.bin", [fixture("source.bin")])
        patch.new_file = depot_file("old.bin", [fixture("target.bin")])
        diff.changed = [patch]
    elif game == "v1":
        big = {"path": "/big.pak", "size": BIG_SIZE, "offset": V1_START, "hash": "b1"}
        diff.new = [v1.File(big, "game")]
        diff.redist = [depot_file("redist/a.txt", [chunk_data(1)])]
    elif game == "linux":
        data, packed = big_data(), deflate(big_data())
        end = V1_START + len(packed)
        path = os.path.join(folder, "game", "big.pak")
        small = os.path.join(folder, "game", "start.sh")
        diff.new = [
            linux.LinuxFile(
                "game", path, 8, V1_START, len(packed), len(data), 123, False
            ),
            linux.LinuxFile("game", small, 0, end, 10, 10, 456, True),
        ]
        diff.redist = [depot_file("redist/a.txt", [chunk_data(1)])]
    return diff


def expected_files(game):
    if game == "v2":
        return {n: b"".join(map(chunk_data, parts)) for n, parts in GAME.items()}
    if game == "update":
        return dict(expected_files("v2"), **{"a.txt": chunk_data(1)})
    if game == "patch":
        return {"old.bin": fixture("target.bin")}
    files = {"big.pak": big_data(), "redist/a.txt": chunk_data(1)}
    return dict(files, **{"start.sh": b"plain file"}) if game == "linux" else files


# --- One download ----------------------------------------------------------


def download(folder, url, game):
    """What gogdl's download command does with its download manager."""
    logging.basicConfig(
        format="[%(name)s] %(levelname)s: %(message)s", level=logging.INFO
    )
    path = os.path.join(folder, "game")
    if game in ("v1", "linux"):
        links = f"{url}/{game}"
    else:
        links = [{"url_format": "{base}{path}", "parameters": {"base": url, "path": ""}}]
    redist = [{"url": url, "url_format": "{base}{path}"}]
    redist[0]["parameters"] = {"base": url, "path": ""}
    secure_links = {"game": links, "game_patch": links, "redist": redist}
    diff = make_diff(game, folder)
    for file in diff.redist:
        file.product_id = "redist"
    support = os.path.join(folder, "support")
    manager = ExecutingManager(None, 2, path, support, diff, secure_links)
    print("enough space:", manager.setup(), flush=True)
    print(json.dumps({"to_write": manager.disk_size}), flush=True)

    if "TEST_STOP_FILE" in os.environ:

        def stop_when_asked():
            while not os.path.exists(os.environ["TEST_STOP_FILE"]):
                time.sleep(0.05)
            signal.raise_signal(signal.SIGTERM)

        threading.Thread(target=stop_when_asked, daemon=True).start()
    manager.run()


# --- The server ------------------------------------------------------------


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        game = self.path.strip("/")
        if game in ("v1", "linux"):
            first, last = re.findall(r"\d+", self.headers["Range"])
            what, body = int(first), blob(game)[int(first) : int(last) + 1]
        else:
            what, body = self.server.chunks[game.rpartition("/")[2]]
        with self.server.lock:
            self.server.asked.append(what)
            held = self.server.held is not None and what >= self.server.held
        if held:
            self.server.release.wait(60)
            return
        self.send_response(206 if "Range" in self.headers else 200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


class Server(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, game):
        super().__init__(("127.0.0.1", 0), Handler)
        self.lock = threading.Lock()
        self.release = threading.Event()
        self.asked = []
        self.held = None
        if game == "patch":
            numbered = list(enumerate(delta_pieces()))
        else:
            numbers = {1, *(n for parts in GAME.values() for n in parts)}
            numbered = [(n, chunk_data(n)) for n in numbers]
        self.chunks = {
            hashlib.md5(compressed(data)).hexdigest(): (number, compressed(data))
            for number, data in numbered
        }

    def handle_error(self, request, client_address):
        pass  # a killed download closes its connections


# --- The tests -------------------------------------------------------------


class Case(unittest.TestCase):
    def set_up(self, game):
        self.game = game
        folder = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(folder.cleanup)
        self.folder = folder.name
        self.resume = self.path(".gogdl-resume")
        self.journal = f"{self.resume}.partial"
        os.mkdir(self.path(""))

        self.server = Server(game)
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

    def write_old_game(self):
        for name, parts in OLD_GAME.items():
            self.write(name, b"".join(map(chunk_data, parts)))

    def start(self, **changes):
        env = dict(os.environ, TEST_STRETCH="0", PYTHONUNBUFFERED="1")
        env.update(changes)
        url = f"http://127.0.0.1:{self.server.server_address[1]}"
        command = [sys.executable, os.path.abspath(__file__), "--download"]
        output = tempfile.TemporaryFile("w+", encoding="utf-8")
        self.addCleanup(output.close)
        process = subprocess.Popen(
            command + [self.folder, url, self.game],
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

    def text_of(self, process):
        process.output.seek(0)
        return process.output.read()

    def run_to_end(self, **changes):
        self.server.held = None
        self.server.asked = []
        started = time.monotonic()
        process = self.start(**changes)
        process.wait(60)
        text = self.text_of(process)
        found = re.search(r'(?m)^\{"to_write".*\}$', text)
        self.assertIsNotNone(found, text)
        # the lines with what is left to download, and the space it needs
        left, space = re.findall(r"(?m)^\(.*\) (-?\d+)\s*$", text)
        return SimpleNamespace(
            status=process.returncode,
            text=text,
            asked=sorted(self.server.asked),
            seconds=time.monotonic() - started,
            left=int(left),
            space=int(space),
            **json.loads(found.group()),
        )

    def journaled(self):
        try:
            with open(self.journal, encoding="utf-8") as file:
                return json.loads(file.read().rpartition("\n")[2])[3]
        except (OSError, ValueError):
            return 0

    def wait_for(self, process, written_as, size, journal=True):
        """Waits until `size` bytes of a file are there."""
        deadline = time.monotonic() + 40
        while time.monotonic() < deadline:
            # Nothing that is in the writer's buffer counts
            path = self.path(written_as)
            if os.path.exists(path) and os.path.getsize(path) >= size - 8192:
                if not partial or not journal:
                    time.sleep(0.5)
                    return
                if self.journaled() >= size:
                    return
            self.assertIsNone(process.poll(), self.text_of(process))
            time.sleep(0.05)
        self.fail("The download did not get there: " + self.text_of(process))

    def stop_in_big_file(self, chunk, written_as="Data/big.pak"):
        """Runs a download that gets no further than `chunk`, and kills it."""
        self.server.held = chunk
        process = self.start()
        self.wait_for(process, written_as, (chunk - 10) * MIB)
        self.kill(process)

    def assert_done(self, result):
        self.assertEqual(result.status, 0, result.text)
        self.assertNotIn("Traceback", result.text)
        self.assertNotIn("CRITICAL", result.text)
        files = expected_files(self.game)
        for name, content in files.items():
            self.assertTrue(self.read(name) == content, f"{name} is wrong")
        found = sorted(
            os.path.relpath(os.path.join(at, name), self.path("")).replace("\\", "/")
            for at, _, names in os.walk(self.path(""))
            for name in names
        )
        # neither list, and no .tmp, .delta or cache
        self.assertEqual(found, sorted(files))


# What GOG packed, and what may be there after the setup ran
PACKED = {
    "unins000.dat": b"D:\\Games\\GOG_games",
    "Launch Game.lnk": b"D:\\Games\\GOG_games",
    "game.exe": b"game",
    "Data/Extra.lnk": b"a file of the game",
}


def verify(generation, there, support=()):
    """Runs the repair of one generation's manager over a game that has the files
    `there`, with no network. Returns the names it downloads again, or None when
    it says that all is good."""
    module, objects = {1: (manager_v1, v1), 2: (manager_v2, v2)}[generation]
    diff = objects.ManifestDiff()
    for name, content in PACKED.items():
        if generation == 1:
            data = {"path": f"/{name}", "size": len(content)}
            data.update(hash=hashlib.md5(content).hexdigest(), support=name in support)
            diff.new.append(v1.File(data, "game"))
        else:
            flags = ["support"] if name in support else []
            diff.new.append(depot_file(name, [content], flags=flags))

    with tempfile.TemporaryDirectory() as folder:
        for name, content in there.items():
            at = os.path.join(folder, "support", "game") if name in support else folder
            path = os.path.join(at, *name.split("/"))
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "wb") as file:
                file.write(content)
        with open(os.path.join(folder, "game-id"), "w") as file:
            file.write("{}")  # the manifest of the installed game
        manager = object.__new__(module.Manager)
        manager.__dict__.update(
            game_id="game-id",
            path=folder,
            # generation 1 has no folder of its own for each product in it
            support=os.path.join(folder, "support", *["game"] * (generation == 1)),
            platform="windows",
            arguments=SimpleNamespace(workers_count=1),
            allowed_threads=1,
            api_handler=None,
            dlc_only=False,
            is_verifying=True,
            logger=logging.getLogger("test"),
        )
        # An executor that has no space ends the repair before any download
        executor = mock.Mock()
        executor.return_value.setup.return_value = False
        # where the module has DependenciesManager from
        holder = module if generation == 1 else module.dependencies
        with (
            mock.patch.object(module, "ExecutingManager", executor),
            mock.patch.object(module.constants, "MANIFESTS_DIR", folder),
            mock.patch.object(module.dl_utils, "create_manifest_class"),
            mock.patch.object(module.dl_utils, "get_secure_link"),
            mock.patch.object(module.dl_utils, "get_dependency_link"),
            mock.patch.object(objects.ManifestDiff, "compare", return_value=diff),
            mock.patch.object(holder, "DependenciesManager") as redist,
            mock.patch("builtins.print"),
        ):
            manifest = module.dl_utils.create_manifest_class.return_value
            manifest.dlcs = []
            manifest.dependencies = []
            manifest.data = {"product": {"timestamp": 1}}
            redist.return_value.get.return_value = []
            try:
                manager.download()
            except SystemExit:
                pass
        if not executor.called:
            return None
        again = executor.call_args.args[4].new
        return sorted(file.path.replace(os.sep, "/") for file in again)


class SetupFileTests(unittest.TestCase):
    """Upstream's repair puts back what the setup changed. Each fails on 1.4.1."""

    def test_what_the_setup_wrote_is_no_damage(self):
        written = dict(PACKED)
        written["unins000.dat"] = written["Launch Game.lnk"] = b"C:\\Games\\Game"
        for generation in (1, 2):
            with self.subTest(generation=generation):
                self.assertIsNone(verify(generation, written))

    def test_only_the_damaged_file_is_repaired(self):
        written = dict(PACKED, **{"unins000.dat": b"C:\\Games", "game.exe": b"gane"})
        for generation in (1, 2):
            with self.subTest(generation=generation):
                self.assertEqual(verify(generation, written), ["game.exe"])


class ResumeTests(Case):
    """What upstream's gogdl does not do. Each of these fails on 1.4.1."""

    def test_a_stopped_download_goes_on_inside_the_file(self):
        self.set_up("v2")
        self.stop_in_big_file(16)
        result = self.run_to_end()
        # the last file needs 12 too, which a kill leaves in the cache
        self.assertEqual(result.asked, [16, 17, 18, 19, 20, 21, 30])
        self.assertEqual(result.to_write, 8 * MIB)
        # what is in the cache has its space already
        self.assertEqual(result.space, 7 * MIB)
        self.assertIn(CONTINUING, result.text)
        self.assert_done(result)

    def test_a_download_stopped_twice(self):
        self.set_up("v2")
        self.stop_in_big_file(14)
        self.stop_in_big_file(18)
        result = self.run_to_end()
        self.assertEqual(result.asked, [18, 19, 20, 21, 30])
        self.assert_done(result)

    def test_it_goes_on_before_the_first_byte_that_is_wrong(self):
        self.set_up("v2")
        self.stop_in_big_file(18)
        content = bytearray(self.read("Data/big.pak"))
        content[4 * MIB + 5] ^= 1
        self.write("Data/big.pak", content)
        result = self.run_to_end()
        self.assertEqual(result.asked, [*range(14, 22), 30])
        self.assert_done(result)

    def test_a_file_cut_short(self):
        self.set_up("v2")
        self.stop_in_big_file(18)
        self.write("Data/big.pak", self.read("Data/big.pak")[: 4 * MIB + 5])
        result = self.run_to_end()
        self.assertEqual(result.asked, [*range(14, 22), 30])
        self.assert_done(result)

    def test_a_journal_line_cut_short(self):
        self.set_up("v2")
        self.stop_in_big_file(18)
        with open(self.journal, "r+b") as file:
            file.truncate(os.path.getsize(self.journal) - 10)
        self.stop_in_big_file(19)
        result = self.run_to_end()
        self.assertEqual(result.asked, [19, 20, 21, 30])
        self.assert_done(result)

    def test_an_update_goes_on_inside_the_new_file(self):
        self.set_up("update")
        self.write_old_game()
        # chunks 12 and 19 come from the old file
        self.stop_in_big_file(16, "Data/big.pak.tmp")
        old = b"".join(map(chunk_data, OLD_GAME["Data/big.pak"]))
        self.assertTrue(self.read("Data/big.pak") == old)
        result = self.run_to_end()
        self.assertEqual(result.asked, [12, 16, 17, 18, 20, 21, 30])
        self.assert_done(result)

    def test_a_patch_goes_on_inside_its_download(self):
        self.set_up("patch")
        self.write("old.bin", fixture("source.bin"))
        last = len(delta_pieces()) - 1
        self.assertGreater(last, 1)
        self.server.held = last
        process = self.start()
        self.wait_for(process, "old.bin.delta", last * DELTA_PIECE)
        self.kill(process)
        result = self.run_to_end()
        self.assertEqual(result.asked, [last])
        self.assert_done(result)

    def test_generation_1_goes_on_at_the_byte(self):
        self.set_up("v1")
        self.server.held = V1_START + 20 * MIB
        process = self.start()
        self.wait_for(process, "big.pak", 20 * MIB)
        self.kill(process)
        # no file is finished, so there is only the journal
        self.assertFalse(os.path.exists(self.resume))
        result = self.run_to_end()
        parts = [V1_START + at * MIB for at in (20, 30, 40)]
        self.assertEqual(result.asked, [1, *parts])
        self.assertEqual(result.to_write, 26 * MIB)
        self.assertEqual(result.space, 25 * MIB)
        self.assertIn(CONTINUING, result.text)
        self.assert_done(result)

    def test_a_linux_game_goes_on_at_the_byte(self):
        self.set_up("linux")
        self.server.held = V1_START + 20 * MIB
        process = self.start()
        self.wait_for(process, "big.pak.tmp", 20 * MIB)
        self.kill(process)
        result = self.run_to_end()
        parts = [V1_START + at * MIB for at in (20, 30, 40)]
        plain = V1_START + len(deflate(big_data()))
        self.assertEqual(result.asked, [1, *parts, plain])
        self.assert_done(result)

    def test_a_linux_file_that_was_not_unpacked_yet(self):
        self.set_up("linux")
        packed = deflate(big_data())
        self.write("big.pak.tmp", packed)
        name = f":{self.path('big.pak')}.tmp"
        content = f"123:{BIG_SIZE}:{len(packed)}"
        sha1 = hashlib.sha1(packed).hexdigest()
        with open(self.journal, "w", encoding="utf-8") as file:
            file.write("\n" + json.dumps([name, content, 0, len(packed), sha1]))
        result = self.run_to_end()
        self.assertEqual(result.asked, [1, V1_START + len(packed)])
        self.assert_done(result)

    def test_a_stop_that_gogdl_is_told_of_keeps_the_last_stretch(self):
        self.set_up("v2")
        stop = os.path.join(self.folder, "stop")
        self.server.held = 16
        # no stretch ends before the stop
        process = self.start(TEST_STRETCH="1000", TEST_STOP_FILE=stop)
        self.wait_for(process, "Data/big.pak", 6 * MIB, journal=False)
        open(stop, "w").close()
        self.server.release.set()
        process.wait(40)
        result = self.run_to_end()
        # such a stop removes the cache, so 12 is needed again
        self.assertEqual(result.asked, [12, 16, 17, 18, 19, 20, 21, 30])
        self.assert_done(result)

    def test_a_full_disk_keeps_what_is_there(self):
        self.set_up("v2")
        # the first file, five chunks, and 12 that is also kept for the last file
        full = self.run_to_end(TEST_DISK_SPACE=str(7 * MIB + 1000))
        self.assertEqual(full.status, 1, full.text)
        self.assertEqual(full.text.count(WRITE_FAILED), 1, full.text)
        self.assertIn(DISK_FULL, full.text)
        self.assertNotIn("Traceback", full.text)
        self.assertLess(full.seconds, 25)
        with open(self.resume, encoding="utf-8") as file:
            listed = [line.strip().rpartition(":")[2] for line in file]
        self.assertEqual(listed, ["a.txt"])

        result = self.run_to_end()
        self.assertEqual(result.asked, [12, *range(15, 22), 30])
        self.assert_done(result)

    def test_half_a_chunk_in_the_cache_is_not_used(self):
        self.set_up("v2")
        # 12 is the third chunk: it fits in the big file, and half of it in the cache
        full = self.run_to_end(
            TEST_DISK_SPACE=str(4 * MIB + MIB // 2), TEST_KEEP_CACHE="1"
        )
        self.assertEqual(full.status, 1, full.text)
        names = os.listdir(self.path("")) + [
            name
            for at, _, found in os.walk(self.path(".gogdl-download-cache"))
            for name in found
        ]
        self.assertNotIn(hashlib.md5(chunk_data(12)).hexdigest(), names)
        self.assertIn(hashlib.md5(chunk_data(12)).hexdigest() + ".part", names)


class ControlTests(Case):
    """What upstream's gogdl does right. These pass before and after."""

    def test_a_repair_finds_missing_empty_and_damaged_files(self):
        for generation in (1, 2):
            with self.subTest(generation=generation):
                self.assertIsNone(verify(generation, PACKED))
                there = {"unins000.dat": b"", "game.exe": b"gane"}
                self.assertEqual(
                    verify(generation, dict(there, **{"Data/Extra.lnk": b"x"})),
                    ["Data/Extra.lnk", "Launch Game.lnk", "game.exe", "unins000.dat"],
                )

    def test_a_repair_checks_the_support_files(self):
        name = "unins000.dat"
        there = dict(PACKED, **{name: b"damaged"})
        self.assertEqual(verify(1, there, [name]), [name])
        self.assertEqual(verify(2, there, [name]), [f"game/{name}"])

    def test_a_fresh_download(self):
        self.set_up("v2")
        result = self.run_to_end()
        self.assertEqual(result.asked, [1, *range(10, 22), 30])
        self.assertNotIn(CONTINUING, result.text)
        self.assert_done(result)

    def test_a_fresh_generation_1_download(self):
        self.set_up("v1")
        self.assert_done(self.run_to_end())

    def test_a_fresh_linux_download(self):
        self.set_up("linux")
        self.assert_done(self.run_to_end())

    def test_an_update(self):
        self.set_up("update")
        self.write_old_game()
        result = self.run_to_end()
        self.assertEqual(result.asked, [10, 11, *range(12, 19), 20, 21, 30])
        self.assert_done(result)

    def test_a_patch(self):
        self.set_up("patch")
        self.write("old.bin", fixture("source.bin"))
        self.assert_done(self.run_to_end())

    def test_a_half_written_file_with_no_journal_starts_again(self):
        self.set_up("v2")
        self.write("Data/big.pak", b"".join(map(chunk_data, (10, 11, 12))))
        result = self.run_to_end()
        self.assertEqual(result.asked, [1, *range(10, 22), 30])
        self.assert_done(result)

    def test_a_journal_of_another_version_is_not_used(self):
        self.set_up("v2")
        content = b"".join(map(chunk_data, (10, 11, 12)))
        self.write("Data/big.pak", content)
        sha1 = hashlib.sha1(content).hexdigest()
        with open(self.journal, "w", encoding="utf-8") as file:
            line = [":Data/big.pak", "0" * 40, 0, len(content), sha1]
            file.write("\n" + json.dumps(line))
        result = self.run_to_end()
        self.assertEqual(result.asked, [1, *range(10, 22), 30])
        if partial:
            self.assert_done(result)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--download"]:
        download(sys.argv[2], sys.argv[3], sys.argv[4])
    else:
        unittest.main(verbosity=2)
