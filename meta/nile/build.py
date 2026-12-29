#!/usr/bin/env python3
"""Tests the patched nile, the same way locally and in CI.

The source is upstream's commit in release.json plus resume-downloads.patch.
Everything is made in .build-tools/nile/ and made anew on each run. Standard
library only, because it runs before anything is installed.
"""

import argparse
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
WORK = ROOT / ".build-tools" / "nile"
RELEASE_FILE = HERE / "release.json"
PATCH_FILE = HERE / "resume-downloads.patch"
REQUIREMENTS_FILE = HERE / "requirements.txt"
TEST_FILE = HERE / "test_resume.py"

# The Python the requirements are locked for. PyInstaller 6.20.0 refuses 3.15.
PYTHON = (3, 12)


def run(args, **kwargs):
    """Runs an argument list (never a shell string) and stops on a failure."""
    args = [str(arg) for arg in args]
    print("+ " + " ".join(args), flush=True)
    result = subprocess.run(args, **kwargs)
    if result.returncode != 0:
        sys.exit(f"Failed with status {result.returncode}: {' '.join(args)}")
    return result


def load_release():
    with open(RELEASE_FILE, encoding="utf-8") as file:
        return json.load(file)


def _clear_read_only(function, path, _):
    # git marks its object files read-only, which Windows refuses to delete.
    os.chmod(path, stat.S_IWRITE)
    function(path)


def remove_tree(path):
    if not path.exists():
        return
    if sys.version_info >= (3, 12):
        shutil.rmtree(path, onexc=_clear_read_only)
    else:
        shutil.rmtree(path, onerror=_clear_read_only)


def get_source(patched):
    """Makes a fresh tree of the pinned commit, patched unless told not to."""
    upstream = load_release()["upstream"]
    source = WORK / ("src" if patched else "src-upstream")
    remove_tree(source)
    source.mkdir(parents=True)

    git = ["git", "-C", source]
    run(git + ["init", "--quiet"])
    # A Windows runner would otherwise check nile out with CRLF, and the patch
    # would not apply.
    run(git + ["config", "core.autocrlf", "false"])
    run(git + ["config", "core.eol", "lf"])
    url = f"https://github.com/{upstream['repo']}"
    run(git + ["fetch", "--quiet", "--depth", "1", url, upstream["commit"]])
    run(git + ["checkout", "--quiet", "FETCH_HEAD"])
    head = run(git + ["rev-parse", "HEAD"], capture_output=True, text=True)
    if head.stdout.strip() != upstream["commit"]:
        sys.exit(f"HEAD is {head.stdout.strip()}, not {upstream['commit']}")

    if patched:
        run(git + ["apply", "--check", PATCH_FILE])
        run(git + ["apply", PATCH_FILE])
    return source


def make_venv():
    """Makes a fresh venv with the locked packages and returns its Python."""
    if sys.version_info[:2] != PYTHON:
        sys.exit(
            "This needs Python %d.%d, not %d.%d. Run it with: "
            "uv run --no-project --python %d.%d python meta/nile/build.py"
            % (PYTHON + sys.version_info[:2] + PYTHON)
        )
    venv = WORK / "venv"
    remove_tree(venv)
    run([sys.executable, "-m", "venv", venv])
    if os.name == "nt":
        python = venv / "Scripts" / "python.exe"
    else:
        python = venv / "bin" / "python"
    run(
        [python, "-m", "pip", "install", "--quiet", "--disable-pip-version-check"]
        + ["--require-hashes", "-r", REQUIREMENTS_FILE]
    )
    return python


def fresh_profile_env(profile):
    """The environment for a run of nile's own code: an empty profile under
    `profile`, never the real one. git, pip and PyInstaller keep the real
    profile on purpose, for their caches.

    The variables are FAKE_HOME_ENV_KEYS of meta/testUtils/fakeHomeProfile.ts,
    the repo's rule for spawns from meta/. That helper itself is TypeScript.
    """
    env = dict(os.environ)
    for key in (
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
    ):
        env[key] = profile
    env["NILE_CONFIG_PATH"] = profile
    return env


def run_tests(python, source):
    """Runs test_resume.py over `source` and returns its exit status."""
    with tempfile.TemporaryDirectory() as profile:
        return subprocess.run(
            [str(python), str(TEST_FILE), str(source)],
            env=fresh_profile_env(profile),
        ).returncode


def test(unpatched):
    source = get_source(patched=not unpatched)
    python = make_venv()
    return run_tests(python, source)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    test_command = commands.add_parser("test", help="run test_resume.py")
    test_command.add_argument(
        "--unpatched",
        action="store_true",
        help="test upstream's source, where the resume tests must fail",
    )
    arguments = parser.parse_args()
    return test(arguments.unpatched)


if __name__ == "__main__":
    sys.exit(main())
