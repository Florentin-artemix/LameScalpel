# LAME Scalpel

**« LAME Scalpel — vérifiez un PC avant de payer »**
Application Windows de **LAME informatique** (*« On répare, on conseille, on simplifie »* — Bukavu, Sud-Kivu, RDC).

Outil **100 % hors ligne**, portable sur clé USB (`.portable`, runtime C lié statiquement) et installable en compte utilisateur standard sans droits administrateur. Pour le détail fonctionnel et les limites techniques, consultez :

- [Guide d'utilisation](docs/GUIDE_UTILISATEUR.md)
- [Architecture technique](docs/ARCHITECTURE.md)
- [Limites honnêtes de détection](docs/LIMITES_DETECTION.md)
- [Décisions techniques](docs/DECISIONS.md) & [Licences tierces](docs/THIRD_PARTY_LICENSES.md)

## Prérequis et commandes

- Rust (`x86_64-pc-windows-msvc`), Visual Studio 2022 Build Tools (`vcvars64.bat`), Windows SDK `10.0.22621` et NSIS `3.x`.

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --target x86_64-pc-windows-msvc
```

Options CLI utiles : `--dark`, `--about`, `--tab <0..6>`, `--femtovg`, `--dump-snapshot <fichier.txt>`.
