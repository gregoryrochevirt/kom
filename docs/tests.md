# kom tests

Test machine: Windows Server 2025 VM, virtual serial port COM1 (`ACPI\PNP0501\1`), no interactive
session (dialog clicks sent by a script running in the same window station).

## 1.0.0 — COM port detection

| Test | Result |
|---|---|
| `kom.exe --list` with no port | `No COM port present.` (1.0.0: French text) |
| `Disable-PnpDevice` COM1 (kom running) | log: `unplugged COM1 Port de communication (COM1)` |
| `Enable-PnpDevice` COM1 | log: `plugged COM1 Port de communication (COM1)` |

(1.0.0 logged `debranche` / `branche`; the device name comes from Windows, here a French system.)

## 1.0.0 — updates

| Test | Result |
|---|---|
| Update source unreachable | log: update check failed (HTTP 0) |
| `kom.exe --update` (test build 0.9.0, GitHub release 1.0.0) | "Version 1.0.0 is available" → "Update installed", exit 0; `--version` = `kom 1.0.0`, SHA-256 `d0bf0d8b…ada9e8` = release file (download redirected to `release-assets.githubusercontent.com`) |
| Second `--update` | "kom is up to date (version 1.0.0)." |
| Tray (0.9.0): update popup → Yes | Yes at +0.5 s, new instance `kom.exe --updated` + "kom updated" popup at +0.9 s, executable now 1.0.0, `kom.exe.old` removed |

Not checked on screen: rendering of the popups and of the *About* box.

## 1.1.0 — real update from the published 1.0.0

| Test | Result |
|---|---|
| `kom.exe --update` (published 1.0.0) | 1.0.0 → 1.1.0, exit 0; FileVersion 1.1.0, FileDescription "kom - plugged COM port (popup + clipboard)", SHA-256 `e36be09e…417ece` = release file |
| `--list` (1.1.0) | `No COM port present.` |
| Second `--update` | `kom is up to date (version 1.1.0).` |
| Tray (published 1.0.0): update popup → Yes | Yes at +0.3 s, new instance `--updated` shows the English popup "kom — serial port" at +0.7 s, executable now 1.1.0 |

## 1.2.0 — "Open PuTTY" from the plug-in popup

| Test | Result |
|---|---|
| COM1 disabled then enabled (PnP) | popup "Plugged in: COM1 … Open PuTTY on COM1 (9600,8,n,1,N)?" (Yes/No) |
| Yes | `"C:\Program Files\PuTTY\putty.exe" -serial COM1 -sercfg 9600,8,n,1,N` started; PuTTY main window (class `PuTTY`), no error dialog; log line `putty COM1 9600,8,n,1,N …` |

## 1.3.0 — top-right notifications (interactive session, empty desktop)

| Test | Result |
|---|---|
| COM1 disabled (PnP) | notification "COM1 unplugged" at the top right of the work area (`toast-unplugged-1.4.1.png`) |
| COM1 enabled | notification "COM1 plugged in", `COM1` in the clipboard, "Open PuTTY on COM1 (9600,8,n,1,N)" button (`toast-plugged-1.4.1.png`) |
| Button (`WM_COMMAND 1` to the notification) | `"C:\Program Files\PuTTY\putty.exe" -serial COM1 -sercfg 9600,8,n,1,N` started |
| Tray right click / *About* / left click | menu, About (version 1.3.0, slogan), list of ports — see `docs/screenshots/` |

## 1.4.0 — rename kcom → kom

| Test | Result |
|---|---|
| Old settings `HKCU\Software\kcom\Speed=115200` + Run value `kcom`, then start kom | `HKCU\Software\kom\Speed=115200`, `Software\kcom` removed; Run value `kom` = `"…\kom.exe"`, `kcom` removed |
| Notifications, menu, About, list | titles and texts show "kom" (screenshots refreshed) |

## 1.4.1 — lighter notification

| Test | Result |
|---|---|
| COM1 unplugged / plugged in | "COM1 unplugged" (title only); "COM1 plugged in", "Copied to the clipboard", "Open PuTTY on COM1 (9600,8,n,1,N)" — screenshots refreshed |

## 1.4.2 — locating putty.exe

Interactive session, a Notepad window in the foreground, kom started with `PATH` and the Program Files variables pointing to a folder without PuTTY.

| Test | Result |
|---|---|
| No saved path, PuTTY not found, *Open PuTTY* clicked | file dialog "kom — putty.exe not found: where is it?" opens in the foreground (in front of Notepad); `putty.exe` chosen → PuTTY started with `-serial COM1 -sercfg 9600,8,n,1,N`, path saved in `HKCU\Software\kom\PuttyPath` |
| Saved path = a file that is not a program | log "PuTTY could not be started (error 216)", then dialog "kom — PuTTY could not be started: choose putty.exe" in the foreground; real `putty.exe` chosen → PuTTY started, path saved |

