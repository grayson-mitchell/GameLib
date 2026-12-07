#!/bin/bash
# Launch Trash Goblin exactly as GameLib's launch.log shows (2026-11-30), plus a DLL-load trace.
# Usage: ./run.sh <label> [backend]   backend: "" (CrossOver default) | dxvk | d3dmetal | wined3d
set -u
LABEL=${1:?label}; BACKEND=${2:-}
HERE=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$HERE/../../.." && pwd)
OUT="$HERE/logs/$LABEL"; mkdir -p "$OUT"
APP=54f7949350c949c6a2c47f12e7b15636
export CX_BOTTLE=GameLib-legendary-$APP WINEESYNC=1 WINEMSYNC=1 WINE_FULLSCREEN_FSR=0 LD_PRELOAD=
export HEROIC_APP_NAME=$APP HEROIC_APP_RUNNER=legendary HEROIC_APP_SOURCE=epic STORE=egs GAMEID=umu-0
export LEGENDARY_CONFIG_PATH="$HOME/Library/Application Support/GameLib/legendaryConfig/legendary"
export WINEDEBUG=+loaddll,+process
[ -n "$BACKEND" ] && export CX_GRAPHICS_BACKEND=$BACKEND
CX=/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin
{ echo "label=$LABEL backend=${BACKEND:-default} start=$(date -u +%FT%TZ)"
  CX_BOTTLE=$CX_BOTTLE $CX/wine reg query "HKCU\\Software\\Epic Games\\EOS"; } > "$OUT/meta.txt" 2>&1
"$REPO/public/bin/arm64/darwin/legendary/legendary" launch $APP \
  --wine "$CX/wine" --language en > "$OUT/wine.log" 2>&1
echo "exit=$? end=$(date -u +%FT%TZ)" >> "$OUT/meta.txt"
