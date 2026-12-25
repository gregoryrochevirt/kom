#!/usr/bin/env python3
"""Génère la page Ports de kom à partir de tools/docs/ports_data.py :
docs/images/ports-*-{fr,en}.svg, docs/ports.md, docs/ports.en.md, docs/ports.html. kom n'a pas d'interface web : la boîte « Ports réseau » du menu (src/main.rs,
show_ports) reprend ce tableau en texte et ouvre docs/ports.md du dépôt public.

Usage : python3 tools/docs/schema-ports.py
"""
import sys
from pathlib import Path

ICI = Path(__file__).resolve().parent
RACINE = ICI.parents[1]
sys.path.insert(0, str(ICI))
import ports_schema  # noqa: E402
from ports_data import DONNEES  # noqa: E402

if __name__ == '__main__':
    for p in ports_schema.generer(DONNEES, RACINE):
        print(p.relative_to(RACINE))
