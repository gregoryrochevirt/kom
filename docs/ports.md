# kom — Ports et flux réseau

kom n'écoute sur aucun port. Seul flux réseau : la vérification des mises à jour sur GitHub (sortant, optionnelle). Le port COM et PuTTY restent sur le poste.

### Poste avec accès Internet

![Poste avec accès Internet](images/ports-poste-fr.svg)

### Poste isolé

Mises à jour coupées : aucun flux réseau.

![Poste isolé](images/ports-isole-fr.svg)

_TCP ━━ · UDP ╍╍ · Autre (série, Bluetooth, local…) ┈┈ — la flèche part de qui ouvre la connexion ; pastille en tirets : optionnel._

## Flux

| Source → Destination | Port | Protocole |
|---|---|---|
| kom.exe → api.github.com _(optionnel)_ | 443 | TCP |
| kom.exe → github.com _(optionnel)_ | 443 | TCP |
| kom.exe → release-assets.githubusercontent.com _(optionnel)_ | 443 | TCP |
| kom.exe → putty.exe (même poste) _(optionnel)_ — local, liaison série | — | — |

**À savoir**

- Derrière un proxy (WinHTTP, proxy système), ouvrir le port du proxy plutôt que 443 en direct.

_Logos : Simple Icons (CC0). Les noms et logos cités sont des marques de leurs propriétaires respectifs, utilisés pour désigner les produits._

_Généré par tools/docs/schema-ports.py à partir de tools/docs/ports_data.py._
