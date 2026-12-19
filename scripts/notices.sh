#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
. scripts/env.sh
export LC_ALL=C
root="${CARGO_HOME:-$HOME/.cargo}/registry/src"
cargo tree --offline --target x86_64-pc-windows-msvc --prefix none --locked --format '{p}' | awk '$1!="moread" && $1!="mermaid-rs-renderer" {sub(/^v/,"",$2);print $1 "-" $2}' | sort -u |
while read -r package; do
  for dir in "$root"/*/"$package"; do
    [ -d "$dir" ] || continue
    find "$dir" -maxdepth 1 -type f \( -iname 'license*' -o -iname 'copying*' -o -iname 'notice*' \) | sort
  done
done | awk '{
  path=$0; n=split(path,parts,"/"); t="";
  while((getline line <path)>0) t=t line "\n";
  close(path);
  if(!(t in lookup)){lookup[t]=++m; content[m]=t}
  k=lookup[t]; packages[k]=packages[k] " " parts[n-1]
}END{
 for(i=1;i<=m;i++)print "----" packages[i] " ----\n" content[i]
}' > licenses/Windows-dependencies.txt
for package in harfrust-0.5.2 clipboard-win-5.5.0; do
  echo "---- $package ----"
  grep -E '^(authors|license|repository) =' "$root"/*/"$package"/Cargo.toml
done >>licenses/Windows-dependencies.txt
