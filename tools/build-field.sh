#!/bin/sh
set -eu
cd "$1"
cargo build --locked --target wasm32-unknown-unknown --release --target-dir target
cp target/wasm32-unknown-unknown/release/field.wasm field.wasm
