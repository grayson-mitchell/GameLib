---
phase: quick-270102-fix
plan: 01
---

# A moving bar instead of a percent on the "Managed by Steam" rows

Todo: `2027-01-02-the-percent-of-a-steam-update-row-is-wrong-show-a-moving-bar.md`. Planned and run inline, with no planner or executor agent.

1. `SteamManagedItem`: no percent and no size on any row, those handed to Steam included (agreed with the operator). The bar moves like
   `downloadHero-indeterminate`, stands still under reduced motion, and has no `aria-valuenow`.
2. Verify: jest of the Downloads page and the theme tests, codecheck, eslint, prettier, and a look in the app.
