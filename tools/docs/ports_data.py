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
        'fr': "kom n'écoute sur aucun port. Seul flux réseau : la vérification des mises à jour sur GitHub (sortant, "
              "optionnelle). Le port COM et PuTTY restent sur le poste.",
        'en': 'kom listens on no port. Only network flow: the update check on GitHub (outbound, optional). The COM '
              'port and PuTTY stay on the computer.',
    },
    'flows': [
        {'id': 'api', 'src': 'kom.exe', 'dst': 'api.github.com', 'port': '443', 'proto': 'TCP', 'required': False},
        {'id': 'dl', 'src': 'kom.exe', 'dst': 'github.com', 'port': '443', 'proto': 'TCP', 'required': False},
        {'id': 'assets', 'src': 'kom.exe', 'dst': 'release-assets.githubusercontent.com', 'port': '443',
         'proto': 'TCP', 'required': False},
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
             {'id': 'kom', 'col': 1, 'row': 0, 'rows': 4, 'icon': 'self', 'label': 'kom.exe',
              'sub': [{'fr': 'poste Windows', 'en': 'Windows computer'}]},
             {'id': 'api', 'col': 2, 'row': 0, 'rows': 2, 'icon': 'github', 'label': 'api.github.com'},
             {'id': 'gh', 'col': 2, 'row': 2, 'rows': 2, 'icon': 'github', 'label': 'github.com',
              'sub': ['release-assets.githubusercontent.com']},
         ],
         'links': [
             {'from': 'cable', 'to': 'kom', 'proto': 'autre', 'autre': 'COM', 'flow': 'putty'},
             {'from': 'kom', 'to': 'putty', 'proto': 'autre', 'autre': 'local', 'flow': 'putty'},
             {'from': 'kom', 'to': 'api', 'port': '443', 'proto': 'tcp', 'flow': 'api'},
             {'from': 'kom', 'to': 'gh', 'port': '443', 'proto': 'tcp', 'flow': 'dl'},
             {'from': 'kom', 'to': 'gh', 'port': '443', 'proto': 'tcp', 'flow': 'assets'},
         ]},
        {'id': 'isole', 'title': {'fr': 'Poste isolé', 'en': 'Isolated computer'},
         'desc': {'fr': 'Mises à jour coupées : aucun flux réseau.', 'en': 'Updates turned off: no network flow.'},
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
