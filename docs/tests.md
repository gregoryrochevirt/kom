# Tests de kcom

## 1.0.0 — Windows Server 2025 (VM, port série virtuel COM1 `ACPI\PNP0501\1`)

| Test | Résultat |
|---|---|
| `kcom.exe --list` sans port | `Aucun port COM présent.` |
| `Disable-PnpDevice` COM1 (kcom lancé) | journal : `debranche COM1 Port de communication (COM1)` |
| `Enable-PnpDevice` COM1 | journal : `branche COM1 Port de communication (COM1)` |
| Source de mise à jour injoignable | journal : `mise-a-jour verification impossible (HTTP 0) …` |
| `kcom.exe --update` (exe de test en 0.9.0, release 1.0.0 publiée) | `Version 1.0.0 disponible` → `Mise à jour installée`, exit 0 ; `--version` = `kcom 1.0.0`, FileVersion 1.0.0, SHA-256 = celui publié |
| 2ᵉ `--update` | `kcom est à jour (version 1.0.0).` |
| Icône (0.9.0) : popup « Version 1.0.0 disponible » → Oui | nouvelle instance `kcom.exe --updated` + popup « kcom mis à jour » en ~1 s, exe en 1.0.0, `kcom.exe.old` supprimé |

Non vérifié à l'écran : affichage des popups et du menu *À propos* (tests sans session interactive ;
les clics ont été envoyés par script).

## 1.0.0 — mise à jour depuis les releases GitHub (Windows Server 2025, accès Internet)

| Test | Résultat |
|---|---|
| `kcom.exe --update` (exe de test 0.9.0) | `Version 1.0.0 disponible` → `Mise à jour installée`, exit 0 ; `--version` = `kcom 1.0.0`, SHA-256 `d0bf0d8b…ada9e8` = fichier de la release (téléchargement redirigé vers `release-assets.githubusercontent.com`) |
| 2ᵉ `--update` | `kcom est à jour (version 1.0.0).` |
| Icône (0.9.0) : popup → Oui | Oui à +0,5 s, nouvelle instance `--updated` + popup « kcom mis à jour » à +0,9 s, exe en 1.0.0, `.old` supprimé |
