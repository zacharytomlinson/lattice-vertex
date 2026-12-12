#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --offline --locked
artifact=kernel
if [[ -n ${BL808_FLASH_SCRATCH:-} ]]; then
    artifact=kernel-scratch
fi
mkdir -p images
cp "${CARGO_TARGET_DIR:-target}/riscv32imafc-unknown-none-elf/release/lattice-bl808-kernel-smoke" "images/$artifact.elf"
python3 image.py "images/$artifact.elf" "images/$artifact.bin"
bin="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | awk '/^host:/ {print $2}')/bin"
python3 audit.py "images/$artifact.elf" "$bin/llvm-objdump"
