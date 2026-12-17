# Phase 98: Shell cutover - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-17
**Phase:** 98-shell-cutover
**Areas discussed:** What quitting does, What a link does, Features not worth porting, Shape of the live gate

Todos folded: 93 download-queue live checks, retire 15 orphaned channels, retire dead presence hooks.

---

## What quitting does

### Quit while a download is running

| Option | Description | Selected |
|--------|-------------|----------|
| Ask, say it resumes | Keep the prompt, with text saying the download picks up next time | ✓ |
| Quit without asking | Nothing is lost, so no prompt | |
| Keep today's text | Pure port; text keeps saying quitting stops the download | |

### Quit while a game is running

| Option | Description | Selected |
|--------|-------------|----------|
| Cancel or close the game | As today: stay, or quit and end the game | ✓ |
| Add "Quit, keep playing" | Third button; misses play time and after-exit cloud save | |
| Hide instead of quitting | Hide, then exit by itself after the game closes | |

**Notes:** Confirmed one quit path for menu, window close (no exit-to-tray), tray Quit and Ctrl+Q.

---

## What a link does

### A link that just opens a screen?

| Option | Description | Selected |
|--------|-------------|----------|
| No, launch links only | "Right screen" = launch, or install prompt leading to the install dialog | ✓ |
| Add a game-page link | New `gamelib://game?...` | |

### Link to a game not in the library

| Option | Description | Selected |
|--------|-------------|----------|
| Show a message | Bring GameLib forward; `--no-gui` shows it then exits on dismiss | ✓ |
| Open the library | Bring GameLib forward with no message | |
| Keep it silent | Log only, as today | |

### Link-supplied arguments and alternative exe

| Option | Description | Selected |
|--------|-------------|----------|
| Keep, with the confirm | Same rules as today, default answer Don't launch | ✓ |
| Drop them entirely | A link can only say which game | |
| You decide | Leave it to research | |

---

## Features not worth porting

### Which to drop

| Option | Description | Selected |
|--------|-------------|----------|
| Port all four | Release check + changelog, login background art, Snap warning, Reset GameLib | ✓ |
| Drop only the Snap warning | Port the other three | |
| I'll say which | Free text | |

**Notes:** First asked as a multi-select, which came back unanswered; re-asked as a single choice.

### Rule for other hard-to-port features

| Option | Description | Selected |
|--------|-------------|----------|
| Ask me per feature | Port by default; proposed drops listed for approval (recommended) | |
| Port everything, no exceptions | Parity is a hard rule | |
| Planner may drop minor ones | Drops on its own and lists them in the summary | ✓ |

---

## Shape of the live gate

### Timing

| Option | Description | Selected |
|--------|-------------|----------|
| Once, at the end | One gate on the final tree, as in 95–97 | ✓ |
| Smoke + final gate | Short check after the switch to Rust boot, then the full gate | |
| After every sub-phase | A live check per sub-phase | |

### The signed-build upgrade check (Phase 93 check 4)

| Option | Description | Selected |
|--------|-------------|----------|
| Move it to Phase 99 | Joins 99's signed update-from-previous-release test | ✓ |
| Keep it in 98 | 98's gate includes a signed, notarized build | |

### Platforms

| Option | Description | Selected |
|--------|-------------|----------|
| Mac by hand, others in CI | Windows/Linux live checks join the Phase 99 list | ✓ |
| All three by hand | All three machines before 98 closes | |
| Mac + Windows | Linux in CI only | |

---

## Claude's Discretion

- Crate/module layout and cutover order
- How the dev vault is compiled out of release builds
- What replaces `processGuards` and the dead-sidecar dialog
- How the Ctrl+Q/K/J/L hotkeys are served
- Exact wording of the new strings

## Deferred Ideas

- A `gamelib://game` link that opens a game's page without launching it
