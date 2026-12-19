#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p runs
for name in blank small mixed-01; do
    file=""
    if [ "$name" != blank ]; then file="corpus/$name.md"; fi
    "${1:-./target/release/moread}" --idle-probe $file &
    pid=$!
    while kill -0 "$pid" 2>/dev/null; do
        ps -o pid=,etime=,rss= -p "$pid" || break
        sleep 1
    done >"runs/idle-$name.tsv"
    wait "$pid"
    tail -10 "runs/idle-$name.tsv" | awk -v label="$name" 'BEGIN { peak=0 } {if ($3>peak) peak=$3} END {print label, peak, "KiB peak of final 10 samples"}'
done
