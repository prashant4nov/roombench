#!/usr/bin/env bash
# Runs the factorial matrix and writes results.csv.
# Usage: ./run_matrix.sh [store_path]   (default: ./rooms.bin)
# Env:   SIZES="4 256 4096"  (working sets, MiB; store is created at max size)
#        THREADS="1 4 8"     REPS=3
# macOS: cold runs need `sudo purge` (you may be prompted for your password).
set -euo pipefail
cd "$(dirname "$0")"
STORE="${1:-./rooms.bin}"
SIZES="${SIZES:-4 256 4096}"
THREADS="${THREADS:-1 4}"
REPS="${REPS:-3}"
cargo build --release >/dev/null 2>&1
B=./target/release/roombench
MAX=$(for s in $SIZES; do echo $s; done | sort -n | tail -1)
[ -f "$STORE" ] && [ "$(stat -f%z "$STORE" 2>/dev/null || stat -c%s "$STORE")" -ge $((MAX*1024*1024)) ] || $B make "$STORE" "$MAX"

purge_cache() {
  if [ "$(uname)" = "Darwin" ]; then sudo purge; else sync; fi
}

OUT=results.csv
echo "rep,$($B header)" > "$OUT"
for rep in $(seq 1 "$REPS"); do
 for ws in $SIZES; do
  for pat in seq stride rand hot; do
   for mode in tput lat; do
    for th in $THREADS; do
     [ "$mode" = lat ] && [ "$th" != 1 ] && continue   # latency chains: 1 thread
     for cache in warm cold; do
      # procedural addressing has no storage: warm only
      for method in proc mmap pread; do
       [ "$method" = proc ] && [ "$cache" = cold ] && continue
       ops=4000000
       [ "$method" = pread ] && ops=1000000
       [ "$mode" = lat ] && ops=640000
       if [ "$cache" = cold ]; then
         ops=20000                       # cold random I/O is slow; keep runs short
         [ "$pat" = seq ] && ops=200000
         purge_cache
       fi
       echo "[rep $rep] $method $pat $mode th=$th ws=${ws}MiB $cache" >&2
       echo "$rep,$($B run --file "$STORE" --method $method --pattern $pat --mode $mode --threads $th --ws-mib $ws --ops $ops --cache $cache)" >> "$OUT"
      done
     done
    done
   done
  done
 done
done
echo "done -> $OUT" >&2
