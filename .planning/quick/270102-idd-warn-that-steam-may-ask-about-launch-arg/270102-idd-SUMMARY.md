---
phase: quick-270102-idd
plan: 01
status: complete
completed: 2027-01-02
requirements: [QUICK-270102-idd]
---

# Say that Steam may ask about the arguments of a game started without Steam: summary

Commit `c57781a1c0`. Frontend only.

- Under the launch arguments a note says that the game may still ask Steam to start it, that Steam then asks about the arguments,
  perhaps behind the game, and that Steam won't start the game again until that is answered.
- It shows for a Steam game with Launch without Steam on, arguments set, and a verdict of `steam-api` or `unknown`: the rule of the
  switch's own warning. The verdict is asked for only when the other conditions hold.
- The new text is in the translation baseline, written from the staged catalog so that no other uncommitted key got in.

## Decided

- The first of the todo's two options. Reading Steam's log for `ShowGameArgs` would tell the user only after the fact.
- The cause is not removed: the game calls Steam because it was not given its app id, and D-04 of 261229-vij rules that out.
- The note also shows for bridge games. The one tried (Avernum 5) was not asked about, so there it may warn for nothing.

## Verified

- The 581 settings tests pass, 8 of them new; type check, eslint and prettier are clean. The translation gate has no hard failure on
  the committed content.

## Not verified

- In the running app: live check F21. Whether Steam on Windows and Linux asks the same is still not known.

## Process

Planned and carried out in the main session, without the planner and executor agents.