## Rust port vs C — 2026-12-20 (before 1.5.0, which switched kom to Rust)

A Windows Server 2025 test machine (interactive session), two rounds each, same machine and same test COM1 port.
`--list` = average of 50 runs (process start + SetupAPI enumeration + output); start = until the hidden window
exists (5 runs); memory 3 s after start; notification = `Enable-PnpDevice` → notification window (includes the
intended 500 ms delay); CPU = processor time used for 3 plug/unplug cycles.

| Build | Size | `--list` | Start | Working set | Private memory | Notification | CPU (3 cycles) |
|---|---|---|---|---|---|---|---|
| C, round 1 | 256,000 B | 79.3 ms | 71 ms | 16.3 MB | 3.4 MB | 519 ms | 94 ms |
| Rust, round 1 | 223,744 B | 71.7 ms | 139 ms | 11.2 MB | 1.9 MB | 526 ms | 109 ms |
| C, round 2 | 256,000 B | 75.3 ms | 92 ms | 16.3 MB | 3.4 MB | 540 ms | 125 ms |
| Rust, round 2 | 223,744 B | 76.8 ms | 98 ms | 11.2 MB | 2.0 MB | 530 ms | 156 ms |

Same speed within measurement noise; the Rust build is smaller and uses less memory (the C build links the
mingw runtime statically, the Rust build uses the Windows CRT DLLs).

## 1.5.0 — Rust

| Test | Result |
|---|---|
| Plug-in, *Open PuTTY*, PuTTY not found | dialog "kom — putty.exe not found: where is it?" in the foreground; PuTTY started with `-serial COM1 -sercfg 9600,8,n,1,N`, path saved |
| Saved path is not a program | log "PuTTY could not be started (error 216)", dialog "kom — PuTTY could not be started: choose putty.exe"; PuTTY started |
| `--version` / `--list` | `kom 1.5.0` / `COM1	Port de communication (COM1)` |
| Version resource | "kom - plugged COM port (notification + clipboard)" / 1.5.0 |
| Update from the C version: v1.4.2 `kom.exe --update` | "Version 1.5.0 is available (installed: 1.4.2)", installed; `--version` = `kom 1.5.0`, SHA-256 = release; second `--update` (now the Rust build): "kom is up to date (version 1.5.0)" |

## 1.5.1 — built by GitHub Actions

| Test | Result |
|---|---|
| Workflow `build` on push to `main` and on tag `v1.5.1` | success; release v1.5.1 created by the workflow (kom.exe 226,816 bytes, SHA-256 `b38a4fb4…`) |
| v1.5.0 `kom.exe --update` | "Version 1.5.1 is available (installed: 1.5.0)", installed; `--version` = `kom 1.5.1`, SHA-256 = release; version resource 1.5.1 |
| Update check at startup (DNS cache of `api.github.com` after start) | value absent: contacted; `CheckAtStartup`=1: contacted; `CheckAtStartup`=0: not contacted (10 s) |

## 1.7.0 — application backup (Linux, 2026-12-26)

Run on Linux only: the Windows test machine was not available. The format and the settings logic are in the
library (`src/kbak.rs`, `src/settings.rs`) and tested with `cargo test --release --lib`; the Windows part
(`src/appbackup.rs`: registry, DPAPI, dialogs, menu, command line) is compiled for `x86_64-pc-windows-msvc`
(clippy without warning) but **not run on Windows** for this version.

| Test | Result |
|---|---|
| `cargo test --release --lib` | 13 passed, 0 failed |
| Round trip `.kbak` (all settings, defaults) | settings read back identical |
| Wrong passphrase | refused: "Wrong passphrase or altered file" (`PassOrAltered`) |
| One byte changed in the tag / ciphertext, file truncated | refused (`PassOrAltered`) |
| Header altered (host, version, date, archive sha256, same length) | refused (`PassOrAltered`: the header line is the AES-GCM associated data) |
| Weakened key derivation in the header (`log_n` 10) | refused before decryption (`BadHeader`) |
| Backup of kom 1.7.0 read by 1.6.9 / by another application | refused (`TooNew` / `WrongApp`); read by 2.0.0: accepted |
| Invalid values in `settings.json` (speed, theme, repository, unknown field…) | refused as a whole |
| Retention (14, 3, 0) | only the oldest backups of this computer selected; other hosts, other applications, other files never |
| Schedule | off / at start / daily (24 h, clock moved back) as expected |
| Independent reader `tools/kbak_check.py` (Python `cryptography`, `hashlib.scrypt`, `zstd`, `tarfile`) on a file written by kom | "OK: magic, header (AAD), scrypt, AES-256-GCM, archive sha256, tar ustar + zstd, manifest and items checked"; wrong passphrase: `InvalidTag`, exit code 1 |
| Ports page | regenerated, `pytest tools/docs`: 19 passed |
| `./build.sh` | `kom 1.7.0: 689664 bytes` (1.6.0: 231,936 bytes) |
