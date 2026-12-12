#!/usr/bin/env bash
# Spike 098: first-exec vs second-exec time of freshly linked cargo test binaries.
# usage: run.sh <label>   (label: baseline | exempt). Builds a throwaway crate OUTSIDE the repo.
set -u
LABEL="${1:?label}"; N="${N:-8}"
ROOT="${SPIKE_ROOT:?set SPIKE_ROOT to a scratch dir}"
CRATE="$ROOT/crate-$LABEL"; export CARGO_TARGET_DIR="$ROOT/target-$LABEL"
rm -rf "$CRATE" "$CARGO_TARGET_DIR"; mkdir -p "$CRATE/src" "$CRATE/tests"
printf '[package]\nname="spike098"\nversion="0.0.0"\nedition="2021"\n[workspace]\n' > "$CRATE/Cargo.toml"
echo "" > "$CRATE/src/lib.rs"
STAMP="$(date +%s%N)-$LABEL-$$"
PAD_MB="${PAD_MB:-0}"
if [ "$PAD_MB" -gt 0 ]; then head -c $((PAD_MB*1048576)) /dev/urandom > "$CRATE/tests/pad.bin"; fi
for i in $(seq 1 "$N"); do
  if [ "$PAD_MB" -gt 0 ]; then
    printf '// %s %s\nstatic PAD: &[u8] = include_bytes!("pad.bin");\n#[test] fn t(){ assert_eq!(1+1,2); assert!(std::hint::black_box(PAD).len() > %s); }\n' "$STAMP" "$i" "$i" > "$CRATE/tests/t$i.rs"
  else
    printf '// %s %s\n#[test] fn t(){ assert_eq!(1+1,2); }\n' "$STAMP" "$i" > "$CRATE/tests/t$i.rs"
  fi
done
cd "$CRATE"
BUILD0=$(python3 -c 'import time;print(time.time())')
nice -n 10 cargo test --no-run --message-format=json 2>/dev/null \
  | python3 -c 'import sys,json
for l in sys.stdin:
    try: m=json.loads(l)
    except: continue
    if m.get("reason")=="compiler-artifact" and m.get("executable") and m["target"]["kind"]==["test"]: print(m["executable"])' \
  | sort > "$ROOT/bins-$LABEL.txt"
BUILD1=$(python3 -c 'import time;print(time.time())')
echo "label=$LABEL pad_mb=$PAD_MB load=$(sysctl -n vm.loadavg) build_s=$(python3 -c "print(round($BUILD1-$BUILD0,1))") bins=$(wc -l < "$ROOT/bins-$LABEL.txt")"
echo "bin first_s second_s third_s"
while read -r b; do
  t() { python3 - "$b" <<'PY'
import subprocess,sys,time
t=time.time(); subprocess.run([sys.argv[1],"-q"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); print(round(time.time()-t,3),end="")
PY
  }
  a=$(t); b2=$(t); c=$(t)
  echo "$(basename "$b" | cut -c1-8) $a $b2 $c"
done < "$ROOT/bins-$LABEL.txt"
