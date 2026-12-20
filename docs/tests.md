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
