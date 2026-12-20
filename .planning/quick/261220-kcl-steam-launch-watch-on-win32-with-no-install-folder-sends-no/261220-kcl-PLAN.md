---
phase: quick-261220-kcl
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/watch--win32-no-install-folder.json
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/deltas.json
autonomous: true

must_haves:
  truths:
    - "A win32 Steam launch watch whose install folder does not resolve sends `launching` then `done` (frontend emit and bus, appName/runner/status), the same as the posix no-folder case, so the card shows the launch begin and end"
    - "The `launching` decision on win32 still runs only once the poller claim has landed, and still after the folder resolve: every other recorded win32 case replays with its rust-call order unchanged"
    - "The claim release for that case still says terminalSent false (the fallback `done` is not a terminal frame, as in the recorded win32 never-detected case), so the poller drops the claim and republishes nothing"
    - "A claim that lands only after the run has ended still sends nothing: no `launching` after the end and no lone `done`"
    - "`launch_watch/deltas.json` names the amended case under its own key with the reason, and the module doc no longer lists the win32 no-folder silence as a kept behaviour"
  artifacts:
    - path: src-tauri/crates/gamelib-steamlaunch/src/watch.rs
      provides: "Watch::search without the no-folder end-flag emulation; module doc amended"
    - path: src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/watch--win32-no-install-folder.json
      provides: "re-recorded case: hold, two poller reads, release; emits and bus [launching, done]"
    - path: src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/deltas.json
      provides: "key watch--win32-no-install-folder"
  key_links:
    - from: src-tauri/crates/gamelib-steamlaunch/src/watch.rs
      to: src-tauri/crates/gamelib-steamlaunch/tests/golden_launch_watch.rs
      via: "Watch::search -> ClaimTicket::when_landed -> decide_launching; Watch::finish fallback sends done"
---

<objective>
Make a win32 Steam launch watch with no install folder send `[launching, done]`, as posix already does
and as the module header's wire table already claims.

The bug: in `Watch::search` (watch.rs L785-823), the win32 branch marks the run state as ended
(L792-795) before it queues the `launching` decision on the claim. That line was there to reproduce
the TypeScript, where the async hold landed after the run was over. The production Rust hold
(`PollRunningClaims`) lands at once, so `decide_launching` sees the end flag and sends nothing. Then
`finish` has no `launching` to fall back from, so it sends nothing either, and the renderer never sees
the game start or end. The todo is `.planning/todos/pending/2026-12-05-steam-watch-win32-no-install-folder-sends-no-frame.md`
(90.2-02 quirk 7, kept by 90.2-27 under D-18). The quirk-keeping rule has since been dropped (it was
a mistake), so this plan fixes it here.

Verified still present at HEAD 62c442264e: the recorded case
`watch--win32-no-install-folder.json` has 3 rust entries (hold, one poller read, release
terminalSent false) and empty `emits` and `bus`, and `fn search` still holds the emulation line.

Output: the fix in watch.rs, the re-recorded case, a deltas.json entry, and the module doc corrected.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-05-steam-watch-win32-no-install-folder-sends-no-frame.md
@src-tauri/crates/gamelib-steamlaunch/src/watch.rs (read L1-50 module doc, L762-823 run/search, L891-913 decide_launching/send_done, L1318-1369 finish; do not read the whole file)
@src-tauri/crates/gamelib-steamlaunch/tests/golden_launch_watch.rs (L1-36 header, L269-286 the hold seam; nothing else needed)
@src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/watch--win32-no-install-folder.json
@src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/watch--posix-no-install-folder.json (the frame shape to copy)
@src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/deltas.json (the one existing entry is the precedent for wording)

Facts the executor can rely on (measured at planning time):
- Every fixture in `launch_watch/` is byte-identical to Python `json.dumps(obj, indent=2) + "\n"`.
  Rewrite them that way (load, edit, dump) so the diff touches only the changed members.
- `launch_watch/deltas.json` is documentation: no test reads it (only `direct_launch/deltas.json` is
  read, by golden_direct_launch.rs). `MANIFEST.json` stays `{count: 23, floor: 23}` because no case is
  added or removed.
- The TypeScript oracle is retired (no `steamLaunchWatch*` file is tracked), so "re-record" means
  hand-amend the JSON, as 90.3-09 did for `watch--posix-already-running-at-play`.
