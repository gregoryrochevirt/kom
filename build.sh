#!/bin/bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Builds dist/kom.exe (+ dist/kom.exe.sha256) from Linux: Rust, target x86_64-pc-windows-msvc through cargo-xwin
# (cargo install cargo-xwin); the version resource needs llvm-rc (RC=/path/to/llvm-rc if it is not in the PATH).
# Version = VERSION file (copied into Cargo.toml). GitHub repository for updates ("owner/repo", built into the
# executable): KOM_UPDATE_REPO (default gregoryrochevirt/kom; empty = updates disabled).
set -euo pipefail
cd "$(dirname "$0")"
V=$(tr -d ' \n' < VERSION)
[[ "$V" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "VERSION rejected: $V" >&2; exit 1; }
export KOM_UPDATE_REPO="${KOM_UPDATE_REPO-gregoryrochevirt/kom}"
[[ -z "$KOM_UPDATE_REPO" || "$KOM_UPDATE_REPO" =~ ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$ ]] || { echo "repository rejected: $KOM_UPDATE_REPO" >&2; exit 1; }
export RC="${RC:-llvm-rc}"
sed -i "0,/^version = \".*\"/s//version = \"$V\"/" Cargo.toml
cargo xwin build --release --target x86_64-pc-windows-msvc
mkdir -p dist
cp target/x86_64-pc-windows-msvc/release/kom.exe dist/kom.exe
(cd dist && sha256sum kom.exe | cut -d' ' -f1 > kom.exe.sha256)
echo "kom $V: $(stat -c %s dist/kom.exe) bytes, sha256 $(cat dist/kom.exe.sha256)"
