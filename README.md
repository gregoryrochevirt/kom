# kom — COM port notification for Windows

When you plug in a serial or USB-serial cable, kom tells you which COM port to enter in PuTTY
(*Connection type: Serial > Serial line*) and copies it to the clipboard.

> **Artificial intelligence is amazing — don't trust it.**
> kom was written with the help of an AI: for all its talents, it sometimes gets things wrong,
> exactly like humans do. Check your backups 😊

Authors: Gregory Roche and Claude Code. License: [AGPL-3.0-or-later](LICENSE)
([full text](https://www.gnu.org/licenses/agpl-3.0.html)). Source code: <https://github.com/gregoryrochevirt/kom>.

## Screenshots

Notification at the top right of the screen when a cable is plugged in / unplugged:

![COM1 plugged in: notification with "Open PuTTY" button](docs/screenshots/toast-plugged-1.4.1.png)

![COM1 unplugged: notification](docs/screenshots/toast-unplugged-1.4.1.png)

| Tray icon menu | Ports present (left click) |
|---|---|
| ![Tray menu](docs/screenshots/menu.png) | ![List of the COM ports present](docs/screenshots/list.png) |

![About kom](docs/screenshots/about.png)

*Taken on a French Windows Server: hence "Oui / Non" buttons and the French device name.*

Ports and network flows page ([docs/ports.html](docs/ports.html)), light theme in English and dark theme in French:

| Ports page — English, light theme | Ports page — French, dark theme |
|---|---|
| ![kom ports and network flows page, English, light theme](docs/screenshots/ports-en-light.png) | ![kom ports and network flows page, French, dark theme](docs/screenshots/ports-fr-dark.png) |

## Download

*[Code signing policy](CODE_SIGNING_POLICY.md)*

- **[kom.exe](https://github.com/gregoryrochevirt/kom/releases/latest/download/kom.exe)** — latest version, single executable
- **[kom-win64.zip](https://github.com/gregoryrochevirt/kom/releases/latest/download/kom-win64.zip)** — same, zipped with README and SHA-256 checksum
- All versions: [Releases](https://github.com/gregoryrochevirt/kom/releases)

## Usage

- Run `kom.exe` (no installation, no admin rights, single ~690 KB executable).
- Tray icon (next to the clock):
  - **left click**: list of the COM ports present;
  - **right click**: *Ports present* / *PuTTY speed* (9600 to 115200) / *Choose putty.exe...* /
    *Start with Windows* (checkbox, key `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\kom`) /
    *Check for updates* / *Check for updates at startup* (checkbox, value `CheckAtStartup`) /
    *Notification theme* (Auto / Light / Dark, value `Theme`) / *Application backup* (see below) /
    *Network ports* / *About kom* / *Exit*;
  - tooltip = ports present (e.g. `kom : COM3 COM5`).
- Plug in: a **notification appears at the top right of the screen** ("COM5 plugged in",
  "Copied to the clipboard"), **`COM5` is copied to the clipboard**, and the notification has an
  **Open PuTTY on COM5 (9600,8,n,1,N)** button, which starts
  `putty.exe -serial COM5 -sercfg 9600,8,n,1,N` (speed from the *PuTTY speed* menu, saved in
  `HKCU\Software\kom\Speed`; 8 data bits, no parity, 1 stop bit, no flow control).
- Unplug: notification "COM5 unplugged".
- Notifications do not take the focus, close by themselves (20 s plugged, 6 s unplugged), stay
  while the mouse is over them, close with ✕ or a right click, and stack when several ports change.
- Notification theme: **Auto** (default) follows the Windows app theme (*Settings › Personalization › Colors*),
  read again each time a notification is drawn; *Light* or *Dark* forces it (`HKCU\Software\kom\Theme`).
- `putty.exe` is looked up in `HKCU\Software\kom\PuttyPath`, then the `PATH`, then
  `Program Files\PuTTY` (64- and 32-bit); if not found, or if the saved file does not start, kom opens
  a file dialog in front of the other windows to choose `putty.exe`, and remembers it. Only a COM port appearing or disappearing triggers a notification: other USB devices do nothing.
- Log: `%LOCALAPPDATA%\kom\kom.log` (date, plugged/unplugged, port, name; update checks).
- **About**: name and version, authors, license (AGPL-3.0-or-later, link to its text), source code address,
  slogan, and an offer to check for updates. In French when Windows is displayed in French, otherwise in English.
- **Network ports**: the ports kom uses (none inbound; outbound HTTPS 443/TCP for updates, SMB 445/TCP to a
  network backup folder), as a 3-column list
  Source → Destination | Port | Protocol, and a link to [docs/ports.en.md](docs/ports.en.md) (diagrams).
- Command line:
  - `kom.exe --list`: prints the COM ports to standard output and exits;
  - `kom.exe --version`: prints the version;
  - `kom.exe --update`: updates the executable from GitHub without any window (scripts), no restart;
  - `kom.exe --export-settings <file.kbak>` / `kom.exe --import-settings <file.kbak>`: application backup / restore
    without any window (passphrase in the `KOM_PASSPHRASE` environment variable, otherwise on the first line of the
    standard input; the restore saves the current state first, like the menu);
  - `kom.exe --backup-now`: one scheduled-style backup to the destination folder (e.g. from the Task Scheduler).
- Single instance (mutex `Local\kom-single-instance`).

## Application backup

The **backup file is not a configuration file**: it is an encrypted `.kbak` file that holds **every kom setting**
(PuTTY speed and `putty.exe` path, update check at startup, notification theme, update repository,
*Start with Windows*, and the backup settings themselves), to put kom back exactly as it was, on this computer or
another one. Tray menu *Application backup* (French: *Sauvegarde de l'application*):

- **Export settings (.kbak)...**: passphrase typed twice (at least 8 characters; without it the file cannot be read),
  then the file name, by default `kom-<computer>-<YYYYMMDD-HHMMSS>-v<version>.kbak`.
- **Restore a backup...**: choose the file; kom refuses a backup of another application or of a newer kom version
  (update kom first), asks for the passphrase, decrypts and checks it (a wrong passphrase or an altered file is
  refused, then the SHA-256 checksums of the archive and of its content), shows the settings it holds, and on
  confirmation **saves the current state first** in `%LOCALAPPDATA%\kom\before-restore` (same passphrase, 10 kept)
  before writing the settings.
- **Scheduled backup**: *Off* (default) / *At each kom start* / *Daily* (at start when the last backup is more than
  24 h old, then every 24 h while kom runs, checked every hour). Turning it on asks for what is missing, then offers a
  first backup:
  - **Destination folder**: local folder, network drive or `\\server\share` path of a NAS or a Windows server
    (SMB 2/3 through the Windows client, with the credentials of the Windows session); tested when chosen
    (a file written then deleted);
  - **Passphrase of the scheduled backups**: kept in `HKCU\Software\kom\BackupPassphrase`, encrypted for the
    Windows account (DPAPI), never exported;
  - **Copies kept**: 14 by default (7 / 30 / 90); older files of this computer are deleted, other files of the folder
    are never touched;
  - **Back up now**, **Open the destination folder**, and the date of the last backup (or the last error).
  Each written file is read back and checked. A failed scheduled backup is shown once, then again only after a success;
  every backup, restore and failure goes to the log.
- Passphrase window in the light or dark theme (like the notification), menus and messages in French or English.

Format `.kbak` v1 (shared by our applications): `KBAK1\n`, then a one-line clear JSON header (application, version,
date, computer, SHA-256 of the archive, scrypt parameters N=2^15 r=8 p=1 and salt, AES-256-GCM nonce), then the
tar + zstd archive encrypted with AES-256-GCM (key = scrypt of the passphrase; the header line is authenticated
data, so it cannot be changed). Inside: `manifest.json` (SHA-256 and size of each item), then `data/settings.json`.
`tools/kbak_check.py` reads a `.kbak` file with other tools (Python `cryptography`, `zstd`, `tarfile`), to check it
independently.

## Troubleshooting

- *"Windows cannot access the specified device, path, or file"* when starting `kom.exe`, with
  *Protection history* showing "Block executable files from running unless they meet a prevalence, age,
  or trusted list criterion": a Microsoft Defender attack surface reduction (ASR) rule blocks this new,
  unsigned executable. Put `kom.exe` in a fixed folder and exclude it from ASR (PowerShell as administrator):

  ```powershell
  New-Item -ItemType Directory -Force C:\Tools\kom | Out-Null
  Move-Item $env:USERPROFILE\Downloads\kom.exe C:\Tools\kom\kom.exe
  Add-MpPreference -AttackSurfaceReductionOnlyExclusions 'C:\Tools\kom\kom.exe'
  ```

  Updates replace the file in place, so the exclusion keeps working. On a PC managed by Intune / GPO,
  the exclusion has to be added in that policy.

## Network ports

kom **listens on no port** (neither TCP nor UDP). Its network traffic is optional and outbound: the update check
(HTTPS through WinHTTP, system proxy used when set) and the scheduled backup when its folder is on a network share:

| Source → Destination | Port | Protocol |
|---|---|---|
| kom.exe → api.github.com _(optional)_ | 443 | TCP |
| kom.exe → github.com _(optional)_ | 443 | TCP |
| kom.exe → release-assets.githubusercontent.com _(optional)_ | 443 | TCP |
| kom.exe → backup share (NAS, Windows server) _(optional)_ — SMB, when the backup folder is a `\\server\share` path or a network drive | 445 | TCP |

PuTTY is started locally on the COM port (serial link, no network). With an empty update repository
(`KOM_UPDATE_REPO` / `HKCU\Software\kom\UpdateRepo`) kom makes no network call at all.
Full page with the deployment diagrams: [docs/ports.en.md](docs/ports.en.md)
(French: [docs/ports.md](docs/ports.md), standalone page: [docs/ports.html](docs/ports.html)).

![Windows computer with Internet access](docs/images/ports-poste-en.svg)

## How it works

- **No polling.** kom sleeps until Windows notifies it of a device change: a hidden top-level
  window receives the `WM_DEVICECHANGE` broadcasts (`DBT_DEVTYP_PORT`), plus
  `RegisterDeviceNotification` on all device interface classes. Idle CPU usage is zero.
- On each event (after 500 ms, so the driver can start), kom reads the *Ports* class once
  (SetupAPI, `PortName` value of the device key, started devices only — `DN_STARTED`) and compares
  it with the previous list; a notification is shown only if a port appeared or disappeared.
- The notification is a top-most borderless window (`WS_EX_NOACTIVATE`, Windows 11 rounded corners via DWM)
  owned by the main thread; "Open PuTTY" runs in a separate thread, so following events are still handled.

## Updates

- Source: the GitHub releases of **https://github.com/gregoryrochevirt/kom** (tag `vX.Y.Z`,
  attached files `kom.exe` and `kom.exe.sha256`). Anonymous access, no token in the executable.
- At startup (silently; can be turned off: *Check for updates at startup*) and on demand: `GET https://api.github.com/repos/<repo>/releases/latest`,
  `tag_name` compared with the executable's version.
- If newer: popup "Download and install now?" → download of
  `https://github.com/<repo>/releases/download/vX.Y.Z/kom.exe` and `.sha256`, SHA-256 check,
  `kom.exe.new` written next to the executable, swap `kom.exe` → `kom.exe.old`,
  `kom.exe.new` → `kom.exe`, restart (`--updated`, popup "kom updated"), `.old` removed at next start.
- The executable must be in a folder the user can write to (not `Program Files`).
- Other repository (`owner/repo`): environment variable `KOM_UPDATE_REPO`, otherwise the
  `UpdateRepo` value (REG_SZ) under `HKCU\Software\kom`, otherwise the one set at build time.

## Build

kom is written in **Rust** (Win32 API through [`windows-sys`](https://crates.io/crates/windows-sys), no other
runtime dependency). From Linux, with [`cargo-xwin`](https://github.com/rust-cross/cargo-xwin) and `llvm-rc`
(version resource):

```sh
cargo install cargo-xwin
./build.sh                                  # update repository: gregoryrochevirt/kom
KOM_UPDATE_REPO=me/kom ./build.sh         # other repository; KOM_UPDATE_REPO= disables updates
RC=/usr/lib/llvm-19/bin/llvm-rc ./build.sh  # if llvm-rc is not in the PATH
```

Releases are built by GitHub Actions ([.github/workflows/build.yml](.github/workflows/build.yml)) on a `vX.Y.Z`
tag: Windows runner, `cargo build --release --locked`, then GitHub release with `kom.exe`, `kom.exe.sha256`,
`kom-win64.zip` (notes = message of the annotated tag).

The version is read from `VERSION` (copied into `Cargo.toml`; version resource from `src/kom.rc.in` by
`build.rs`); produces `dist/kom.exe` and `dist/kom.exe.sha256`, to attach to the GitHub release `vX.Y.Z`.
On Windows: `cargo build --release` (MSVC toolchain).

Tests of the backup format and of the settings (platform independent, any OS): `cargo test --lib` (round trip,
wrong passphrase, altered content, forged header, weakened key derivation, newer version and other application
refused, retention, schedule). Independent check of a file: `KBAK_PASSPHRASE=... python3 tools/kbak_check.py file.kbak`.

Ports page: the flows are described once in `tools/docs/ports_data.py`; `python3 tools/docs/schema-ports.py`
regenerates `docs/ports.md`, `docs/ports.en.md`, `docs/ports.html` and the diagrams `docs/images/ports-*.svg`;
`python3 -m pytest tools/docs` checks them (links attached to their boxes, texts inside their boxes, fonts >= 12 px,
3-column table, no firewall commands; the text measurement needs Playwright + Chromium, otherwise that test is
skipped). The generator, `ports-view.js` and the common test are the shared *Ports* component used by all our
applications (same diagrams in the style of a network topology view, same table everywhere).

## History

- 1.7.0 (2026-12-26): **application backup** (menu *Application backup*): every setting in an encrypted `.kbak` file
  (not a configuration file), export and restore with checks and a backup of the current state first, scheduled
  backup at start or daily to a local folder or a NAS / Windows share with retention (14 by default);
  `--export-settings`, `--import-settings`, `--backup-now`. Executable 690 KB (was 232 KB).
- 1.6.1 (2026-12-26): ports page redesigned (topology-style diagrams with product logos, 3-column table with
  a *Copy* button, no firewall commands), same 3-column list in the *Network ports* box.
- 1.6.0 (2026-12-25): tray menu *Network ports* (ports used, link to the ports page); *About* completed (authors,
  license and its link, source code address, exact slogan), shown in French when Windows is in French;
  notification in a light or dark theme: *Notification theme* menu, Auto (follows the Windows app theme, default) /
  Light / Dark, `HKCU\Software\kom\Theme`; ports page `docs/ports.md` / `docs/ports.en.md` / `docs/ports.html`
  with diagrams generated by `tools/docs/schema-ports.py` and checked by `tools/docs/test_ports_schemas.py`.
- 1.5.1 (2026-12-20): the update check at startup can be turned off (tray menu *Check for updates at startup*,
  `HKCU\Software\kom\CheckAtStartup` = 0); release executables are built by GitHub Actions; code signing policy
  (SignPath Foundation application).
- 1.5.0 (2026-12-20): kom is now written in **Rust** (same features and behaviour as the C version 1.4.2,
  same Win32 calls). Measured on Windows Server 2025: same speed, smaller executable (225 KB instead of 256 KB),
  less memory (11 MB working set instead of 16 MB). Earlier versions update themselves to it.
- 1.4.2 (2026-12-20): fix: when putty.exe was not found, the file dialog to locate it could fail to appear;
  it now opens directly, in front of the other windows, also when the saved putty.exe does not start.
- 1.4.1 (2026-12-20): lighter notification: device name line removed, "Copied to the clipboard".
- 1.4.0 (2026-12-20): renamed **kcom → kom** (executable, repositories, settings key, log folder);
  settings and *Start with Windows* of kcom are taken over automatically.
- 1.3.0 (2026-12-20): top-right notification instead of a dialog box (with "Open PuTTY" button),
  AGPL-3.0-or-later license, slogan in *About*, screenshots in the README.
- 1.2.0 (2026-12-20): "Open PuTTY" on plug-in (Yes/No popup), *PuTTY speed* menu, *Choose putty.exe...*.
- 1.1.0 (2026-12-20): user interface, log and version resource in English.
- 1.0.0 (2026-12-20): popup and clipboard on plug/unplug, tray icon, log, start with Windows,
  *About*, updates from GitHub releases, `--list`, `--version`, `--update`.
  Tests: `docs/tests.md`.

## Code signing policy

See [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md). Free code signing provided by
[SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)
(application submitted; until it is accepted, release executables are not signed).
Release executables are built by [GitHub Actions](.github/workflows/build.yml) from this repository.

## License

Copyright (C) 2026 Gregory Roche and Claude Code.

This program is free software: you can redistribute it and/or modify it under the terms of the
GNU Affero General Public License as published by the Free Software Foundation, either version 3
of the License, or (at your option) any later version. It is distributed WITHOUT ANY WARRANTY.
See [LICENSE](LICENSE) (SPDX: `AGPL-3.0-or-later`).
