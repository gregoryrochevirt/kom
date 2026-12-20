# kcom — COM port popup for Windows

When you plug in a serial or USB-serial cable, kcom tells you which COM port to enter in PuTTY
(*Connection type: Serial > Serial line*) and copies it to the clipboard.

Authors: Gregory Roche and Claude Code.

## Download

- **[kcom.exe](https://github.com/gregoryrochevirt/kcom/releases/latest/download/kcom.exe)** — latest version, single executable
- **[kcom-win64.zip](https://github.com/gregoryrochevirt/kcom/releases/latest/download/kcom-win64.zip)** — same, zipped with README and SHA-256 checksum
- All versions: [Releases](https://github.com/gregoryrochevirt/kcom/releases)

## Usage

- Run `kcom.exe` (no installation, no admin rights, single ~240 KB executable).
- Tray icon (next to the clock):
  - **left click**: list of the COM ports present;
  - **right click**: *Ports present* / *PuTTY speed* (9600 to 115200) / *Choose putty.exe...* /
    *Start with Windows* (checkbox, key `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\kcom`) /
    *Check for updates* / *About kcom* / *Exit*;
  - tooltip = ports present (e.g. `kcom : COM3 COM5`).
- Plug in: popup "Plugged in: COM5 — USB-SERIAL CH340 (COM5)", **`COM5` copied to the
  clipboard**, and the question "Open PuTTY on COM5 (9600,8,n,1,N)?":
  - **Yes** starts `putty.exe -serial COM5 -sercfg 9600,8,n,1,N` (speed from the *PuTTY speed*
    menu, saved in `HKCU\Software\kcom\Speed`; 8 data bits, no parity, 1 stop bit, no flow control);
  - **No** just closes the popup (the port name stays in the clipboard).
- `putty.exe` is looked up in `HKCU\Software\kcom\PuttyPath`, then the `PATH`, then
  `Program Files\PuTTY` (64- and 32-bit); if not found, kcom asks for it once (file dialog) and
  remembers it. Only a COM port appearing triggers the popup: other USB devices do nothing.
- Unplug: popup "Unplugged: COM5 …".
- Log: `%LOCALAPPDATA%\kcom\kcom.log` (date, plugged/unplugged, port, name; update checks).
- **About**: version, authors, repository address, and an offer to check for updates.
- Command line:
  - `kcom.exe --list`: prints the COM ports to standard output and exits;
  - `kcom.exe --version`: prints the version;
  - `kcom.exe --update`: updates the executable from GitHub without any window (scripts), no restart.
- Single instance (mutex `Local\kcom-single-instance`).

## How it works

- **No polling.** kcom sleeps until Windows notifies it of a device change: a hidden top-level
  window receives the `WM_DEVICECHANGE` broadcasts (`DBT_DEVTYP_PORT`), plus
  `RegisterDeviceNotification` on all device interface classes. Idle CPU usage is zero.
- On each event (after 500 ms, so the driver can start), kcom reads the *Ports* class once
  (SetupAPI, `PortName` value of the device key, started devices only — `DN_STARTED`) and compares
  it with the previous list; a popup is shown only if a port appeared or disappeared.
- The popup is a foreground `MessageBox` in a separate thread, so following events are still handled.

## Updates

- Source: the GitHub releases of **https://github.com/gregoryrochevirt/kcom** (tag `vX.Y.Z`,
  attached files `kcom.exe` and `kcom.exe.sha256`). Anonymous access, no token in the executable.
- At startup (silently) and on demand: `GET https://api.github.com/repos/<repo>/releases/latest`,
  `tag_name` compared with the executable's version.
- If newer: popup "Download and install now?" → download of
  `https://github.com/<repo>/releases/download/vX.Y.Z/kcom.exe` and `.sha256`, SHA-256 check,
  `kcom.exe.new` written next to the executable, swap `kcom.exe` → `kcom.exe.old`,
  `kcom.exe.new` → `kcom.exe`, restart (`--updated`, popup "kcom updated"), `.old` removed at next start.
- The executable must be in a folder the user can write to (not `Program Files`).
- Other repository (`owner/repo`): environment variable `KCOM_UPDATE_REPO`, otherwise the
  `UpdateRepo` value (REG_SZ) under `HKCU\Software\kcom`, otherwise the one set at build time.

## Build

From Linux, with the `x86_64-w64-mingw32-gcc` cross-compiler (mingw-w64 or zig):

```sh
./build.sh                                  # update repository: gregoryrochevirt/kcom
KCOM_UPDATE_REPO=me/kcom ./build.sh         # other repository; KCOM_UPDATE_REPO= disables updates
```

The version is read from `VERSION` (→ generated `src/version.h` + version resource `src/kcom.rc`);
produces `dist/kcom.exe` and `dist/kcom.exe.sha256`, to attach to the GitHub release `vX.Y.Z`.

## History

- 1.2.0 (2026-12-20): "Open PuTTY" on plug-in (Yes/No popup), *PuTTY speed* menu, *Choose putty.exe...*.
- 1.1.0 (2026-12-20): user interface, log and version resource in English.
- 1.0.0 (2026-12-20): popup and clipboard on plug/unplug, tray icon, log, start with Windows,
  *About*, updates from GitHub releases, `--list`, `--version`, `--update`.
  Tests: `docs/tests.md`.
