#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p runs
probe() {
  name=$1
  shift
  "${FWMD_BIN:-./target/release/moread}" --stress "$@" >"runs/$name.log" &
  pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    ps -o pid=,rss=,etime= -p "$pid" || break
    sleep 0.2
  done >"runs/$name-rss.txt"
  wait "$pid"
  tail -n 2 "runs/$name.log"
}
for count in 5 10 20; do
  set --
  k=1
  while [ "$k" -le "$count" ]; do
    set -- "$@" "$(printf 'corpus/mixed-%02d.md' "$k")"
    k=$((k+1))
  done
  probe "${FWMD_RUN:-final}-$count" "$@"
done
probe "${FWMD_RUN:-final}-scroll" corpus/mixed-01.md
