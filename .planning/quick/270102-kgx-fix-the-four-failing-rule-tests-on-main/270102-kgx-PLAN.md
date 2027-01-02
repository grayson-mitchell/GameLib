---
phase: quick-270102-kgx
plan: 01
---

# Fix the four failing rule tests on main

Asked for by the operator on 2027-01-02. Done inline. Fix the code, not the rules:

1. `dev_drive.rs`: look the page up with `get_webview`; log the error kind under a name the log rule accepts.
2. `auto_cloud/sync.rs`: remove old save backups with `guarded_remove`.

Verify: the three jest suites; cargo test of the shell and of gamelib-steambridge.
