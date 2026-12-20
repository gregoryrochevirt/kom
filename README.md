# kcom — popup quand un port COM change (Windows)

Savoir, en branchant un câble série/USB-série, quel port COM saisir dans PuTTY
(*Connection type: Serial > Serial line*). Auteurs : Gregory Roche et Claude Code.

## Utilisation

- Lancer `kcom.exe` (aucune installation, aucun droit admin, exe unique de ~240 Ko).
- Icône dans la zone de notification (à côté de l'horloge) :
  - **clic gauche** : liste des ports COM présents ;
  - **clic droit** : *Ports présents* / *Lancer au démarrage de Windows* (case à cocher,
    clé `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\kcom`) /
    *Rechercher une mise à jour* / *À propos de kcom* / *Quitter* ;
  - infobulle = ports présents (ex. `kcom : COM3 COM5`).
- Branchement : popup « Branché : COM5 — USB-SERIAL CH340 (COM5) » et **`COM5` copié dans le
  presse-papiers** → Ctrl+V dans *Serial line* de PuTTY.
- Débranchement : popup « Débranché : COM5 … ».
- Journal : `%LOCALAPPDATA%\kcom\kcom.log` (date, branche/debranche, port, nom).
- **À propos** : version, auteurs (Gregory Roche et Claude Code), adresse du dépôt, et
  proposition de rechercher une mise à jour.
- `kcom.exe --list` : écrit la liste des ports sur la sortie standard et quitte.
- `kcom.exe --version` : écrit la version.
- `kcom.exe --update` : met l'exe à jour depuis GitHub sans fenêtre (scripts), sans relancer.

## Mise à jour

- Source : les releases GitHub de **https://github.com/gregoryrochevirt/kcom** (tag `vX.Y.Z`,
  fichiers attachés `kcom.exe` et `kcom.exe.sha256`). Accès anonyme, aucun jeton dans l'exe.
- Au démarrage (silencieux) et sur demande : `GET https://api.github.com/repos/<dépôt>/releases/latest`,
  comparaison de `tag_name` avec la version de l'exe.
- Si plus récente : popup « installer ? » → téléchargement de
  `https://github.com/<dépôt>/releases/download/vX.Y.Z/kcom.exe` et `.sha256`, vérification SHA-256,
  `kcom.exe.new` écrit à côté de l'exe, bascule `kcom.exe` → `kcom.exe.old`, `kcom.exe.new` →
  `kcom.exe`, relance (`--updated`, popup « mis à jour »), `.old` supprimé au lancement suivant.
- L'exe doit être dans un dossier où l'utilisateur peut écrire (pas `Program Files`).
- Autre dépôt (« propriétaire/dépôt ») : variable d'environnement `KCOM_UPDATE_REPO`, sinon valeur
  `UpdateRepo` (REG_SZ) de `HKCU\Software\kcom`, sinon celui fixé à la construction.
- Vérifications et mises à jour notées dans le journal (`mise-a-jour …`).

## Fonctionnement

- Fenêtre cachée de niveau supérieur : reçoit les diffusions `WM_DEVICECHANGE`
  (`DBT_DEVTYP_PORT`) + `RegisterDeviceNotification` sur toutes les classes d'interfaces.
- À chaque événement (après 500 ms, le temps que le pilote démarre) : relecture des ports de
  la classe *Ports* (SetupAPI, valeur `PortName` de la clé du périphérique, uniquement les
  périphériques démarrés `DN_STARTED`), comparaison avec la liste précédente → popup.
- Popup = `MessageBox` au premier plan dans un thread séparé (n'empêche pas les événements
  suivants).

## Construction

Depuis Linux, compilateur croisé `x86_64-w64-mingw32-gcc` (mingw-w64 ou zig) :

```sh
./build.sh                                  # dépôt de mise à jour : gregoryrochevirt/kcom
KCOM_UPDATE_REPO=moi/kcom ./build.sh        # autre dépôt ; KCOM_UPDATE_REPO= désactive la mise à jour
```

Version lue dans `VERSION` (→ `src/version.h` généré + ressource de version `src/kcom.rc`) ;
produit `dist/kcom.exe` et `dist/kcom.exe.sha256`, à attacher à la release GitHub `vX.Y.Z`.

## Historique

- 1.0.0 (2026-12-20) : popup et presse-papiers au branchement/débranchement, icône, journal,
  démarrage avec Windows, *À propos*, mise à jour depuis les releases GitHub, `--list`, `--version`, `--update`.
  Tests : `docs/tests.md`.
