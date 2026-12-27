# LAME Scalpel

**« LAME Scalpel — vérifiez un PC avant de payer »**
Un logiciel Windows de **LAME informatique** (*« On répare, on conseille, on simplifie »* — Bukavu, Sud-Kivu, RDC).

## Objet du logiciel

Logiciel Windows **100 % hors ligne**, **portable sur clé USB** (`.portable`, aucune installation ni runtime externe grâce au linkage statique `+crt-static`) et **installable par utilisateur** (sans droits administrateur), conçu en français simple pour tout achat d'un PC **neuf ou d'occasion** ou le contrôle de son propre PC :

1. **Mon PC** : inventaire matériel factuel en lecture seule (système/UEFI/Secure Boot/TPM, CPU & génération, RAM installée/utilisable + emplacements SMBIOS Type 17, disques physiques HDD/SSD + SMART basique séparés des volumes logiques, GPU VRAM dédiée vs partagée, écran, périphériques/PnP, batterie usure vs charge + cycles, journaux Windows 30 j et estimation Windows 11).
2. **Inspection guidée (1 test à la fois)** : écran (couleurs unies), clavier visuel AZERTY/QWERTY sans historique de frappe, pavé tactile vs souris externe, audio gauche/droite, microphone et webcam sur consentement explicite en RAM uniquement, ports USB via 2e clé, châssis & chargeur, plus 3 vérifications actives bornées et annulables (CPU <= 10 s, RAM <= 128 Mio, lecture disque temporaire <= 32 Mio).
3. **Comparer & Conseils** : comparaison factuelle avec les annonces du vendeur (`500 Go` = `465,8 Gio` reconnu normal), comparaison multi-PC par import JSON, base de connaissances locale sourcée (conseils concrets, 10 usages Windows, simulateur d'évolution honnête).
4. **Rapports** : export HTML autonome optimisé mobile/WhatsApp (zéro script, logo officiel LAME intégré) et JSON v1.0, sans aucune donnée personnelle ni identifiant privé.

## Architecture du workspace

- `crates/domain` : types métier, provenance des mesures, normalisation Go/Gio, comparaison vendeur.
- `crates/windows-inspector` : acquisition Win32/SetupAPI/Storage IOCTL/DXGI/Power/WinMM/Media Foundation en lecture seule.
- `crates/knowledge-engine` : base de connaissances JSON sourcée et validée (`knowledge/`).
- `crates/reports` : rapports HTML WhatsApp, JSON v1.0 atomique, comparaison multi-PC.
- `crates/app` : interface Slint (`LicenseRef-Slint-Royalty-free-2.0`, rendu logiciel par défaut), icône produit et ressources Windows (`app.rc`).
- `packaging/` : script NSIS par utilisateur et notice portable USB.
- `docs/` : [GUIDE_UTILISATEUR.md](docs/GUIDE_UTILISATEUR.md), [ARCHITECTURE.md](docs/ARCHITECTURE.md), [LIMITES_DETECTION.md](docs/LIMITES_DETECTION.md), [DECISIONS.md](docs/DECISIONS.md), [THIRD_PARTY_LICENSES.md](docs/THIRD_PARTY_LICENSES.md).

## Prérequis & Vérification

- Rust (`x86_64-pc-windows-msvc`, `1.100.1`), Visual Studio 2022 Build Tools (`vcvars64.bat`), Windows SDK `10.0.22621`, NSIS `3.x` (`makensis.exe`).

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --target x86_64-pc-windows-msvc
```

Options CLI utiles :
- `lame-scalpel.exe` : lance l'interface (rendu logiciel compatible tout GPU)
- `lame-scalpel.exe --dark` : démarre en thème sombre
- `lame-scalpel.exe --tab <0..6>` / `--about` : ouvre directement un onglet donné
- `lame-scalpel.exe --femtovg` : force le moteur OpenGL (diagnostic GPU)
- `lame-scalpel.exe --dump-snapshot sortie.txt` : écrit le relevé matériel texte sans interface graphique
