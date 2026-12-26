#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Independent reader of a .kbak v1 file (format common to the applications), written from the format
description only, to check kom's output with other tools: Python `cryptography` (AES-256-GCM), hashlib.scrypt,
the `zstd` command and the tarfile module.

usage: KBAK_PASSPHRASE=... python3 tools/kbak_check.py file.kbak
Prints the header, the manifest and the items; exit code 1 on any failure."""
import base64, hashlib, io, json, os, subprocess, sys, tarfile

from cryptography.hazmat.primitives.ciphers.aead import AESGCM


def main(path: str, passphrase: str) -> None:
    b = open(path, "rb").read()
    assert b.startswith(b"KBAK1\n"), "magic"
    rest = b[6:]
    n = rest.index(b"\n")
    line = rest[:n]
    h = json.loads(line)
    assert list(h) == ["format", "app", "version", "created", "host", "sha256", "kdf", "cipher"], list(h)
    assert h["format"] == 1 and h["cipher"]["name"] == "AES-256-GCM"
    k = h["kdf"]
    assert (k["name"], k["log_n"], k["r"], k["p"]) == ("scrypt", 15, 8, 1), k
    salt, nonce = base64.b64decode(k["salt"]), base64.b64decode(h["cipher"]["nonce"])
    assert len(salt) == 16 and len(nonce) == 12
    key = hashlib.scrypt(passphrase.encode(), salt=salt, n=2 ** 15, r=8, p=1, maxmem=64 << 20, dklen=32)
    zst = AESGCM(key).decrypt(nonce, rest[n + 1:], line)   # AAD = header line without the newline
    assert hashlib.sha256(zst).hexdigest() == h["sha256"], "archive sha256"
    tar = subprocess.run(["zstd", "-d", "-c"], input=zst, capture_output=True, check=True).stdout
    with tarfile.open(fileobj=io.BytesIO(tar), format=tarfile.USTAR_FORMAT) as t:
        members = t.getmembers()
        assert members[0].name == "manifest.json", "manifest first"
        m = json.load(t.extractfile(members[0]))
        assert [m[x] for x in ("app", "version", "created", "host")] == [h[x] for x in ("app", "version", "created", "host")]
        assert [f["path"] for f in m["files"]] == [x.name for x in members[1:]]
        for f, x in zip(m["files"], members[1:]):
            d = t.extractfile(x).read()
            assert x.name.startswith("data/") and f["size"] == len(d) and f["sha256"] == hashlib.sha256(d).hexdigest(), x.name
    print("header:", line.decode())
    print("manifest:", json.dumps(m, ensure_ascii=False))
    print("OK: magic, header (AAD), scrypt, AES-256-GCM, archive sha256, tar ustar + zstd, manifest and items checked")


if __name__ == "__main__":
    try:
        main(sys.argv[1], os.environ["KBAK_PASSPHRASE"])
    except Exception as e:   # any failure = exit code 1
        print(f"FAILED: {type(e).__name__}: {e}")
        sys.exit(1)
