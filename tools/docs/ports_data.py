"""Flux réseau de kom (source unique de la page Ports : doc, schémas ; la boîte « Ports réseau » de src/main.rs
reprend le même tableau en texte).

Relevé dans le code (2026-12-25) : src/main.rs — aucune socket ouverte en écoute (ni TcpListener, ni bind) ;
seul client réseau : http_get (WinHTTP, proxy système automatique, redirections suivies) appelé par la
vérification des mises à jour : https://api.github.com/repos/<dépôt>/releases/latest, puis
https://github.com/<dépôt>/releases/download/<tag>/kom.exe(.sha256), que GitHub redirige (302, constaté le
2026-12-25) vers release-assets.githubusercontent.com. PuTTY est lancé en local (CreateProcess, liaison série) :
aucun port réseau. Adresses : exemples RFC 5737 uniquement.
"""

DONNEES = {
    'id': 'kom',
    'name': 'kom',
    'intro': {
        'fr': "kom n'écoute sur aucun port : rien n'est à ouvrir en entrant. Son seul trafic réseau est la vérification "
              "des mises à jour sur GitHub, en HTTPS 443/TCP sortant, au démarrage (désactivable) et à la demande. "
              "Le port COM et PuTTY restent sur le poste : la liaison série n'utilise pas le réseau.",
        'en': "kom listens on no port: nothing has to be opened inbound. Its only network traffic is the update check "
              "on GitHub, outbound HTTPS 443/TCP, at startup (can be turned off) and on demand. The COM port and PuTTY "
              "stay on the computer: the serial link does not use the network.",
    },
    'flows': [
        {'id': 'api', 'src': {'fr': 'Poste Windows (kom.exe)', 'en': 'Windows computer (kom.exe)'}, 'dst': 'api.github.com',
         'port': '443', 'proto': 'TCP', 'dir': 'out',
         'service': {'fr': 'dernière release (API GitHub)', 'en': 'latest release (GitHub API)'},
         'required': False, 'enc': {'fr': 'oui (TLS)', 'en': 'yes (TLS)'},
         'default': {'fr': 'au démarrage + menu', 'en': 'at startup + menu'},
         'change': {'fr': 'menu « Check for updates at startup » ; dépôt vide (KOM_UPDATE_REPO / HKCU\\Software\\kom\\UpdateRepo) = aucun appel',
                    'en': 'menu "Check for updates at startup"; empty repository (KOM_UPDATE_REPO / HKCU\\Software\\kom\\UpdateRepo) = no call'}},
        {'id': 'dl', 'src': {'fr': 'Poste Windows (kom.exe)', 'en': 'Windows computer (kom.exe)'}, 'dst': 'github.com',
         'port': '443', 'proto': 'TCP', 'dir': 'out',
         'service': {'fr': 'téléchargement kom.exe + kom.exe.sha256 (redirection 302)', 'en': 'download of kom.exe + kom.exe.sha256 (302 redirect)'},
         'required': False, 'enc': {'fr': 'oui (TLS)', 'en': 'yes (TLS)'},
         'default': {'fr': 'si une version plus récente est acceptée', 'en': 'when a newer version is accepted'},
         'change': {'fr': 'idem', 'en': 'same'}},
        {'id': 'assets', 'src': {'fr': 'Poste Windows (kom.exe)', 'en': 'Windows computer (kom.exe)'},
         'dst': 'release-assets.githubusercontent.com', 'port': '443', 'proto': 'TCP', 'dir': 'out',
         'service': {'fr': 'contenu du fichier (cible de la redirection)', 'en': 'file content (redirect target)'},
         'required': False, 'enc': {'fr': 'oui (TLS)', 'en': 'yes (TLS)'},
         'default': {'fr': 'idem', 'en': 'same'}, 'change': {'fr': 'idem', 'en': 'same'}},
        {'id': 'putty', 'src': 'kom.exe', 'dst': {'fr': 'putty.exe (même poste)', 'en': 'putty.exe (same computer)'},
         'port': '—', 'proto': '—', 'dir': 'local',
         'service': {'fr': 'lancement de PuTTY sur le port COM (liaison série)', 'en': 'starts PuTTY on the COM port (serial link)'},
         'required': False, 'enc': {'fr': 'sans objet', 'en': 'n/a'}, 'default': '—',
         'change': {'fr': 'menu « Choose putty.exe… » / « PuTTY speed »', 'en': 'menu "Choose putty.exe…" / "PuTTY speed"'}},
    ],
    'notes': [
        {'fr': "Aucune écoute : kom n'ouvre aucun port entrant, ni TCP ni UDP.",
         'en': 'No listener: kom opens no inbound port, neither TCP nor UDP.'},
        {'fr': "Les appels passent par WinHTTP avec le proxy système (détection automatique) : derrière un proxy, "
               "c'est le port du proxy qui doit être ouvert, pas 443 en direct.",
         'en': 'Calls go through WinHTTP with the system proxy (automatic detection): behind a proxy, the proxy port '
               'must be open, not 443 directly.'},
        {'fr': "La résolution DNS de ces noms est faite par Windows (son résolveur habituel).",
         'en': 'DNS resolution of these names is done by Windows (its usual resolver).'},
        {'fr': "Le fichier téléchargé est vérifié (SHA-256) avant de remplacer kom.exe.",
         'en': 'The downloaded file is checked (SHA-256) before replacing kom.exe.'},
    ],
    'deployments': [
        {'id': 'poste', 'title': {'fr': 'Poste Windows avec accès Internet', 'en': 'Windows computer with Internet access'},
         'desc': {'fr': 'kom.exe seul (aucune installation) : mises à jour depuis les releases GitHub.',
                  'en': 'kom.exe alone (no installation): updates from the GitHub releases.'},
         'nodes': [
             {'id': 'cable', 'col': 0, 'row': 0, 'rows': 2, 'label': {'fr': 'Câble série / USB-série', 'en': 'Serial / USB-serial cable'},
              'sub': [{'fr': 'switch, routeur, onduleur…', 'en': 'switch, router, UPS…'}]},
             {'id': 'kom', 'col': 1, 'row': 0, 'rows': 5, 'label': {'fr': 'Poste Windows', 'en': 'Windows computer'},
              'sub': ['kom.exe', {'fr': 'aucune écoute réseau', 'en': 'no network listener'}, 'COM3, COM4…']},
             {'id': 'putty', 'col': 0, 'row': 3, 'rows': 2, 'label': 'putty.exe',
              'sub': [{'fr': 'même poste', 'en': 'same computer'}]},
             {'id': 'api', 'col': 2, 'row': 0, 'rows': 2, 'label': 'api.github.com', 'sub': [{'fr': 'API des releases', 'en': 'releases API'}]},
             {'id': 'gh', 'col': 2, 'row': 2, 'rows': 3, 'label': 'github.com',
              'sub': [{'fr': 'redirige vers', 'en': 'redirects to'}, 'release-assets.githubusercontent.com']},
         ],
         'links': [
             {'from': 'cable', 'to': 'kom', 'port': 'COM', 'proto': 'autre', 'autre': {'fr': 'série', 'en': 'serial'},
              'label': {'fr': 'local', 'en': 'local'}, 'flow': 'putty'},
             {'from': 'kom', 'to': 'putty', 'proto': 'autre', 'autre': {'fr': 'lancement local', 'en': 'local start'}, 'flow': 'putty'},
             {'from': 'kom', 'to': 'api', 'port': '443', 'proto': 'tcp', 'label': 'HTTPS', 'flow': 'api'},
             {'from': 'kom', 'to': 'gh', 'port': '443', 'proto': 'tcp', 'label': {'fr': 'téléchargement', 'en': 'download'}, 'flow': 'dl'},
             {'from': 'kom', 'to': 'gh', 'port': '443', 'proto': 'tcp', 'label': {'fr': 'redirection', 'en': 'redirect'}, 'flow': 'assets'},
         ]},
        {'id': 'isole', 'title': {'fr': 'Poste isolé ou mises à jour coupées', 'en': 'Isolated computer or updates turned off'},
         'desc': {'fr': 'Dépôt vide ou vérification au démarrage décochée : kom ne fait aucun appel réseau.',
                  'en': 'Empty repository or startup check unticked: kom makes no network call.'},
         'nodes': [
             {'id': 'cable', 'col': 0, 'row': 0, 'rows': 2, 'label': {'fr': 'Câble série / USB-série', 'en': 'Serial / USB-serial cable'},
              'sub': ['COM3']},
             {'id': 'kom', 'col': 1, 'row': 0, 'rows': 2, 'label': {'fr': 'Poste Windows', 'en': 'Windows computer'},
              'sub': [{'fr': 'kom.exe, aucun flux réseau', 'en': 'kom.exe, no network flow'}]},
             {'id': 'putty', 'col': 2, 'row': 0, 'rows': 2, 'label': 'putty.exe', 'sub': ['-serial COM3']},
         ],
         'links': [
             {'from': 'cable', 'to': 'kom', 'port': 'COM', 'proto': 'autre', 'autre': {'fr': 'série', 'en': 'serial'}, 'flow': 'putty'},
             {'from': 'kom', 'to': 'putty', 'proto': 'autre', 'autre': {'fr': 'lancement local', 'en': 'local start'}, 'flow': 'putty'},
         ]},
    ],
    'firewall': [
        {'title': {'fr': 'Pare-feu Windows (PowerShell, administrateur) : sortant seul', 'en': 'Windows Firewall (PowerShell, administrator): outbound only'},
         'lang': 'powershell',
         'code': {'fr': "# Aucune règle entrante n'est nécessaire. Si le sortant est bloqué par défaut :\n"
                        "New-NetFirewallRule -DisplayName 'kom - mises a jour GitHub' -Direction Outbound `\n"
                        "  -Program \"$env:USERPROFILE\\Downloads\\kom.exe\" -Protocol TCP -RemotePort 443 -Action Allow\n"
                        "# (adapter -Program au chemin réel de kom.exe ; derrière un proxy, autoriser le port du proxy)\n",
                  'en': "# No inbound rule is needed. If outbound is blocked by default:\n"
                        "New-NetFirewallRule -DisplayName 'kom - GitHub updates' -Direction Outbound `\n"
                        "  -Program \"$env:USERPROFILE\\Downloads\\kom.exe\" -Protocol TCP -RemotePort 443 -Action Allow\n"
                        "# (set -Program to the real path of kom.exe; behind a proxy, allow the proxy port instead)\n"}},
        {'title': {'fr': 'Proxy filtrant : noms à autoriser', 'en': 'Filtering proxy: names to allow'}, 'lang': 'text',
         'code': "api.github.com:443\ngithub.com:443\nrelease-assets.githubusercontent.com:443\n"},
    ],
}
