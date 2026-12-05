---
phase: quick-261206-bns
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/icons/icon-macos-1024.png
  - src-tauri/icons/icon.icns
autonomous: true
requirements:
  - "quick:261206-bns macOS Dock/app-switcher icon carries the user-approved variant C deep-blue rounded-square background"

estimate:
  tokens: 25000
  raw_tokens: 25000
  tasks: 1
  confidence: low

must_haves:
  truths:
    - "The macOS bundle icon (src-tauri/icons/icon.icns) is the approved variant C: a 824px rounded-square body (radius 185, 100px transparent margin) on a 1024 canvas, filled with a vertical gradient rgb(40,92,200) to rgb(12,36,110), with the cat artwork centred and clipped to it"
    - "The 1024 entry inside icon.icns is pixel-identical to the checked-in master src-tauri/icons/icon-macos-1024.png, whose sha256 equals the approved scratchpad render (49ab24c6b1acfa265d2a8cf4ede1ce036c56cbdbfc34cd8d7fe4328977f5c604)"
    - "icon.icns carries the full 10-entry iconset (16, 32, 128, 256, 512 at @1x and @2x), every entry with a transparent corner so macOS 26 sees a full squircle and stops drawing its light grey box"
    - "Nothing outside macOS changes: icon.png, icon.ico, 32x32.png, 64x64.png, 128x128.png, 128x128@2x.png, public/, tray assets and every tauri*.conf.json are byte-identical to d471d9ea2"
  artifacts:
    - path: "src-tauri/icons/icon-macos-1024.png"
      provides: "Checked-in 1024x1024 RGBA master for the macOS icon, so icon.icns is rebuildable with macOS built-ins (sips + iconutil) without the scratchpad"
    - path: "src-tauri/icons/icon.icns"
      provides: "macOS app bundle icon built from the master (full iconset)"
  key_links:
    - from: "src-tauri/tauri.conf.json"
      to: "src-tauri/icons/icon.icns"
      via: "bundle.icon lists icons/icon.icns; the macOS bundler copies a listed .icns as-is, and tauri-codegen embeds the first listed .icns as the macOS app icon in dev builds"
    - from: "src-tauri/icons/icon-macos-1024.png"
      to: "src-tauri/icons/icon.icns"
      via: "sips -z downscales plus a verbatim copy as icon_512x512@2x.png, packed by iconutil -c icns"
---

<objective>
Give the macOS app icon (Dock and app switcher) the user-approved deep-blue rounded-square background (variant C) so macOS 26 stops boxing the transparent-background cat in a light grey squircle.

Purpose: macOS 26 puts any app icon that does not fill a full squircle inside a grey plate. The current icon.icns is the transparent cat from icon.png; the approved render fills the Apple icon grid with a blue squircle body, so the system draws it as-is.
Output: a checked-in 1024 master PNG (src-tauri/icons/icon-macos-1024.png) and a regenerated src-tauri/icons/icon.icns built from it. No code or config changes.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md

Facts established at plan time (2026-12-06, HEAD d471d9ea2), so the executor does not need to re-derive them:

