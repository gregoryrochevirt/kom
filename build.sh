#!/bin/bash
# Construit dist/kcom.exe (+ dist/kcom.exe.sha256) depuis Linux (compilateur croisé x86_64-w64-mingw32-gcc).
# Version = fichier VERSION. Dépôt GitHub des mises à jour (« propriétaire/dépôt », inscrit dans l'exe) :
#   KCOM_UPDATE_REPO (défaut gregoryrochevirt/kcom ; vide = mise à jour désactivée)
set -euo pipefail
cd "$(dirname "$0")"
V=$(tr -d ' \n' < VERSION)
RC=$(echo "$V" | tr . ,),0
REPO="${KCOM_UPDATE_REPO-gregoryrochevirt/kcom}"
[[ -z "$REPO" || "$REPO" =~ ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$ ]] || { echo "dépôt refusé : $REPO" >&2; exit 1; }
mkdir -p dist
printf '#define KCOM_VERSION "%s"\n#define KCOM_VERSION_RC %s\n#define KCOM_UPDATE_REPO_DEFAULT "%s"\n' \
  "$V" "$RC" "$REPO" > src/version.h
x86_64-w64-mingw32-gcc -O2 -municode -static -Wall -Wextra -Wl,--subsystem,windows \
  -o dist/kcom.exe src/kcom.c src/kcom.rc \
  -lsetupapi -lcfgmgr32 -lshell32 -luser32 -ladvapi32 -lwinhttp -lbcrypt
rm -f dist/*.pdb
(cd dist && sha256sum kcom.exe | cut -d' ' -f1 > kcom.exe.sha256)
echo "kcom $V : $(stat -c %s dist/kcom.exe) octets, sha256 $(cat dist/kcom.exe.sha256)"
