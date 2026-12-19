#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
b=./target/release/moread
wc -c "$b"
for arg in "" corpus/small.md corpus/mixed-01.md; do
  "$b" --bench $arg
done
"$b" --bench corpus/mixed-*.md
