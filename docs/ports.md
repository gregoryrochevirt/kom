# kom — Ports et flux réseau

kom n'écoute sur aucun port : rien n'est à ouvrir en entrant. Son seul trafic réseau est la vérification des mises à jour sur GitHub, en HTTPS 443/TCP sortant, au démarrage (désactivable) et à la demande. Le port COM et PuTTY restent sur le poste : la liaison série n'utilise pas le réseau.

## Tableau des flux

| Source | Destination | Port | Protocole | Sens | Service | Obligatoire | Chiffré | Défaut | Où le changer |
|---|---|---|---|---|---|---|---|---|---|
| Poste Windows (kom.exe) | api.github.com | 443 | TCP | sortant | dernière release (API GitHub) | optionnel | oui (TLS) | au démarrage + menu | menu « Check for updates at startup » ; dépôt vide (KOM_UPDATE_REPO / HKCU\Software\kom\UpdateRepo) = aucun appel |
| Poste Windows (kom.exe) | github.com | 443 | TCP | sortant | téléchargement kom.exe + kom.exe.sha256 (redirection 302) | optionnel | oui (TLS) | si une version plus récente est acceptée | idem |
| Poste Windows (kom.exe) | release-assets.githubusercontent.com | 443 | TCP | sortant | contenu du fichier (cible de la redirection) | optionnel | oui (TLS) | idem | idem |
| kom.exe | putty.exe (même poste) | — | — | local | lancement de PuTTY sur le port COM (liaison série) | optionnel | sans objet | — | menu « Choose putty.exe… » / « PuTTY speed » |

### Remarques

- Aucune écoute : kom n'ouvre aucun port entrant, ni TCP ni UDP.
- Les appels passent par WinHTTP avec le proxy système (détection automatique) : derrière un proxy, c'est le port du proxy qui doit être ouvert, pas 443 en direct.
- La résolution DNS de ces noms est faite par Windows (son résolveur habituel).
- Le fichier téléchargé est vérifié (SHA-256) avant de remplacer kom.exe.

## Schémas de déploiement

### Poste Windows avec accès Internet

kom.exe seul (aucune installation) : mises à jour depuis les releases GitHub.

![Poste Windows avec accès Internet](images/ports-poste-fr.svg)

### Poste isolé ou mises à jour coupées

Dépôt vide ou vérification au démarrage décochée : kom ne fait aucun appel réseau.

![Poste isolé ou mises à jour coupées](images/ports-isole-fr.svg)

## Règles de pare-feu (annexe)

### Pare-feu Windows (PowerShell, administrateur) : sortant seul

```powershell
# Aucune règle entrante n'est nécessaire. Si le sortant est bloqué par défaut :
New-NetFirewallRule -DisplayName 'kom - mises a jour GitHub' -Direction Outbound `
  -Program "$env:USERPROFILE\Downloads\kom.exe" -Protocol TCP -RemotePort 443 -Action Allow
# (adapter -Program au chemin réel de kom.exe ; derrière un proxy, autoriser le port du proxy)
```

### Proxy filtrant : noms à autoriser

```text
api.github.com:443
github.com:443
release-assets.githubusercontent.com:443
```

_Page générée par tools/docs/schema-ports.py à partir de tools/docs/ports_data.py._
