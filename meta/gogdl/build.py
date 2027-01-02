#!/usr/bin/env python3
"""Tests and builds the patched gogdl, the same way locally and in CI.

test      runs test_resume.py on the patched source
build     runs those tests, then builds this platform's asset
manifest  writes the digests of the five assets of one CI run
pin       copies a published run's digests into release.json

The source is upstream's commit in release.json plus resume-downloads.patch.
Everything is made in .build-tools/gogdl/ and made anew on each run. Only
the standard library and meta/nile/build.py, which builds nile the same way.
"""

import argparse
import importlib.util
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
import zipapp
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
WORK = ROOT / ".build-tools" / "gogdl"
RELEASE_FILE = HERE / "release.json"
PATCH_FILE = HERE / "resume-downloads.patch"
TEST_FILE = HERE / "test_resume.py"

# The Python upstream builds with. PyInstaller 6.22.3 refuses 3.15.
PYTHON = (3, 13)

# Where the patched builds are published. A constant on purpose: a source URL
# that an argument or a variable could change would let another one be pinned.
REPOSITORY = "grayson-mitchell/GameLib"

# (platform.system(), platform.machine()) of each host that builds, and its asset
HOSTS = {
    ("Linux", "x86_64"): "gogdl_linux_x86_64",
    ("Linux", "aarch64"): "gogdl_linux_arm64",
    ("Windows", "AMD64"): "gogdl_windows_x86_64.exe",
    ("Windows", "ARM64"): "gogdl_windows_arm64.exe",
    ("Darwin", "arm64"): "gogdl_macOS_arm64_onedir.tar.gz",
}
ASSETS = tuple(HOSTS.values())

# What upstream's uv.lock holds: to build with, and what goes into the zipapp.
REQUIREMENTS_FILE = HERE / "requirements.txt"
RUNTIME_REQUIREMENTS_FILE = HERE / "requirements-runtime.txt"