- Every win32 recording orders its rust calls hold, ACF installdir read, then poller read. Moving the
  decision ahead of the folder resolve (the todo's first option) would reorder about ten recordings.
  The plan keeps the order and removes only the emulation, which gives the same wire result for this
  case (see Decision for user).
- Sibling items 261220-kck (stop.rs) and 261220-kcm (direct.rs, direct_launch fixtures) touch none of
  this plan's files. The phase-98 worktree changes only `gamelib-steamlaunch/src/prod.rs` in this
  crate, so there is no merge risk on watch.rs.

Formatter check: every file this plan writes is either prettier-ignored (`npx prettier --file-info`
on both fixture JSON files reports `{ "ignored": true, "inferredParser": null }`) or a Rust file
prettier has no parser for (`watch.rs` reports `{ "ignored": false, "inferredParser": null }`). A
`npx prettier --check` would prove nothing, so it is omitted on purpose. `cargo fmt --check` is the
formatter gate for watch.rs. Match the fixtures' existing 2-space format by hand as described above.

This plan runs in its own git worktree. All paths are repo-relative. Run cargo from `src-tauri/`
with the default target dir (no CARGO_TARGET_DIR). Stage only the three files in `files_modified`,
by explicit path, never `git add -A`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Re-record the win32 no-folder case as [launching, done], watch it fail, then drop the emulation in Watch::search</name>
  <files>src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/watch--win32-no-install-folder.json, src-tauri/crates/gamelib-steamlaunch/src/watch.rs</files>
  <behavior>
    - The replayed case `watch--win32-no-install-folder` (seed unchanged: win32, `libs: []`, so no folder resolves and no ACF read is made) answers its one `start` step with `{status: started, decided: true, settled: true, watching: false}` at atMs 0.
    - That step's rust calls, in order: `steampoll_running_hold {appId: 900300}` -> 7; `steampoll_running_last_app_id` -> 0 (the decision on landing); `steampoll_running_last_app_id` -> 0 (finish's fallback check); `steampoll_running_release {claimId: 7, terminalSent: false}` -> null.
    - Its emits and bus are `launching` then `done` for appName 900300, runner steam.
  </behavior>
  <action>
RED first. Amend `watch--win32-no-install-folder.json` with a short Python script you keep in a
scratch location outside the repo, never under the fixtures directory. Load the JSON. In `steps[0]`,
set `rust` to the four entries listed in the behavior block, in that order: keep the existing hold and
release objects exactly as they are, and put two copies of the existing poller-read object
(`{"channel": "steampoll_running_last_app_id", "args": [], "reply": 0}`) between them. Copy `emits`
and `bus` verbatim from `steps[0]` of `watch--posix-no-install-folder.json`, which has the same appId
and the same frame shape. Leave `seed`, `result`, `atMs`, `case`, `tag`, `platform` and every other
member untouched. Write the file back as `json.dumps(obj, indent=2) + "\n"`. Run the golden test
(first verify command) and confirm it FAILS on this case: the Rust sends no frame and reads the
poller once, not twice. Note the failure line for the summary.

GREEN. In `Watch::search` in watch.rs, inside the `if let Some(ticket) = ticket` block, delete the
`if folder.is_none() { ... }` block (L792-795) together with its one-line comment. Keep
`ticket.when_landed(Box::new(move |_| me.decide_launching()))` where it is, after the folder resolve,
so the win32 rust-call order of every other recording is unchanged. With the production hold
(`PollRunningClaims`, already landed), `decide_launching` now runs at once and sends `launching`
unless the poller reports the game. The existing `let Some(folder) = folder else { ...; return; }`
then ends the search. `finish` already sends the fallback `done` when `launching` was sent and the
poller does not report the game, and it releases the claim with terminalSent false. Do not touch
`finish`, `decide_launching` or `run`. You may replace the deleted comment with one line saying that
win32 decides as soon as the claim lands, folder or not, and that a claim landing after the run has
ended sends nothing. That comment must not name the run state's end flag. A late-landing claim
(test seam only) still sends nothing, because `finish` sets the end flag before the queued decision
runs. That is intended (see Decision for user): no `launching` after the end and no lone `done`.

