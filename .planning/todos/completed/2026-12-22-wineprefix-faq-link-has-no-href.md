---
created: 2026-12-22T00:00:00Z
title: The WinePrefix FAQ line in the Wine prefix help box is an anchor with no href, so it looks like plain text
area: settings
severity: minor
platform: any
ready: code
files:
  - src/frontend/screens/Settings/components/WinePrefix.tsx
resolved: 2026-12-29
resolution: "Quick 261229-c3f. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

Phase 98.5 live gate, item 56, launch 29 (operator): the last line of the Wine prefix (i) box is an `<a>` with no `href` wrapping a
clickable span, so it renders as plain text; clicking it does open the browser.

## Fix direction

Give the line a real link (an `href` to the FAQ page, opened through the same external-link call the click handler already uses)
or make it a button styled as a link; keep the click opening the browser. Add a render test that the element is a link with its
target.

Source: the `test: 56` gap entry in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).