def _nile_build():
    # by path, because this file is also called build.py
    path = ROOT / "meta" / "nile" / "build.py"
    spec = importlib.util.spec_from_file_location("nile_build", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


_nile = _nile_build()
run, remove_tree, sha256_of = _nile.run, _nile.remove_tree, _nile.sha256_of


def load_release():
    with open(RELEASE_FILE, encoding="utf-8") as file:
        return json.load(file)


def get_source(patched):
    """Makes a fresh tree of the pinned commit, patched unless told not to."""
    upstream = load_release()["upstream"]
    source = WORK / ("src" if patched else "src-upstream")
    remove_tree(source)
    source.mkdir(parents=True)

    git = ["git", "-C", source]
    run(git + ["init", "--quiet"])
    # A Windows runner would otherwise check it out with CRLF, and the patch
    # would not apply.
    run(git + ["config", "core.autocrlf", "false"])
    run(git + ["config", "core.eol", "lf"])
    url = f"https://github.com/{upstream['repo']}"
    run(git + ["fetch", "--quiet", "--depth", "1", url, upstream["commit"]])
    run(git + ["checkout", "--quiet", "FETCH_HEAD"])
    head = run(git + ["rev-parse", "HEAD"], capture_output=True, text=True)
    if head.stdout.strip() != upstream["commit"]:
        sys.exit(f"HEAD is {head.stdout.strip()}, not {upstream['commit']}")

    # xdelta3, at the commit that gogdl's own commit names
    run(git + ["submodule", "--quiet", "update", "--init", "--depth", "1"])

    if patched:
        run(git + ["apply", "--check", PATCH_FILE])
        run(git + ["apply", PATCH_FILE])
    return source


def make_venv():
    """Makes a fresh venv with the locked packages and returns its Python."""
    if sys.version_info[:2] != PYTHON:
        sys.exit(
            "This needs Python %d.%d, not %d.%d. Run it with: "
            "uv run --no-project --python %d.%d python meta/gogdl/build.py"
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


def build_extension(python, source):
    """Builds gogdl_xdelta3, gogdl's module in C, into the top of `source`."""
    run(
        [python, "-c", "from setuptools import setup; setup()"]
        + ["--quiet", "build_ext", "--inplace"],
        cwd=source,
    )


def fresh_profile_env(profile):
    """The environment for a run of gogdl's own code: an empty profile."""
    env = _nile.fresh_profile_env(profile)
    env["GOGDL_CONFIG_PATH"] = profile
    return env


def run_tests(python, source):
    """Runs test_resume.py over `source` and returns its exit status."""
    with tempfile.TemporaryDirectory() as profile:
        return subprocess.run(
            [str(python), str(TEST_FILE)],
            env=dict(fresh_profile_env(profile), PYTHONPATH=str(source)),
        ).returncode


def test(unpatched):
    source = get_source(patched=not unpatched)
    python = make_venv()
    build_extension(python, source)
    return run_tests(python, source)


def make_zipapp(python, source):
    """Builds as upstream does for Linux: one file, run by the user's python3."""
    app = WORK / "zipapp"
    remove_tree(app)
    run(
        [python, "-m", "pip", "install", "--quiet", "--disable-pip-version-check"]
        + ["--require-hashes", "-r", RUNTIME_REQUIREMENTS_FILE]
        + ["--target", app]
    )
    ignored = shutil.ignore_patterns("__pycache__")
    shutil.copytree(source / "gogdl", app / "gogdl", ignore=ignored)
    # zipapp_main.py unpacks this one by its name: a module in C cannot be
    # imported from inside a zipapp
    shutil.copy2(source / "gogdl_xdelta3.abi3.so", app)
    shutil.copy2(source / "zipapp_main.py", app / "__main__.py")
    binary = source / "dist" / "gogdl"
    binary.parent.mkdir()
    zipapp.create_archive(app, binary, "/usr/bin/env python3", compressed=True)
    return binary


def pyinstaller(python, source, system):
    """Builds as upstream does, but --onedir on macOS (as
    meta/buildRunnersOnedir.ts does). Returns the built executable."""
    options = ["--name", "gogdl", "--paths", source]
    if system == "Darwin":
        options += ["--onedir", "--strip"]
    else:
        options += ["--onefile", "--python-option", "X utf8"]
    env = dict(
        os.environ,
        PYTHONOPTIMIZE="1",
        PYINSTALLER_CONFIG_DIR=str(WORK / "pyinstaller"),
    )
    run(
        [python, "-m", "PyInstaller", *options, "gogdl/cli.py"],
        cwd=source,
        env=env,
    )
    dist = source / "dist"
    if system == "Darwin":
        return dist / "gogdl" / "gogdl"
    return dist / "gogdl.exe"


def check_version(binary):
    """The built binary must report the patch: that is how a user's gogdl says
    which one it is."""
    version = load_release()["version"].removeprefix("v")
    with tempfile.TemporaryDirectory() as profile:
        result = run(
            [binary, "--version"],
            env=fresh_profile_env(profile),
            capture_output=True,
            text=True,
        )
    print(result.stdout.strip())
    if result.stdout.strip() != version:
        sys.exit(f"The built gogdl does not report {version}")


def build():
    system = platform.system()
    asset = HOSTS.get((system, platform.machine()))
    if asset is None:
        sys.exit(f"No asset is built on {system} {platform.machine()}")

    source = get_source(patched=True)
    python = make_venv()
    build_extension(python, source)
    status = run_tests(python, source)
    if status != 0:
        return status
    if system == "Linux":
        binary = make_zipapp(python, source)
    else:
        binary = pyinstaller(python, source, system)
    check_version(binary)

    out = WORK / "out"
    remove_tree(out)
    out.mkdir(parents=True)
    if system == "Darwin":
        # every entry under gogdl/, symlinks kept: what downloadOnedirAsset takes
        with tarfile.open(out / asset, "w:gz") as archive:
            archive.add(binary.parent, arcname="gogdl")
    else:
        shutil.copy2(binary, out / asset)
    print(f"{sha256_of(out / asset)}  {out / asset}")
    return 0


def write_manifest(folder, env):
    """Writes SHA256SUMS and BUILD-MANIFEST.json beside the five assets."""
    folder = Path(folder)
    found = sorted(path.name for path in folder.iterdir())
    if found != sorted(ASSETS):
        raise ValueError(
            f"{folder} must hold exactly {', '.join(sorted(ASSETS))}, "
            f"not {', '.join(found) or 'nothing'}"
        )
    release = load_release()
    sums = "".join(f"{sha256_of(folder / name)}  {name}\n" for name in ASSETS)
    manifest = {
        "version": release["version"],
        "upstreamCommit": release["upstream"]["commit"],
        "patchSha256": sha256_of(PATCH_FILE),
        "runId": env.get("GITHUB_RUN_ID"),
    }
    (folder / "SHA256SUMS").write_bytes(sums.encode())
    (folder / "BUILD-MANIFEST.json").write_bytes(
        (json.dumps(manifest, indent=2) + "\n").encode()
    )


def pinned_release(release, sums_text, manifest_text, patch_sha256):
    """release.json with the digests and run id of a published build. Raises
    ValueError when that build is not of this checkout, or is not whole."""
    digests = {}
    for line in sums_text.rstrip("\n").split("\n"):
        match = re.fullmatch(r"([0-9a-f]{64})  (\S+)", line)
        if not match:
            raise ValueError(f'Malformed SHA256SUMS line: "{line}"')
        digest, name = match.groups()
        if name not in ASSETS:
            raise ValueError(f"Unknown asset in SHA256SUMS: {name}")
        if name in digests:
            raise ValueError(f"Asset twice in SHA256SUMS: {name}")
        digests[name] = digest
    missing = [name for name in ASSETS if name not in digests]
    if missing:
        raise ValueError(f"Missing from SHA256SUMS: {', '.join(missing)}")

    manifest = json.loads(manifest_text)
    expected = {
        "version": release["version"],
        "upstreamCommit": release["upstream"]["commit"],
        "patchSha256": patch_sha256,
    }
    for key, value in expected.items():
        if manifest.get(key) != value:
            raise ValueError(
                f"The published {key} is {manifest.get(key)}, but this "
                f"checkout has {value}"
            )
    if not manifest.get("runId"):
        raise ValueError("The published manifest has no runId: not a CI build")

    return dict(
        release,
        runId=manifest["runId"],
        digests={name: digests[name] for name in release["digests"]},
    )


def pin():
    release = load_release()
    base = (
        f"https://github.com/{REPOSITORY}/releases/download/"
        f"gogdl-{release['version']}"
    )

    def fetch(name):
        request = urllib.request.Request(
            f"{base}/{name}", headers={"User-Agent": "HeroicBinaryUpdater/1.0"}
        )
        with urllib.request.urlopen(request) as response:
            return response.read().decode()

    pinned = pinned_release(
        release,
        fetch("SHA256SUMS"),
        fetch("BUILD-MANIFEST.json"),
        sha256_of(PATCH_FILE),
    )
    text = json.dumps(pinned, indent=2, ensure_ascii=False) + "\n"
    RELEASE_FILE.write_bytes(text.encode())
    print(f"Pinned {release['version']} from run {pinned['runId']}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    test_command = commands.add_parser("test", help="run test_resume.py")
    test_command.add_argument(
        "--unpatched",
        action="store_true",
        help="test upstream's source, where the resume tests must fail",
    )
    commands.add_parser("build", help="test, then build this platform's asset")
    manifest_command = commands.add_parser("manifest", help="digests of the five assets")
    manifest_command.add_argument("folder", type=Path)
    commands.add_parser("pin", help="copy the published digests into release.json")
    arguments = parser.parse_args()

    if arguments.command == "test":
        return test(arguments.unpatched)
    if arguments.command == "build":
        return build()
    try:
        if arguments.command == "manifest":
            write_manifest(arguments.folder, os.environ)
        else:
            pin()
    except (ValueError, OSError) as error:
        sys.exit(str(error))
    return 0


if __name__ == "__main__":
    sys.exit(main())
