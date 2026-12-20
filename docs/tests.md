# kcom tests

Test machine: Windows Server 2025 VM, virtual serial port COM1 (`ACPI\PNP0501\1`), no interactive
session (dialog clicks sent by a script running in the same window station).

## 1.0.0 — COM port detection

| Test | Result |
|---|---|
| `kcom.exe --list` with no port | `No COM port present.` (1.0.0: French text) |
| `Disable-PnpDevice` COM1 (kcom running) | log: `unplugged COM1 Port de communication (COM1)` |
| `Enable-PnpDevice` COM1 | log: `plugged COM1 Port de communication (COM1)` |

(1.0.0 logged `debranche` / `branche`; the device name comes from Windows, here a French system.)

## 1.0.0 — updates

| Test | Result |
|---|---|
| Update source unreachable | log: update check failed (HTTP 0) |
| `kcom.exe --update` (test build 0.9.0, GitHub release 1.0.0) | "Version 1.0.0 is available" → "Update installed", exit 0; `--version` = `kcom 1.0.0`, SHA-256 `d0bf0d8b…ada9e8` = release file (download redirected to `release-assets.githubusercontent.com`) |
| Second `--update` | "kcom is up to date (version 1.0.0)." |
| Tray (0.9.0): update popup → Yes | Yes at +0.5 s, new instance `kcom.exe --updated` + "kcom updated" popup at +0.9 s, executable now 1.0.0, `kcom.exe.old` removed |

Not checked on screen: rendering of the popups and of the *About* box.