Re-run the golden test (GREEN), then the whole `golden_launch_watch` file without `GOLDEN_CASE`, so
the other 22 recorded cases and the in-memory already-running case still pass.
  </action>
  <verify>
    <automated>cd src-tauri && GOLDEN_CASE=watch--win32-no-install-folder cargo test -p gamelib-steamlaunch --test golden_launch_watch 2>&1 | grep -E "^test result|FAILED|panicked|^error|recorded|answered" | tail -40</automated>
    <automated>cd src-tauri && cargo test -p gamelib-steamlaunch --test golden_launch_watch 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40</automated>
    <automated>cd src-tauri/crates/gamelib-steamlaunch && python3 -I -c "import json;s=json.load(open('tests/fixtures/golden/launch_watch/watch--win32-no-install-folder.json'))['steps'][0];print(len(s['rust']))" # [HEAD=3 EXPECT==4]</automated>
    <automated>cd src-tauri/crates/gamelib-steamlaunch && python3 -I -c "import json;p='tests/fixtures/golden/launch_watch/watch--win32-no-install-folder.json';t=open(p).read();s=json.loads(t)['steps'][0];st=lambda xs,f:[f(x) for x in xs];print(int(st(s['emits'],lambda e:e['args'][0]['status'])==['launching','done']==st(s['bus'],lambda b:b['payload']['status']) and [r['channel'] for r in s['rust']].count('steampoll_running_last_app_id')==2 and s['rust'][-1]['args'][0]=={'claimId':7,'terminalSent':False} and t==json.dumps(json.loads(t),indent=2)+'\n'))" # [HEAD=0 EXPECT==1]</automated>
    <automated>cd src-tauri/crates/gamelib-steamlaunch && sed -n '/^    fn search(/,/^    fn stopped(/p' src/watch.rs | grep -c "finished" # [HEAD=1 EXPECT==0]</automated>
  </verify>
  <done>The amended case failed before the code change and passes after it. Every `golden_launch_watch` test passes. `fn search` no longer marks the run ended in the no-folder branch. The fixture is in the family's exact JSON format.</done>
</task>

<task type="auto">
  <name>Task 2: Record the delta, correct the module doc, and run the crate's full tests, fmt and clippy</name>
  <files>src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/deltas.json, src-tauri/crates/gamelib-steamlaunch/src/watch.rs</files>
  <action>
deltas.json: add a second key, `watch--win32-no-install-folder`, after the existing entry. Use the
same `json.dumps(obj, indent=2) + "\n"` rewrite so the existing entry stays byte-identical. Write one
paragraph in the existing entry's style: start with "261220-kcl (todo 2026-12-05 steam-watch-win32-no-install-folder)". Say that a win32 watch whose install folder does not resolve now sends
launching then done, as the posix no-folder case does. Explain why: the Rust hold lands at once, and
the emulation that marked the run over before the claim's decision is gone. Say the rust calls are
the hold, the poller read for the decision, the poller read for finish's fallback, and the release,
still terminalSent false. Say every other win32 case keeps its call order because the decision still
follows the folder resolve. Say a claim that lands after the run has ended still sends nothing.

Module doc in watch.rs (L46-50, the "Recorded TS behaviours kept" paragraph): remove the opening
clause about the win32 no-folder watch sending no frame (it ends at "released `false`);"). Change the
paragraph's quirk range from seven-to-ten to eight-to-ten, written in the digit form the paragraph
already uses. Keep the remaining kept behaviours word for word: the claim that lands after the
decide wait still sends `launching`, the posix relaunch while playing sends a second `playing`, and
the 90.3-09 parenthesis. Add one sentence after the 90.3-09 parenthesis in the same style, for
example: "(261220-kcl: a win32 watch whose install folder does not resolve now decides as the claim
lands, so it sends `[launching, done]` like posix; it used to send nothing.)" Do not reuse the
removed clause's exact opening words: the gate below counts that literal across the file and must
find none. Lines 22-32 (the wire table and the decide note) are already correct. Leave them alone.

