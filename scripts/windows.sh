#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
. scripts/env.sh
version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -1)
test -n "$version"
out="dist/preview/$version"
mkdir -p runs "$out"
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static -C link-arg=/DEBUG:NONE --remap-path-prefix=$PWD=/moread --remap-path-prefix=$HOME=/home/builder"
cargo xwin build --release --locked --target x86_64-pc-windows-msvc --xwin-arch x86_64 "$@"
bin=target/x86_64-pc-windows-msvc/release/moread.exe
llvm-readobj --file-headers --coff-imports "$bin" >runs/pe.txt
grep -i 'Name: .*dll' runs/pe.txt | sort -fu
if grep -iE 'Name: (VCRUNTIME|MSVCP[0-9]|ucrtbase|api-ms-win-crt|WebView2|libcef|vulkan|python|node)' runs/pe.txt; then
  echo "Unexpected runtime DLL" >&2
  exit 1
fi
grep -q 'IMAGE_FILE_MACHINE_AMD64' runs/pe.txt
grep -q 'IMAGE_SUBSYSTEM_WINDOWS_GUI' runs/pe.txt
cp "$bin" "$out/MoRead.exe"
wc -c "$out/MoRead.exe"
shasum -a 256 "$out/MoRead.exe"
