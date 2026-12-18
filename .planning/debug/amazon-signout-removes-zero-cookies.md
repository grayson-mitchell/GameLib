---
status: diagnosed
trigger: "Amazon sign-out should clear the browser session. It removed none of the cookies and warned the user. (UAT 92.2 test 6, gap G-92.2-6)"
created: 2026-12-18T21:40:00+13:00
updated: 2026-12-18T21:55:00+13:00
---

## Current Focus

known_pattern_candidate: none (no knowledge-base entry matches)
bug_class: Bohrbug (deterministic given jar content)
hypothesis: CONFIRMED. See Resolution.root_cause.
test: done
expecting: done
next_action: Diagnose-only mode, returned to caller. Fix planning picks up from Resolution (gap G-92.2-6).

candidate_causes: code (total used where matched is meant; confirmed), code (port turned a log warning into a user error; confirmed contributor), data (no amazon.com cookie in the jar at sign-out; confirmed), environment (WebKit removal failure; eliminated).
and_gate: yes. The dialog needs both the jar-wide count in the check and a jar with zero matching cookies but at least one other cookie.

## Symptoms

expected: Sign out of Amazon clears the Amazon web session with no error.
actual: "Sign-out incomplete ... the browser session could not be fully cleared"
errors: |
  Amazon logout: cleared 0 cookie(s) for amazon.com
  Amazon logout: removed 0 cookies for amazon.com despite a non-empty before-census (62)
  [GameLib] logoutAction failed for nile: nile_logout:cookies-remain
  Same session (launch 4): GOG logout: cleared 27 cookie(s) for gog.com
reproduction: UAT 92.2 test 6 (.planning/phases/92.2-amazon-and-sideloaded-runners/92.2-HUMAN-UAT.md), signed build 0.15.6 (6482115cf2), macOS
started: First observed on signed 0.15.6; signing in again did ask for credentials.

## Eliminated

- hypothesis: The clear ran and WebKit failed to remove Amazon cookies (delete silently no-op, or data record displayName mismatch).
  evidence: Unified log for PID 27537 has no WebsiteDataStore::fetchDataAndApply or removeData between 21:02:00 and 21:03:20. The removal path calls fetchDataRecordsOfTypes whenever the matching cookie count is above zero, and that call logs. Positive controls: the same process logs both at 20:47:34, and the GOG sign-out (PID 39094, 21:16:04, 27 cookies) logs both.
  timestamp: 2026-12-18T21:52:00+13:00

## Evidence

- timestamp: 2026-12-18T21:42:00+13:00
  checked: /tmp/gamelib-gate-92.2-2026-12-18T07:10:17Z/gamelib-launch-3.log lines 455-459
  found: cleared 0, then the zero-against-62 warning, then nile_logout:cookies-remain. Only one Amazon sign-out in all gate logs.
  implication: The only signal that raised the error is the zero-against-non-empty check.
- timestamp: 2026-12-18T21:45:00+13:00
  checked: src-tauri/src/login_window/macos_cookies.rs default_data_store_cookies_for_domain (lines 356-436)
  found: The census returns total = all_cookies.len() (unfiltered, every domain) and matched = the domain-filtered list.
  implication: 62 is the size of the whole app jar, not the number of amazon.com cookies.
- timestamp: 2026-12-18T21:45:00+13:00
  checked: src-tauri/crates/gamelib-nile/src/auth/logout.rs lines 147-215
  found: before_total = Some(read.total); read.matched is discarded; deleted == 0 and before_total > 0 returns CookieStop::Remain.
  implication: Any jar with no amazon.com cookie and at least one other cookie produces the user-visible error.
- timestamp: 2026-12-18T21:46:00+13:00
  checked: macos_cookies.rs clear_default_data_store_cookies_for_domain (lines 190-193)
  found: Returns 0 immediately when no cookie matches the domain.
  implication: "cleared 0" is also what a jar with nothing to clear answers.
- timestamp: 2026-12-18T21:47:00+13:00
  checked: gamelib-gog/src/auth/logout.rs:233, gamelib-legendary/src/auth/wipe.rs sweep
  found: GOG has the identical total-based check. Epic re-classifies with c.matched and is correct.
  implication: GOG sign-out raises the same false error when it holds no gog.com cookie.
- timestamp: 2026-12-18T21:48:00+13:00
  checked: git show e077a4354f:src/backend/storeManagers/nile/user.ts
  found: The TypeScript also used before.total, but only logged a warning. The Rust port answers an error (delta nile-logout-cookie-failure-answers-error).
  implication: Latent in TS; became user-visible with the Rust port.
- timestamp: 2026-12-18T21:49:00+13:00
  checked: gamelib-nile/tests/golden_auth.rs test window and fixtures/golden/auth/logout-zero-deleted--darwin.json
  found: The double returns total = cookieJar with matched always empty, and the case expects nile_logout:cookies-remain.
  implication: The suite pins the false positive as correct; no case models "other cookies, none for Amazon".
- timestamp: 2026-12-18T21:52:00+13:00
  checked: /usr/bin/log show for gamelib-shell and WebKit networking around 21:02:41 and 21:16:04
  found: No website-data fetch or removal at the Amazon sign-out; both present at the GOG sign-out.
  implication: Zero cookies matched amazon.com at 21:02. The sign-out had nothing to remove.
- timestamp: 2026-12-18T21:53:00+13:00
  checked: nile login URL in gamelib-nile golden transcripts
  found: openid.pape.max_auth_age=0.
  implication: Amazon asks for credentials regardless of cookies, so "asked for credentials" does not show whether a session cookie existed. UAT test 6 proof is not discriminating on this point.

- timestamp: 2026-12-18T21:58:00+13:00
  checked: CARGO_TARGET_DIR=../GameLib-gate-target cargo test -p gamelib-nile --test golden_auth (fake runner and window, temp dirs)
  found: 8 passed, including logout-zero-deleted--darwin, which expects nile_logout:cookies-remain from total=5, matched=[], deleted=0.
  implication: The false positive is reproduced by the current code without any real store or cookie jar.

## Resolution

root_cause: Amazon sign-out compares the clear's deleted count against the size of the whole cookie jar (CookieRead.total, all domains) instead of the amazon.com cookie count (CookieRead.matched.len()), in src-tauri/crates/gamelib-nile/src/auth/logout.rs. At 21:02 the jar held no amazon.com cookie, so 0 removed against 62 unrelated cookies was answered as nile_logout:cookies-remain. The warning was false; there was nothing to remove.
fix:
verification:
files_changed: []
oracle_type: specified

### Suggested fix direction (not applied)

- Use read.matched.len() as the before-count in gamelib-nile and gamelib-gog logout (Epic already does). Log the matched count.
- Make the test doubles model matched separately from total, and add the case "other cookies only, none for the store" expecting success. Keep a "matched above zero, deleted zero" case expecting cookies-remain.
- UAT 92.2 tests 5 and 6 should require cleared N above zero; "asked for credentials" proves nothing for Amazon (max_auth_age=0).

### Not proven

- Why the signed build's jar held no amazon.com cookie while Amazon was signed in. One candidate: the sign-in was made in a tauri dev run, which has its own WebKit jar but shares nile's token files. The fix does not depend on the answer.

### Smallest live confirmation (operator)

The 21:03 sign-in went through this build's login window, so its jar should now hold amazon.com cookies. One Amazon sign-out should log cleared N above zero and show no dialog. This signs the account out.
