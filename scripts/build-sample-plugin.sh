#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

if [[ -z "${CARGO_TARGET_DIR:-}" ]]; then
    cargo_target_dir="$repo_root/target"
elif [[ "${CARGO_TARGET_DIR}" = /* ]]; then
    cargo_target_dir="${CARGO_TARGET_DIR}"
else
    cargo_target_dir="$repo_root/${CARGO_TARGET_DIR}"
fi
export CARGO_TARGET_DIR="$cargo_target_dir"

manifest_path="$repo_root/plugins/examples/campus-dual-table/manifest.json"
wasm_path="$cargo_target_dir/wasm32-unknown-unknown/release/campus_dual_table.wasm"
output_path="$repo_root/samples/plugins/campus-dual-table.etplugin"
memory_flag="-C link-arg=--max-memory=268435456"

if [[ -n "${RUSTFLAGS:-}" ]]; then
    build_rustflags="${RUSTFLAGS} ${memory_flag}"
else
    build_rustflags="${memory_flag}"
fi

RUSTFLAGS="$build_rustflags" cargo build \
    --manifest-path "$repo_root/plugins/examples/campus-dual-table/Cargo.toml" \
    --target wasm32-unknown-unknown \
    --release \
    --locked

cargo run \
    --locked \
    -p topo-plugin \
    --bin etplugin-pack \
    -- \
    --manifest "$manifest_path" \
    --wasm "$wasm_path" \
    --output "$output_path"
