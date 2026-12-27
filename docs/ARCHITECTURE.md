# Architecture technique — LAME Scalpel

## 1. Principes directeurs

- **100 % hors ligne** : aucune dépendance réseau ni client HTTP compilé (`TCP = 0`, `UDP = 0`).
- **Lecture seule par défaut & compte standard** : aucun pilote noyau, aucune modification du Registre, du BIOS/UEFI, de Windows Defender ou des paramètres système.
- **Zéro donnée personnelle exportée** : exclusion stricte des numéros de série matériels/volumes, adresses MAC, SSID Wi-Fi, noms d'utilisateur Windows et clés produit.
- **Linkage C runtime statique** : `.cargo/config.toml` impose `-C target-feature=+crt-static` sur `x86_64-pc-windows-msvc`, supprimant toute dépendance à `VCRUNTIME140.dll`.
- **Rendu Slint logiciel par défaut** : l'interface sélectionne `software` renderer au démarrage pour garantir un affichage fiable sur des pilotes GPU hétérogènes (validé empiriquement sur HP ProBook 640 G4 / Intel UHD 620 où OpenGL FemtoVG produisait une fenêtre blanche). `--femtovg` reste disponible pour diagnostic explicite.

## 2. Découpage du workspace Cargo

1. **`crates/domain`** (`lame-scalpel-domain`)
   - Modèle métier pur sans dépendance Win32/UI.
   - Types matériels (`SystemOverview`, `CpuInfo`, `MemoryInfo`, `PhysicalDiskInfo`, `LogicalVolumeInfo`, `GpuAdapterInfo`, `DisplayInfo`, `PeripheralsSummary`, `BatteryInfo`, `PassiveDiagnosticsSummary`), statuts à double codage symbole + texte (`InspectionStatus`, `TestOutcome`, `MeasurementProvenance`), normalisation binaire/décimale (`format_capacity_dual`), et moteur neutre de comparaison avec les annonces vendeur (`compare_vendor_claims`).
2. **`crates/windows-inspector`** (`lame-scalpel-windows-inspector`)
   - Acquisition Win32/COM/SetupAPI/IOCTL native (`windows` & `windows-sys`) :
     - `system` : SMBIOS OEM, `GetFirmwareType`, Secure Boot, TPM via `tbs.dll` / registre, cycle de vie Windows 10.
     - `cpu` : registre + `GetLogicalProcessorInformationEx` + `CallNtPowerInformation` + `IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED)` + parseur génération Intel/AMD Ryzen.
     - `memory` : `GlobalMemoryStatusEx`, `GetPhysicallyInstalledSystemMemory`, parseur brut SMBIOS Type 16/17 (`GetSystemFirmwareTable`).
     - `storage` & `battery` : `DeviceIoControl` (`IOCTL_STORAGE_QUERY_PROPERTY`, `IOCTL_STORAGE_PREDICT_FAILURE`, `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS`, `IOCTL_BATTERY_QUERY_*`).
     - `gpu` & `display` : DXGI (`IDXGIFactory1` / `DXGI_ADAPTER_DESC1`) et GDI/DPI (`EnumDisplaySettingsW`).
     - `peripherals` & `passive_diag` : `SetupAPI` (`CM_Get_DevNode_Status` en filtrant `CM_PROB_DISABLED` code 22 et tunnels virtuels), WinMM audio, Windows Event Log (`wevtapi` `EvtQuery` sur 30 jours), estimation prérequis Windows 11.
     - `interactive_tests` : tonalité stéréo WinMM, niveau micro RAM (tampon remis à zéro), aperçu unique webcam Media Foundation (fermeture immédiate, zéro écriture disque), delta USB SetupAPI, vérifications actives bornées annulables via `Arc<AtomicBool>`.
     - `win_helpers` : boîtes de dialogue natives `GetSaveFileNameW` / `GetOpenFileNameW` avec `OFN_NOCHANGEDIR`.
3. **`crates/knowledge-engine`** (`lame-scalpel-knowledge-engine`)
   - Charge et valide strictement les fichiers JSON sourcés intégrés depuis `knowledge/` (`manifest.json`, `sources.json`, `oem_families.json`, `usages.json`, `advice_rules.json`) : aucun appel réseau, aucun texte non sourcé, simulateur d'évolution sans chiffres inventés.
4. **`crates/reports`** (`lame-scalpel-reports`)
   - Schéma JSON versionné `1.0`, écriture atomique par fichier temporaire voisin avec gestion claire des erreurs d'écriture (clé pleine/verrouillée), générateur HTML autonome mobile/WhatsApp (zéro `<script>`, échappement HTML strict, logo officiel intégré en Base64), et comparateur multi-PC factuel.
5. **`crates/app`** (`lame-scalpel`)
   - Interface modulaire Slint (`ui/components.slint`, `ui/main.slint`), suivi clavier visuel AZERTY/QWERTY sans historique de frappe (`keyboard.rs`), machine à états testable (`viewmodel.rs`), et ressource Win32 (`build.rs` + `resources/app.rc` compilés via `rc.exe`).
