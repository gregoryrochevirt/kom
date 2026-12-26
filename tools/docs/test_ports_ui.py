"""La boîte « Ports réseau » / « Network ports » de kom (src/main.rs, ports_text) reprend le tableau 3 colonnes
de tools/docs/ports_data.py : chaque flux réseau y figure (source → destination | port | protocole), en français et
en anglais ; l'« À propos » donne auteurs, licence + lien, code source et slogan exacts.

Lancer : python3 -m pytest tools/docs
"""
import re
import sys
from pathlib import Path

ICI = Path(__file__).resolve().parent
sys.path.insert(0, str(ICI))
from ports_data import DONNEES  # noqa: E402

SRC = (ICI.parents[1] / 'src' / 'main.rs').read_text(encoding='utf-8')


def fonction(nom):
    i = SRC.index(f'fn {nom}(')
    return SRC[i:SRC.index('\n}\n', i)]


def test_ports_text_suit_le_tableau():
    corps = fonction('ports_text')
    fr, en = corps.split('\n    } else {\n', 1)
    for f in DONNEES['flows']:
        if f['port'] == '—':   # local (PuTTY) : pas de port réseau
            continue
        for lang, bloc in (('fr', fr), ('en', en)):
            dst = f['dst'][lang] if isinstance(f['dst'], dict) else f['dst']
            assert f"{f['src']} → {dst} | {f['port']} | {f['proto']}" in bloc, dst
    assert "aucun port (ni TCP ni UDP)" in fr and 'listens on no port (neither TCP nor UDP)' in en


def test_a_propos_complet():
    corps = fonction('about_text')
    for t in ('Gregory Roche et Claude Code', 'Gregory Roche and Claude Code', 'AGPL-3.0-or-later',
              'https://www.gnu.org/licenses/agpl-3.0.html'):
        assert t in SRC, t
    assert '{AUTHORS_FR}' in corps and '{AUTHORS}' in corps and '{LICENSE_URL}' in corps
    assert "L'intelligence artificielle est formidable, ne lui faites pas confiance." in corps
    assert "kom a été écrit avec l'aide d'une IA : malgré tous ses talents, elle se trompe parfois," in corps
    assert 'exactement comme les humains. Vérifiez vos sauvegardes \\u{1F60A}' in corps
    assert "Artificial intelligence is amazing — don't trust it." in corps
    assert 'kom was written with the help of an AI: for all its talents, it sometimes gets things wrong,' in corps
    assert 'exactly like humans do. Check your backups \\u{1F60A}' in corps
    assert re.search(r'Code source : \{src\}', corps) and re.search(r'Source code: \{src\}', corps)
