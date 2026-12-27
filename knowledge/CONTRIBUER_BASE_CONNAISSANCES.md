# Enrichir la base de connaissances hors ligne (`knowledge/`)

La base de connaissances de **LAME Scalpel** est intégrée au binaire à la compilation pour garantir un fonctionnement **100 % hors ligne**, rapide et reproductible.

## Fichiers et rôle

- `manifest.json` : version de la base (`kb_version`), date de révision, périmètre couvert et lacunes connues.
- `sources.json` : registre des sources techniques vérifiées (`id`, titre, URL de référence, date de consultation, portée).
- `oem_families.json` : fiches d'orientation par grande famille de PC (HP ProBook/EliteBook, Dell Latitude, Lenovo ThinkPad).
- `usages.json` : profils d'usages courants Windows avec seuils minimaux/confort RAM, cœurs, SSD et GPU.
- `advice_rules.json` : conseils structurés (*ce qui se passe → ce que ça veut dire → action gratuite → option matérielle → vérification avant achat*).

## Règles de contribution strictes

1. **Aucune affirmation non sourcée** : chaque nouvelle entrée dans `advice_rules.json`, `usages.json` ou `oem_families.json` doit référencer un `source_id` présent dans `sources.json`.
2. **Ton LAME informatique** : français accessible, neutre, factuel, sans score magique, sans accusation de fraude et sans promesse chiffrée inventée (aucun « +35 % » ni prix local figé).
3. **Validation automatique** : les tests unitaires de `crates/knowledge-engine` vérifient à chaque compilation l'intégrité des schémas JSON, l'unicité des identifiants et l'absence de `source_id` orphelin via :
   ```powershell
   cargo test -p lame-scalpel-knowledge-engine
   ```
