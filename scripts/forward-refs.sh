#!/bin/sh
# Generate fixtures first with tools/Cargo.toml and --progressive.
set -eu
cd "$(dirname "$0")/.."
bin=${1:-./target/release/moread}
dir=${2:-runs/forward}
for round in 1 2 3; do
    for sample in mixed-256 late-256; do
        echo "case=$sample round=$round"
        "$bin" --bench "$dir/$sample.md"
    done
done
