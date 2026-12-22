#!/bin/sh
# Package local build artifacts only. No tagging or publishing.
set -eu
cd "$(dirname "$0")/.."
. scripts/env.sh
scripts/windows.sh "$@"
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static -C link-arg=/DEBUG:NONE --remap-path-prefix=$PWD=/moread --remap-path-prefix=$HOME=/home/builder"
cargo xwin build --release --locked --target x86_64-pc-windows-msvc --xwin-arch x86_64 --manifest-path tools/Cargo.toml "$@"
bin=tools/target/x86_64-pc-windows-msvc/release/moread-corpus.exe
llvm-readobj --file-headers --coff-imports "$bin" >runs/corpus-pe.txt
grep -q IMAGE_FILE_MACHINE_AMD64 runs/corpus-pe.txt
grep -q IMAGE_SUBSYSTEM_WINDOWS_CUI runs/corpus-pe.txt
for info in runs/pe.txt runs/corpus-pe.txt; do
    grep -q 'DelayImportDescriptorSize: 0x0$' "$info"
    if grep -iE 'Name: (VCRUNTIME|MSVCP[0-9]|ucrtbase|api-ms-win-crt|WebView2|libcef|vulkan|python|node)' "$info"; then
        echo "Unexpected runtime DLL" >&2
        exit 1
    fi
done
stage=$(mktemp -d "$PWD/runs/kit.XXXXXX")
version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -1)
test -n "$version"
kit=MoRead-v$version-Windows-x64-checks.zip
out="dist/preview/$version"
cp "$out/MoRead.exe" scripts/acceptance.ps1 scripts/measure.ps1 tools/acceptance.md tests/fonts.md tests/selection.md tests/inline-code.md "$stage/"
cp "$bin" "$stage/MoRead-Corpus.exe"
cp docs/WINDOWS_ACCEPTANCE.md "$stage/CHECKS.md"
(
    cd "$stage"
    set -- MoRead.exe MoRead-Corpus.exe acceptance.ps1 measure.ps1 CHECKS.md acceptance.md fonts.md selection.md inline-code.md
    shasum -a 256 "$@" >SHA256SUMS.txt
    shasum -a 256 -c SHA256SUMS.txt
    export TZ=UTC COPYFILE_DISABLE=1
    touch -t 200001010000 "$@" SHA256SUMS.txt
    zip -X -q "$kit" "$@" SHA256SUMS.txt
    unzip -t "$kit"
)
cp "$stage/$kit" "$out/"
cd "$out"
shasum -a 256 MoRead.exe "$kit" >SHA256SUMS.txt
cat SHA256SUMS.txt
