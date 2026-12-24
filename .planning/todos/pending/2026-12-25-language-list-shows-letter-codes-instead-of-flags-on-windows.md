---
created: 2026-12-25
title: The language list on the sign-in screen shows two-letter codes instead of flags on Windows
area: ui
severity: minor
platform: windows
ready: code
files: []
---

## Problem

99-20 Sitting W, seen on 0.16.0. On the login screen the language choices show a two-letter code beside each name where the
Mac shows a flag. Windows draws no flag emoji (regional indicator pairs render as their letters, in WebView2 as in Edge).

## Fix

Use flag images (or no flag) instead of emoji, or hide the flag on Windows. Decide which; the codes are not wrong, only
not what was designed.
