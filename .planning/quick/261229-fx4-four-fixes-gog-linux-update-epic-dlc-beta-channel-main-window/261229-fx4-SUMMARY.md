---
phase: quick-261229-fx4
plan: 01
subsystem: stores
status: complete
tags: [gog, legendary, shell, tests]
---

# Four fixes, done without a planning round

Each has a test that failed first. The problem texts and what was decided are in the closed todos.

| Fix | Commit |
| --- | --- |
| A Linux GOG update never starts gogdl without GOG's answer (gogdl deletes the game otherwise) | 9cf9b59afa |
| A GOG game can leave a beta channel: an empty `branch` leaves, an absent one stays | 9cf9b59afa |
| An Epic update installs no DLC the user left out, and updates each installed DLC by its own name | 043851ac21 |
| The main window is found after a store page has been opened | b11aab7f04 |

Nothing was run in the app, on Windows or on Linux. The live checks are in
`.planning/todos/pending/2026-12-29-live-checks-of-batch-261229-c3d.md`, marked `fx4`.

## After the review

One independent review found nothing critical. Fixed from it, each test-first: a GOG game installed on a beta channel now records it (it never did, so its
first update left the beta); an installed Epic DLC that the account no longer has is left alone; an outdated Epic DLC is offered as an update of its game,
because it has no card of its own. Left as they are: the source gate cannot see a lookup added inside a closure of a boot function.

## The GOG Linux fix that ships is the Linux machine's

The same bug was fixed on the Linux machine at the same time (`3e6ed59c2b`, `e94b83d611`). That version also asks for the owned games and puts back what
gogdl deletes anyway, so the merge keeps it whole and drops the check of `9cf9b59afa` and its tests.
