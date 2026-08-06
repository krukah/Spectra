#!/usr/bin/env bash
# Run the host-runnable tests for the pure-core modules (dot11, protocol).
# They are core-only, so they build under plain stable Rust — no espup needed.
# Works by assembling a throwaway std crate in a temp dir.
set -euo pipefail

SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/../esp32s2-sniffer/src" && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

mkdir -p "$WORK/src"
cat > "$WORK/Cargo.toml" <<'EOF'
[package]
name = "flips-core-tests"
version = "0.0.0"
edition = "2021"
EOF

cp "$SRC/dot11.rs" "$SRC/protocol.rs" "$WORK/src/"
cat > "$WORK/src/lib.rs" <<'EOF'
pub mod dot11;
pub mod protocol;
EOF

cd "$WORK"
cargo test "$@"
