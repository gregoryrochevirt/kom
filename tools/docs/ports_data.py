"""Flux réseau de kom (source unique de la page Ports : doc, schémas ; la boîte « Ports réseau » de src/main.rs
reprend le même tableau en texte).

Relevé dans le code (2026-12-25) : src/main.rs — aucune socket ouverte en écoute (ni TcpListener, ni bind) ;
seul client réseau : http_get (WinHTTP, proxy système automatique, redirections suivies) appelé par la
vérification des mises à jour : https://api.github.com/repos/<dépôt>/releases/latest, puis
https://github.com/<dépôt>/releases/download/<tag>/kom.exe(.sha256), que GitHub redirige (302, constaté le
2026-12-25) vers release-assets.githubusercontent.com. PuTTY est lancé en local (CreateProcess, liaison série) :
aucun port réseau. Adresses : exemples RFC 5737 uniquement.
1.7.0 (2026-12-26) : sauvegarde planifiée de l'application (src/appbackup.rs) écrite par std::fs dans le dossier
choisi ; chemin \\serveur\partage ou lecteur réseau = SMB 445/TCP vers le NAS / serveur de fichiers (client SMB de
Windows) ; dossier local = aucun flux.
"""

DONNEES = {
    'id': 'kom',
    'name': 'kom',
    'intro': {
        'fr': "kom n'écoute sur aucun port. Flux réseau sortants, optionnels : la vérification des mises à jour sur "
              "GitHub et la sauvegarde planifiée vers un partage réseau (NAS, serveur Windows). Le port COM et PuTTY "
              "restent sur le poste.",
        'en': 'kom listens on no port. Outbound network flows, optional: the update check on GitHub and the scheduled '
              'backup to a network share (NAS, Windows server). The COM port and PuTTY stay on the computer.',
    },
    'flows': [
        {'id': 'api', 'src': 'kom.exe', 'dst': 'api.github.com', 'port': '443', 'proto': 'TCP', 'required': False},
        {'id': 'dl', 'src': 'kom.exe', 'dst': 'github.com', 'port': '443', 'proto': 'TCP', 'required': False},
        {'id': 'assets', 'src': 'kom.exe', 'dst': 'release-assets.githubusercontent.com', 'port': '443',
         'proto': 'TCP', 'required': False},
        {'id': 'backup', 'src': 'kom.exe', 'dst': {'fr': 'partage de sauvegarde (NAS, serveur Windows)',
                                                    'en': 'backup share (NAS, Windows server)'},
         'port': '445', 'proto': 'TCP', 'required': False,
         'note': {'fr': 'SMB, si le dossier de sauvegarde est un chemin \\\\serveur\\partage ou un lecteur réseau',
                  'en': 'SMB, when the backup folder is a \\\\server\\share path or a network drive'}},
        {'id': 'putty', 'src': 'kom.exe', 'dst': {'fr': 'putty.exe (même poste)', 'en': 'putty.exe (same computer)'},
         'port': '—', 'proto': '—', 'required': False,
         'note': {'fr': 'local, liaison série', 'en': 'local, serial link'}},
    ],
    'notes': [
        {'fr': 'Derrière un proxy (WinHTTP, proxy système), ouvrir le port du proxy plutôt que 443 en direct.',
         'en': 'Behind a proxy (WinHTTP, system proxy), open the proxy port rather than 443 directly.'},
    ],
    'deployments': [
        {'id': 'poste', 'title': {'fr': 'Poste avec accès Internet', 'en': 'Computer with Internet access'},
         'nodes': [
             {'id': 'cable', 'col': 0, 'row': 0, 'rows': 2, 'icon': 'serie',
              'label': {'fr': 'Câble série', 'en': 'Serial cable'}, 'sub': ['COM3, COM4…']},
             {'id': 'putty', 'col': 0, 'row': 2, 'rows': 2, 'icon': 'poste', 'label': 'putty.exe'},
             {'id': 'kom', 'col': 1, 'row': 0, 'rows': 6, 'icon': 'self', 'label': 'kom.exe',
              'sub': [{'fr': 'poste Windows', 'en': 'Windows computer'}]},
             {'id': 'api', 'col': 2, 'row': 0, 'rows': 2, 'icon': 'github', 'label': 'api.github.com'},
             {'id': 'gh', 'col': 2, 'row': 2, 'rows': 2, 'icon': 'github', 'label': 'github.com',
              'sub': ['release-assets.githubusercontent.com']},
             {'id': 'nas', 'col': 2, 'row': 4, 'rows': 2, 'icon': 'sauvegarde',
              'label': {'fr': 'Partage de sauvegarde', 'en': 'Backup share'},
              'sub': [{'fr': 'NAS, serveur Windows', 'en': 'NAS, Windows server'}]},
         ],
         'links': [
             {'from': 'cable', 'to': 'kom', 'proto': 'autre', 'autre': 'COM', 'flow': 'putty'},
             {'from': 'kom', 'to': 'putty', 'proto': 'autre', 'autre': 'local', 'flow': 'putty'},
             {'from': 'kom', 'to': 'api', 'port': '443', 'proto': 'tcp', 'flow': 'api'},
             {'from': 'kom', 'to': 'gh', 'port': '443', 'proto': 'tcp', 'flow': 'dl'},
             {'from': 'kom', 'to': 'gh', 'port': '443', 'proto': 'tcp', 'flow': 'assets'},
             {'from': 'kom', 'to': 'nas', 'port': '445', 'proto': 'tcp', 'flow': 'backup'},
         ]},
        {'id': 'isole', 'title': {'fr': 'Poste isolé', 'en': 'Isolated computer'},
         'desc': {'fr': 'Mises à jour coupées, sauvegarde dans un dossier local : aucun flux réseau.',
                 'en': 'Updates turned off, backup to a local folder: no network flow.'},
         'nodes': [
             {'id': 'cable', 'col': 0, 'row': 0, 'rows': 2, 'icon': 'serie',
              'label': {'fr': 'Câble série', 'en': 'Serial cable'}, 'sub': ['COM3']},
             {'id': 'kom', 'col': 1, 'row': 0, 'rows': 2, 'icon': 'self', 'label': 'kom.exe'},
             {'id': 'putty', 'col': 2, 'row': 0, 'rows': 2, 'icon': 'poste', 'label': 'putty.exe'},
         ],
         'links': [
             {'from': 'cable', 'to': 'kom', 'proto': 'autre', 'autre': 'COM', 'flow': 'putty'},
             {'from': 'kom', 'to': 'putty', 'proto': 'autre', 'autre': 'local', 'flow': 'putty'},
         ]},
    ],
}
