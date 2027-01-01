---
created: 2027-01-01
title: "A failed Steam uninstall does not say in the log which file was locked"
area: steam-uninstall
severity: minor
platform: windows
ready: code
files:
  - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
---

## Problem

Seen on Windows in live check E12 (spike 100, `uninstall-windows-locked-2.jsonl`). Another program held `Data/G1584.bmp` of Avernum 5 open. The
uninstall failed after two tries, as it should, but the log did not name that file. It said "1132 files left" and named 20 others.

The folder removal stops at the first file it cannot delete, so most of a game can still be there. `leftover_names` then names only the newest 20
files. The locked file is among them only by luck, as in `uninstall-windows-locked-1.jsonl`. The reason is lost too: the log says `Uncategorized`,
the error's kind, and not its code (a sharing violation is 32).

## Solution

Log the path, relative to the game's folder, of the file whose removal failed, and the error's code. `remove_dir_all` does not report the path, so
find it on failure, or remove the files one by one. No absolute path in the log (T-80-14).

## Fixed 2027-01-01

The warning now gives the error's code and, on Windows, first names up to five files or folders that another program keeps from being deleted:
`try 1 failed (Uncategorized, os error 32), cannot be deleted: "Data/G1262.bmp" (os error 32); 1340 files left: ...`. GameLib asks Windows about
each leftover by opening it for deletion, which deletes nothing. The removal itself did not change. Passed live in E12
(`uninstall-windows-locked-3-fixed.jsonl`) with a file that is not among the 20 newest.

Not covered: a program file that is running can be opened this way and still not be deleted, so it is not named, only the code is logged. On Linux
and macOS the code is new, and nothing is named beyond the 20 newest leftovers; E12 is still open on Linux.