- Locked scope (user decisions): variant C only; macOS only; regenerate src-tauri/icons/icon.icns; do NOT change src-tauri/icons/icon.png, src-tauri/icons/icon.ico, src-tauri/icons/32x32.png, src-tauri/icons/64x64.png, src-tauri/icons/128x128.png, src-tauri/icons/128x128@2x.png, public/icon.png or any tray asset. The menu-bar tray glyph is a template image and out of scope.
- Approved render: /private/tmp/claude-501/s/664444160592/scratchpad/icon-C-deep-blue.png, 1024x1024 RGBA, sha256 49ab24c6b1acfa265d2a8cf4ede1ce036c56cbdbfc34cd8d7fe4328977f5c604. It was produced by /private/tmp/claude-501/s/664444160592/scratchpad/mkicon.py (Pillow, run with /private/tmp/claude-501/s/664444160592/scratchpad/venv/bin/python -I). Pillow is NOT a repo dependency and must not become one.
- Generator parameters (record these in the SUMMARY; the scratchpad is not durable): canvas 1024; body 824 (100px margin each side); corner radius 185; vertical gradient top rgb(40,92,200) to bottom rgb(12,36,110); cat from src-tauri/icons/icon.png cropped to its alpha>40 bounding box, LANCZOS-scaled so its longer side is int(824*0.76) = 626px, centred, alpha clipped to the rounded-square mask.
- Sampled pixels of the approved render: (0,0) = (0,0,0,0); (512,110) = (36,85,190,255); (512,912) = (15,42,119,255).
- src-tauri/tauri.macos.conf.json does NOT override bundle.icon (it sets only bundle.resources and bundle.macOS), so no macOS config change is needed. src-tauri/tauri.conf.json bundle.icon already lists icons/icon.icns. tauri-codegen 2.6.3 (context.rs lines 246-263) embeds the first listed .icns as the macOS app icon in dev builds, so the same file also drives the dev Dock icon.
- Plan-time dry run in the scratchpad (sips downscales + verbatim 1024 copy + iconutil -c icns) produced a 987 KB icns that iconutil round-trips to 10 entries, with the extracted 1024 pixel-identical to the master. The current icon.icns (sha256 4bcfe56071ee5a121949abe73f84e78685b4285999478f4c5b48fa4058cebf2b, last changed in 83dc57a76) is transparent at (512,110).
- .husky/pre-commit passes binaries through (no inferable parser exits 0), so committing .png/.icns does not trip the hook.
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Check in the approved variant C master and rebuild icon.icns from it (source PNG to iconset to the icns the macOS bundle uses)</name>
  <files>src-tauri/icons/icon-macos-1024.png, src-tauri/icons/icon.icns</files>
  <precondition>/private/tmp/claude-501/s/664444160592/scratchpad/icon-C-deep-blue.png exists with sha256 49ab24c6b1acfa265d2a8cf4ede1ce036c56cbdbfc34cd8d7fe4328977f5c604, and /private/tmp/claude-501/s/664444160592/scratchpad/venv/bin/python -I can import PIL. If either fails, halt and report: do not regenerate or substitute a render, because the user approved that exact file.</precondition>
  <action>
1. Assert the precondition sha256 with shasum -a 256. Then copy the approved render byte-for-byte with cp to src-tauri/icons/icon-macos-1024.png. Do not re-encode, resample, strip or optimise it (no sips, Pillow or pngcrush on the master): the checked-in file must hash identically to the approved render, so the repo copy is provably the image the user signed off on (user decision: variant C).

2. Build the iconset OUTSIDE the repo, in /private/tmp/claude-501/s/664444160592/scratchpad/icns-build/icon.iconset (rm -rf it first, then mkdir -p). It must contain exactly these 10 files, all derived from src-tauri/icons/icon-macos-1024.png: icon_16x16.png (16), icon_16x16@2x.png (32), icon_32x32.png (32), icon_32x32@2x.png (64), icon_128x128.png (128), icon_128x128@2x.png (256), icon_256x256.png (256), icon_256x256@2x.png (512), icon_512x512.png (512), icon_512x512@2x.png (1024). Produce every downscale with macOS sips (sips -z SIZE SIZE master --out file). Produce icon_512x512@2x.png with a plain cp of the master, never through sips, so the 1024 entry stays pixel-identical to the master.

3. Pack it with iconutil -c icns on that iconset directory, writing -o src-tauri/icons/icon.icns (overwrites the current transparent-cat icns in place; the filename stays the same, so src-tauri/tauri.conf.json bundle.icon needs no edit). Use only macOS built-ins (sips, iconutil) for the build so it is reproducible from the checked-in master without Pillow.

4. Touch nothing else. In particular leave src-tauri/icons/icon.png, src-tauri/icons/icon.ico, src-tauri/icons/32x32.png, src-tauri/icons/64x64.png, src-tauri/icons/128x128.png, src-tauri/icons/128x128@2x.png, public/icon.png, the tray assets and every src-tauri/tauri*.conf.json exactly as they are: they serve Windows, Linux, the default window icon and the menu-bar tray, all out of scope (user decision: macOS only). Do not add Pillow, a generator script, or the iconset directory to the repo.

