# Licences des dépendances — LAME Scalpel (`0.2.0`)

Inventaire généré à partir du graphe résolu et verrouillé (`Cargo.lock`) pour la cible `x86_64-pc-windows-msvc` (`cargo metadata --locked --filter-platform x86_64-pc-windows-msvc --format-version 1`).

## Résumé de conformité

- **Nombre total de paquets dans le graphe Windows x64** : `329` (`5` crates internes LAME Scalpel + `324` dépendances externes).
- **Crates internes LAME Scalpel (`Proprietary`)** : `lame-scalpel` (`crates/app`), `lame-scalpel-domain` (`crates/domain`), `lame-scalpel-windows-inspector` (`crates/windows-inspector`), `lame-scalpel-knowledge-engine` (`crates/knowledge-engine`), `lame-scalpel-reports` (`crates/reports`).
- **Licence de l'interface graphique (Slint `1.19.1`, `13` paquets)** : utilisée sous **`LicenseRef-Slint-Royalty-free-2.0`** (choix validé le 22/12/2026). Conformément aux conditions d'attribution de Slint Royalty-Free v2.0, le widget officiel `AboutSlint` est affiché dans l'onglet **Paramètres & À propos**.
- **Ressources Windows & icône** : compilées directement via `rc.exe` du Windows SDK `10.0.22621.0` sans dépendance tierce additionnelle ; icône géométrique *Scalpel* créée en interne aux couleurs officielles LAME.
- **Dépendances réseau / télémétrie** : `0` crate client HTTP ou réseau dans le binaire final (`TCP = 0`, `UDP = 0` vérifiés à l'exécution).
- **Runtime C/C++** : lié statiquement (`+crt-static`), aucune dépendance à `VCRUNTIME140.dll`.
- **Aucune dépendance GPL-only ou AGPL** dans le binaire compilé.

## Répartition des licences (graphe `x86_64-pc-windows-msvc`)

| Licence SPDX | Nombre de paquets |
|---|---:|
| `MIT OR Apache-2.0` | 161 |
| `MIT` | 40 |
| `Apache-2.0 OR MIT` | 30 |
| `Unicode-3.0` | 27 |
| `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` (utilisée sous `LicenseRef-Slint-Royalty-free-2.0`) | 13 |
| `Apache-2.0` | 11 |
| `MIT/Apache-2.0` | 6 |
| `MIT OR Apache-2.0 OR Zlib` | 5 |
| `Proprietary` (crates internes LAME Scalpel) | 5 |
| `Zlib` | 3 |
| `Unlicense OR MIT` | 3 |
| `Zlib OR Apache-2.0 OR MIT` | 3 |
| `BSD-3-Clause` | 3 |
| `BSD-3-Clause OR MIT OR Apache-2.0` | 2 |
| `MIT OR Zlib OR Apache-2.0` | 2 |
| `BSD-3-Clause OR Apache-2.0` | 2 |
| `BSL-1.0` | 2 |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | 2 |
| `Apache-2.0/MIT` | 2 |
| `Apache-2.0 AND MIT` | 1 |
| `0BSD OR MIT OR Apache-2.0` | 1 |
| `(MIT OR Apache-2.0) AND Unicode-3.0` | 1 |
| `BSD-2-Clause` | 1 |
| `Apache-2.0 / MIT` | 1 |
| `CC0-1.0 OR Apache-2.0` | 1 |
| `ISC` | 1 |
