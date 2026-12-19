# Run from repository root, or use a standard rustup installation.
if [ -x "$PWD/.toolchain/cargo/bin/cargo" ]; then
  export CARGO_HOME="$PWD/.toolchain/cargo" RUSTUP_HOME="$PWD/.toolchain/rustup"
  export PATH="$CARGO_HOME/bin:$PATH"
fi
export PATH="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin:$PATH"
export XWIN_CACHE_DIR="$PWD/.toolchain/xwin"