5. Commit only the two paths (git add src-tauri/icons/icon-macos-1024.png src-tauri/icons/icon.icns, never git add -A), with a commit message whose body records the build recipe: the sha256 of the master, and the sips/iconutil steps above.

6. In the SUMMARY, record: the generator parameters listed in the context block (so the master can be regenerated from icon.png if the scratchpad is gone), the exact sips/iconutil rebuild recipe, the old and new icon.icns sha256 and size, and the user's live check (see the output section). Formatter check: not applicable, see the verify block.
  </action>
  <verify>
    <automated>S=/private/tmp/claude-501/s/664444160592/scratchpad; V=$S/icns-verify; rm -rf "$V" && mkdir -p "$V" && shasum -a 256 src-tauri/icons/icon-macos-1024.png | grep -q '^49ab24c6b1acfa265d2a8cf4ede1ce036c56cbdbfc34cd8d7fe4328977f5c604 ' && iconutil -c iconset src-tauri/icons/icon.icns -o "$V/rt.iconset" && [ "$(ls "$V/rt.iconset" | wc -l | tr -d ' ')" = 10 ] && sips -g pixelWidth "$V/rt.iconset/icon_512x512@2x.png" | grep -q 'pixelWidth: 1024$' && sips -g pixelHeight "$V/rt.iconset/icon_512x512@2x.png" | grep -q 'pixelHeight: 1024$' && "$S/venv/bin/python" -I -c "import sys; from PIL import Image, ImageChops; a,b,s=(Image.open(p).convert('RGBA') for p in sys.argv[1:4]); assert ImageChops.difference(a,b).getbbox() is None, 'icns 1024 differs from master'; assert b.getpixel((0,0))[3]==0, ('corner', b.getpixel((0,0))); assert b.getpixel((512,110))==(36,85,190,255), ('top', b.getpixel((512,110))); assert b.getpixel((512,912))==(15,42,119,255), ('bottom', b.getpixel((512,912))); assert s.size==(16,16) and s.getpixel((0,0))[3]==0, ('s16', s.size); print('pixels ok')" src-tauri/icons/icon-macos-1024.png "$V/rt.iconset/icon_512x512@2x.png" "$V/rt.iconset/icon_16x16.png" && echo ICON-VERIFY-OK # [HEAD=error:1 EXPECT==0 @d471d9ea2]</automated>
    Baseline note (exit status; success prints "pixels ok" then ICON-VERIFY-OK): at HEAD it stops at the master sha256 step because the master is absent; the pixel step run against the HEAD icns fails with "icns 1024 differs from master" (HEAD pixel (512,110) is (0,0,0,0)). A plan-time dry run of the same build steps in the scratchpad printed "pixels ok".
    <automated>L=$( { git diff --name-only d471d9ea2 -- src-tauri/icons public src-tauri/tauri.conf.json src-tauri/tauri.macos.conf.json src-tauri/tauri.linux.conf.json src-tauri/tauri.windows.conf.json && git ls-files --others --exclude-standard -- src-tauri/icons public; } ) && [ "$(printf '%s\n' "$L" | LC_ALL=C sort -u | tr '\n' ',')" = 'src-tauri/icons/icon-macos-1024.png,src-tauri/icons/icon.icns,' ] && echo SCOPE-OK # [HEAD=error:1 EXPECT==0 @d471d9ea2]</automated>
    Baseline note (exit status): at HEAD no path under icons, public or the tauri configs differs, so the list is empty and the comparison fails; after the task it is exactly the two paths. Both git commands run before the list is compared, so a failing git fails the gate instead of reading as clean. Holds before the task commit (the master is untracked) and after it (both paths diff against d471d9ea2).
    <automated>OUT=$(npx jest src/backend/__tests__/tauriConf.test.ts -t 'icon set' 2>&1); RC=$?; printf '%s\n' "$OUT" | tail -6; [ "$RC" -eq 0 ] # [HEAD=4 EXPECT==4 @d471d9ea2 GUARD MUTATION: removing src-tauri/icons/icon.icns turns the every-bundle.icon-path-exists test red]</automated>
    Baseline note (icon-set tests passed, 52 skipped at HEAD and after). Regression guard only: every bundle.icon path still exists and the config is untouched.
    Formatter check omitted, by design: both written paths are binary. npx prettier --file-info reports { "ignored": false, "inferredParser": null } for src-tauri/icons/icon-macos-1024.png and src-tauri/icons/icon.icns, and npx prettier --check on them errors "No parser could be inferred" (measured at plan time), so no prettier run can prove anything about them. No JSON or text file is written by this task.
  </verify>
  <done>src-tauri/icons/icon-macos-1024.png is committed and hashes to 49ab24c6b1acfa265d2a8cf4ede1ce036c56cbdbfc34cd8d7fe4328977f5c604; src-tauri/icons/icon.icns is rebuilt from it, round-trips through iconutil to 10 entries, its 1024 entry is pixel-identical to the master with a transparent corner and the blue gradient at (512,110)=(36,85,190,255) and (512,912)=(15,42,119,255); the scope guard lists exactly those two paths; the tauriConf icon-set tests still pass 4/4; the SUMMARY records the generator parameters, the rebuild recipe and the user's live check.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| scratchpad to repo | A binary asset from a session scratchpad directory (outside the repo, writable by the local user) is copied into a shipped bundle resource |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261206-bns-01 | Tampering | src-tauri/icons/icon-macos-1024.png (copied from the scratchpad render) | low | mitigate | The precondition and the first automated verify pin the master to sha256 49ab24c6b1acfa265d2a8cf4ede1ce036c56cbdbfc34cd8d7fe4328977f5c604, the hash of the render the user approved; a substituted or altered file fails the task |
