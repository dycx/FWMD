#!/bin/sh
# Optional developer checks. All diagnostics and screenshots stay under runs/.
set -eu
MOREAD_MMD=$(cd "${1:?Pass the path to the local Markdown test corpus}" && pwd)
export MOREAD_MMD
cd "$(dirname "$0")/.."
. scripts/env.sh
test -f "$MOREAD_MMD/01_public_standards/commonmark-0.31.2-spec.json"
mkdir -p runs/mmd
# Keep the diagram test in its own process, before any lazy diagram tables exist.
cargo test --release --locked --offline cold_diagram -- --ignored --nocapture
cargo test --release --locked --offline local_corpus -- --ignored --nocapture
