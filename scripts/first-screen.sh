#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
bin=${1:-./target/release/moread}
wc -c "$bin"
for round in 1 2 3 4 5; do
    for name in mixed-01 bytes-256000000; do
        echo "case=$name round=$round"
        "$bin" --bench "corpus/$name.md"
    done
done
echo case=blank
"$bin" --bench
echo case=small
"$bin" --bench corpus/small.md
echo case=tabs
"$bin" --bench corpus/mixed-*.md
echo case=huge
"$bin" --bench corpus/huge.md