Then run the whole crate's tests (launch_handoff.rs and golden_direct_launch.rs also start watches),
`cargo fmt -p gamelib-steamlaunch -- --check`, and clippy on the crate with `-D warnings`. Fix
anything they report in the two files this plan owns. If a failure is in a file outside
`files_modified`, stop and report it instead of widening scope. Stage the three files by explicit
path and commit.
  </action>
  <verify>
    <automated>cd src-tauri/crates/gamelib-steamlaunch && python3 -I -c "import json;t=open('tests/fixtures/golden/launch_watch/deltas.json').read();d=json.loads(t);k='watch--win32-no-install-folder';print(int(len(d)==2 and k in d and len(d[k])>120 and '261220-kcl' in d[k] and t==json.dumps(d,indent=2)+'\n'))" # [HEAD=0 EXPECT==1]</automated>
    <automated>cd src-tauri/crates/gamelib-steamlaunch && grep -c "a win32 watch with no install folder" src/watch.rs # [HEAD=1 EXPECT==0]</automated>
    <automated>cd src-tauri/crates/gamelib-steamlaunch && grep -c "quirks 7 to 10" src/watch.rs # [HEAD=1 EXPECT==0]</automated>
    <automated>cd src-tauri/crates/gamelib-steamlaunch && grep -c "quirks 8 to 10" src/watch.rs # [HEAD=0 EXPECT==1]</automated>
    <automated>cd src-tauri && cargo test -p gamelib-steamlaunch 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlaunch -- --check 2>&1 | tail -20 && cargo clippy -p gamelib-steamlaunch --all-targets --all-features --no-deps -- -D warnings 2>&1 | tail -5</automated>
  </verify>
  <done>deltas.json has the new key with its reason, and the existing entry is unchanged. The module doc no longer keeps the win32 no-folder silence and names the change. Every `gamelib-steamlaunch` test passes. fmt and clippy are clean. The three files are committed by explicit path, and nothing else is staged.</done>
</task>

</tasks>

## Decision for user

The todo leaves three choices open. I picked the most conservative option for each:

1. **Where win32 decides.** The todo offers "decide before the folder resolve (as posix does)" or
   "send done on finish when nothing was sent". I picked neither as written. The emulation line is
   removed, and the decision still runs when the claim lands, after the folder resolve. This case
   sends exactly the posix `[launching, done]`, and the rust-call order of the ten or so other win32
   recordings stays as it is.
2. **A claim that lands after the run has ended** (only the test seam can do this; the production
   hold lands at once) still sends nothing. It sends no late `launching` and no lone `done` without a
   `launching`.
3. **The release keeps terminalSent false**, the same as the recorded win32 never-detected case,
   where the fallback `done` is not a terminal frame. The poller drops the claim. Because the
   fallback `done` is sent only when the poller does not report the game, nothing is republished.

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| watch thread -> renderer | `gameStatusUpdate` frames that drive the game card's Launching, Playing and idle state |
| watch -> steampoll | the claim hold and release that decide whether the poller republishes `playing` |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261220-kcl-01 | Denial of service | Watch::search / finish | low | mitigate | A `launching` with no closing frame would leave the card stuck in Launching. The re-recorded case asserts that `done` follows in the same step, and the existing `finish` fallback is unchanged. Task 1 golden replay. |
| T-261220-kcl-02 | Tampering | steampoll claim release | low | mitigate | The release must stay terminalSent false so the poller does not drain-and-republish a game it never read. The fixture's release entry is kept byte-identical and the replay checks it. |
| T-261220-kcl-SC | Tampering | npm/pip/cargo installs | high | accept | This plan installs no package. |
</threat_model>

<verification>
- `cd src-tauri && cargo test -p gamelib-steamlaunch` passes, including all 23 `launch_watch` cases.
- The amended case fails against the old `search` and passes against the new one (RED then GREEN, Task 1).
- `cargo fmt --check` and clippy `-D warnings` are clean on the crate.
- Only the three `files_modified` paths are in the commit.
</verification>

<success_criteria>
A Steam launch on Windows whose install folder cannot be resolved now shows Launching and then
returns to idle, the same as macOS and Linux, instead of showing nothing. The recorded case and
deltas.json document the change, and no other recorded watch case moved.
</success_criteria>

<output>
Create `.planning/quick/261220-kcl-steam-launch-watch-on-win32-with-no-install-folder-sends-no/261220-kcl-SUMMARY.md` when done
</output>
