#!/usr/bin/env python3
"""Phase 92 API-coverage gate (plan 92-25, duty 1, T-92-140).

WHAT IT HOLDS. `92-COVERAGE.md` lists every endpoint the GOG Rust side calls itself, and the
request builder in `src-tauri/crates/gamelib-gog/src/http.rs` that sends it. Two ways that list
can rot, both closed here:

  (a) a `pub fn` is added to `http.rs` (a new request builder) and nobody lists it. Every
      comment-stripped `pub fn` outside `NOT_BUILDERS` must appear in backticks in the doc.
  (b) a recording under `src-tauri/crates/gamelib-gog/tests/fixtures/` starts naming a host the
      doc never mentions. Every `https?://<host>` host found there must appear in the doc, or be
      in `EXEMPT_HOSTS` with its reason.

NOT VACUOUS. A gate that finds nothing must fail, not pass: it refuses below `BUILDER_FLOOR` (the
14 builders 92-14 shipped) and `HOST_FLOOR` (the distinct fixture hosts measured when this gate
was written). Both floors only ever rise. The self-test plants a missing builder and a missing
host and requires each to be named, so the two checks cannot silently turn into no-ops.

WHEN IT FAILS. Add the builder or host to 92-COVERAGE.md (its row, with the plan that records it
and the plan that replays it). Never widen `NOT_BUILDERS` or `EXEMPT_HOSTS` to admit the name that
failed: an entry needs a reason that says why the thing is not an endpoint Rust calls.

OUTPUT. Counts and names only. No fixture content is printed.

Run `python3 92-coverage-gate.py` (no arguments): self-test, then the live tree. This is the path
`meta/runPlanningGates.py` invokes (discovery is by the `-gate.py` suffix, no arguments).
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


def _repo_root() -> Path:
    for parent in [HERE, *HERE.parents]:
        if (parent / ".git").exists():
            return parent
    raise SystemExit("FAIL: no .git found above " + str(HERE))


REPO_ROOT = _repo_root()
DOC = HERE / "92-COVERAGE.md"
HTTP_RS = REPO_ROOT / "src-tauri/crates/gamelib-gog/src/http.rs"
FIXTURES = REPO_ROOT / "src-tauri/crates/gamelib-gog/tests/fixtures"

# 92-14 shipped 14 request builders. A scan that finds fewer has lost a builder or its own regex.
BUILDER_FLOOR = 14
# Distinct hosts named in the gamelib-gog fixtures when this gate was written (2026-12-13): 19.
HOST_FLOOR = 19

# `pub fn` items in http.rs that are not request builders. A reason each.
NOT_BUILDERS: dict[str, str] = {
    "send": "the one sender every builder's Request goes through",
    "axios_message": "renders an error in the wording the TS axios error carried",
    "status": "reads the status off an HttpError",
    "encode_uri_component": "the TS encodeURIComponent port, used inside builders",
    "gamelib_user_agent": "builds the User-Agent header value",
    "online": "constructor of the presence POST body (PresencePayload), not a request",
}

# Hosts that appear in the recordings but are not an endpoint Rust requests. A reason each.
EXEMPT_HOSTS: dict[str, str] = {
    "www.gog.com": "store page URL inside game data; only rewritten to the affiliate host, never fetched",
    "af.gog.com": "affiliate store page URL produced by the rewrite of a www.gog.com link; never fetched",
    "github.com": "the repository link inside the User-Agent string, not a request target",
    "images.gog.com": "artwork URL inside library data; the renderer loads it, gamelib-gog never does",
    "images.gog-statics.com": "artwork URL inside library data; the renderer loads it, gamelib-gog never does",
    "images.gog.invalid": "synthetic artwork URL on a reserved TLD in generated library cases",
    "cdn2.steamgriddb.com": "artwork URL inside library data; the renderer loads it, gamelib-gog never does",
    "example.invalid": "synthetic URL on a reserved TLD in an executable-path case",
}

_LINE_COMMENT = re.compile(r"//[^\n]*")
_BLOCK_COMMENT = re.compile(r"/\*.*?\*/", re.S)
_PUB_FN = re.compile(r"^[ \t]*pub(?:\([a-z]+\))?[ \t]+(?:async[ \t]+)?fn[ \t]+([A-Za-z_][A-Za-z0-9_]*)", re.M)
_HOST = re.compile(r"https?://([A-Za-z0-9][A-Za-z0-9._-]*)")


def pub_fns(source: str) -> list[str]:
    stripped = _LINE_COMMENT.sub("", _BLOCK_COMMENT.sub("", source))
    return _PUB_FN.findall(stripped)


def fixture_hosts(root: Path) -> set[str]:
    hosts: set[str] = set()
    for path in sorted(root.rglob("*")):
        if not path.is_file():
            continue
        text = path.read_bytes().decode("utf-8", "replace")
        hosts.update(h.rstrip(".").lower() for h in _HOST.findall(text))
    return hosts


def check(doc: str, builders: list[str], hosts: set[str]) -> tuple[list[str], list[str]]:
    missing_builders = sorted({b for b in builders if b not in NOT_BUILDERS and f"`{b}`" not in doc})
    missing_hosts = sorted(h for h in hosts if h not in EXEMPT_HOSTS and h not in doc)
    return missing_builders, missing_hosts


def self_test() -> None:
    doc = "| `users_request` | users.gog.com |"
    src = "pub fn users_request() {}\n// pub fn commented_out() {}\n    pub async fn ghost_request() {}\n"
    fns = pub_fns(src)
    assert fns == ["users_request", "ghost_request"], fns
    mb, mh = check(doc, fns, {"users.gog.com", "ghost.gog.com", "www.gog.com"})
    assert mb == ["ghost_request"], mb
    assert mh == ["ghost.gog.com"], mh
    mb, mh = check(doc, ["send", "users_request"], {"users.gog.com"})
    assert mb == [] and mh == [], (mb, mh)


def main() -> int:
    self_test()
    problems: list[str] = []
    for path in (DOC, HTTP_RS):
        if not path.is_file():
            problems.append(f"missing file: {path.relative_to(REPO_ROOT)}")
    if not FIXTURES.is_dir():
        problems.append(f"missing directory: {FIXTURES.relative_to(REPO_ROOT)}")
    if problems:
        print("FAIL: " + "; ".join(problems), file=sys.stderr)
        return 1

    doc = DOC.read_text(encoding="utf-8")
    fns = pub_fns(HTTP_RS.read_text(encoding="utf-8"))
    builders = [f for f in fns if f not in NOT_BUILDERS]
    hosts = fixture_hosts(FIXTURES)

    if len(builders) < BUILDER_FLOOR:
        problems.append(f"found {len(builders)} request builders in http.rs, floor is {BUILDER_FLOOR}")
    if len(hosts) < HOST_FLOOR:
        problems.append(f"found {len(hosts)} fixture hosts, floor is {HOST_FLOOR}")

    stale = sorted(n for n in NOT_BUILDERS if n not in fns)
    if stale:
        problems.append("NOT_BUILDERS names no pub fn in http.rs: " + ", ".join(stale))
    stale_hosts = sorted(h for h in EXEMPT_HOSTS if h not in hosts)
    if stale_hosts:
        problems.append("EXEMPT_HOSTS names no fixture host: " + ", ".join(stale_hosts))

    missing_builders, missing_hosts = check(doc, fns, hosts)
    if missing_builders:
        problems.append("92-COVERAGE.md lacks builder(s): " + ", ".join(missing_builders))
    if missing_hosts:
        problems.append("92-COVERAGE.md lacks fixture host(s): " + ", ".join(missing_hosts))

    if problems:
        for p in problems:
            print("FAIL: " + p, file=sys.stderr)
        return 1
    print(
        f"OK: {len(builders)} builders (floor {BUILDER_FLOOR}), {len(hosts)} fixture hosts "
        f"(floor {HOST_FLOOR}, {len(EXEMPT_HOSTS)} exempt) all in 92-COVERAGE.md"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