| T-261206-bns-02 | Tampering | src-tauri/icons/icon.icns (macOS bundle resource) | low | mitigate | Built only with macOS system tools (/usr/bin/sips, /usr/bin/iconutil) from the pinned master; the verify round-trips it and asserts the 1024 entry is pixel-identical to the master |
| T-261206-bns-03 | Denial of Service | Windows/Linux icons, tray, tauri*.conf.json | low | mitigate | Scope-guard verify asserts only the two macOS icon paths differ from d471d9ea2; the tauriConf icon-set tests confirm every bundle.icon path still exists |
| T-261206-bns-SC | Tampering | npm/pip/cargo installs | low | accept | No package is installed by this plan. Pillow lives in a pre-existing scratchpad venv, used only for read-only pixel assertions in verify, and is not added to the repo |
</threat_model>

<verification>
- The three automated gates in Task 1 pass: ICON-VERIFY-OK, SCOPE-OK, and the tauriConf icon-set tests at 4 passed.
- git show --stat HEAD for the task commit lists exactly src-tauri/icons/icon-macos-1024.png and src-tauri/icons/icon.icns.
- No iconset directory, generator script or Pillow reference was added under the repo.
</verification>

<success_criteria>
- The macOS bundle icon is the approved variant C (deep-blue gradient squircle, cat centred), reproducible from the checked-in master with sips + iconutil alone.
- Windows, Linux, the default window icon and the tray are unchanged.
- The user's live check (not automatable, recorded in the SUMMARY for them): a bundled macOS build (pnpm tauri build, or the release artifact) shows the blue icon in the Dock and the Cmd-Tab switcher with no grey box. pnpm tauri:dev also embeds icon.icns as the Dock icon, but only when src-tauri/src/main.rs recompiles (generate_context! reads it at compile time); if dev still shows the old icon, touch src-tauri/src/main.rs and relaunch, and the Dock's own icon cache may need a relaunch of the Dock (killall Dock) for a bundled .app that was already pinned.
</success_criteria>

<output>
Create `.planning/quick/261206-bns-give-the-macos-app-icon-a-deep-blue-roun/261206-bns-SUMMARY.md` when done
</output>
