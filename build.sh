#!/bin/bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Builds dist/kom.exe (+ dist/kom.exe.sha256) from Linux (x86_64-w64-mingw32-gcc cross-compiler).
# Version = VERSION file. GitHub repository for updates ("owner/repo", built into the executable):
#   KOM_UPDATE_REPO (default gregoryrochevirt/kom; empty = updates disabled)
set -euo pipefail
cd "$(dirname "$0")"
V=$(tr -d ' \n' < VERSION)
RC=$(echo "$V" | tr . ,),0
REPO="${KOM_UPDATE_REPO-gregoryrochevirt/kom}"
[[ -z "$REPO" || "$REPO" =~ ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$ ]] || { echo "repository rejected: $REPO" >&2; exit 1; }
mkdir -p dist
printf '#define KOM_VERSION "%s"\n#define KOM_VERSION_RC %s\n#define KOM_UPDATE_REPO_DEFAULT "%s"\n' \
  "$V" "$RC" "$REPO" > src/version.h
x86_64-w64-mingw32-gcc -O2 -municode -static -Wall -Wextra -Wl,--subsystem,windows \
  -o dist/kom.exe src/kom.c src/kom.rc \
  -lsetupapi -lcfgmgr32 -lshell32 -luser32 -ladvapi32 -lwinhttp -lbcrypt -lcomdlg32 -ldwmapi -lgdi32 -lole32
rm -f dist/*.pdb
(cd dist && sha256sum kom.exe | cut -d' ' -f1 > kom.exe.sha256)
echo "kom $V: $(stat -c %s dist/kom.exe) bytes, sha256 $(cat dist/kom.exe.sha256)"
