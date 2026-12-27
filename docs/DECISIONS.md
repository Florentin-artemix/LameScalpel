# Décisions techniques — LAME Scalpel

## 1. Choix de la pile UI : Rust + Slint (`x86_64-pc-windows-msvc`)

- **Décision** : Rust + Slint natif (`slint 1.19.1`), cible `x86_64-pc-windows-msvc`, sans WebView2, sans Electron et sans runtime externe (.NET/Python).
- **Licence Slint retenue** : **Slint Royalty-Free License v2.0** (validée par Henry le 22/12/2026).
  - Obligation respectée dans l'application : affichage du widget officiel `AboutSlint` dans l'onglet **« À propos »** accessible depuis la barre supérieure.
  - Aucune clause copyleft imposée sur le code métier de LAME Scalpel.
- **Rendu logiciel par défaut (`renderer-software`)** :
  - Décision prise suite à un essai réel sur la machine de référence (**HP ProBook 640 G4**, **Intel UHD Graphics 620**, pilote `31.0.101.2141`) :
    - Avec **FemtoVG OpenGL**, la fenêtre s'est ouverte en `225 ms` mais est restée **entièrement blanche** et consommait `141,75 Mo` de *Working Set* (`86,31 Mo` *Private Bytes*).
    - Avec le **rendu logiciel Slint (`software`)**, la fenêtre s'est affichée nettement en **`89 ms`**, avec seulement `34,85 Mo` de *Working Set* (`18,05 Mo` *Private Bytes*).
  - Le rendu logiciel est donc activé par défaut (avec option `--femtovg` conservée pour diagnostics GPU ultérieurs).

## 2. Portabilité réelle sans runtime (`+crt-static`)

- L'inspection initiale via `dumpbin /dependents` a révélé une dépendance dynamique à `VCRUNTIME140.dll` et aux DLL CRT UCRT API-set, risquant un échec au lancement sur un Windows 10 vierge sans Redistribuable Visual C++ installé.
- L'ajout de `rustflags = ["-C", "target-feature=+crt-static"]` dans `.cargo/config.toml` a supprimé cette dépendance : le binaire portable ne dépend plus que des DLL système standard de Windows (`kernel32.dll`, `user32.dll`, `gdi32.dll`, `setupapi.dll`, `powrprof.dll`, etc.).

## 3. Stratégie d'acquisition matérielle Windows (lecture seule, compte standard)

Objectif : éviter les appels lents à des scripts externes (`powershell.exe`, `wmic.exe` obsolète) et éviter toute dépendance réseau ou service persistant.

- **Processeur** : Registre `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0` (`ProcessorNameString`, `VendorIdentifier`, `~MHz`), `GetNativeSystemInfo`, `GetLogicalProcessorInformationEx(RelationProcessorCore)` pour cœurs physiques/logiques, et `CallNtPowerInformation(ProcessorInformation)` pour la fréquence actuelle/maximale.
- **Mémoire vive (RAM)** : `GetPhysicallyInstalledSystemMemory` (capacité physique déclarée) + `GlobalMemoryStatusEx` (RAM utilisable par Windows, RAM disponible, charge), en distinguant toujours « installée » et « utilisable ».
- **Disques physiques** : Énumération via `SetupDiGetClassDevsW(GUID_DEVINTERFACE_DISK)` + `DeviceIoControl` avec accès métadonnées (`dwDesiredAccess = 0`) :
  - `IOCTL_STORAGE_QUERY_PROPERTY` (`StorageDeviceProperty` pour modèle/bus et `StorageDeviceSeekPenaltyProperty` pour SSD vs HDD mécanique).
  - `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` pour la taille physique en octets.
  - `IOCTL_STORAGE_GET_DEVICE_NUMBER` comparé au volume Windows (`GetWindowsDirectoryW`) pour identifier le disque système sans confondre partitions et disques physiques.
- **Batterie** : `GetSystemPowerStatus` complété par `SetupDiGetClassDevsW(GUID_DEVICE_BATTERY)` + `IOCTL_BATTERY_QUERY_TAG` / `IOCTL_BATTERY_QUERY_INFORMATION` (`DesignedCapacity`, `FullChargedCapacity`, `CycleCount`, nom) et `IOCTL_BATTERY_QUERY_STATUS`.
  - Sur le HP ProBook 640 G4 de test, `Win32_Battery` via CIM/WMI ne renvoyait aucune instance alors que les IOCTL natifs ont lu avec succès `27 178 mWh / 48 017 mWh` (`57 %`, `757` cycles) en quelques millisecondes.
  - Si aucune interface batterie n'est trouvée et que Windows indique `NoSystemBattery`, l'état est présenté honnêtement comme *« Aucune batterie détectée par Windows »*, jamais comme une fausse mesure `0 %`.
  - Si les capacités de conception/pleine charge sont nulles, bloquées ou incohérentes (`> 150 %`), le pourcentage d'usure est marqué indisponible.

## 4. Identité visuelle

- Couleurs officielles exclusives : `#003C8A`, `#0088C3`, `#00AFDD`, `#0B1221`, `#FFFFFF`, avec neutres `#F4F8FC`, `#2E3D55` et statuts accessibles (symbole + texte) `#1B8A4B`, `#B25E00`, `#C0392B`.
- Logo officiel `Logo_LAME_INFORMATIQUE_concept3.png` conservé octet pour octet (SHA-256 : `9033311d9c8ff79f55a31527f1b46e8adb9021ae08bc08e2de707b20d92ff72c`), cadré à l'affichage via `source-clip-*` dans une cartouche blanche sans modifier ni déformer le fichier maître.

## 5. Lots 1–3 : Périmètre public, base de connaissances et empaquetage

- **Base de connaissances (`knowledge/`)** : règles JSON sourcées et validées à la compilation sans appel réseau ; aucune note globale magique sur 100 ni accusation automatique de fraude lors des comparaisons avec les annonces vendeur.
- **Tests guidés & tests actifs bornés** : un seul test affiché à la fois dans l'onglet *Inspection* ; aucune persistance des touches tapées (le clavier visuel AZERTY/QWERTY ne garde qu'un booléen par touche testée en mémoire pendant la session) ; consentement explicite requis pour micro et webcam en RAM uniquement ; tests actifs plafonnés (CPU <= 10 s, RAM <= 128 Mio, lecture disque temporaire <= 32 Mio) et annulables immédiatement via `Arc<AtomicBool>`.
- **Périphériques PnP (code 22)** : les adaptateurs virtuels VPN (ExpressVPN, OpenVPN, WireGuard, Tailscale) et les périphériques désactivés volontairement (`CM_PROB_DISABLED` code 22) sont filtrés pour éviter de fausses alertes matérielles dans *Ports & Périphériques*.
- **Rapports HTML WhatsApp & JSON v1.0** : HTML strictement autonome (0 `<script>`, 0 requête externe, échappement HTML complet, logo officiel encodé Base64) ; boîtes de dialogue natives Windows `GetSaveFileNameW` / `GetOpenFileNameW` avec `OFN_NOCHANGEDIR`.
- **Icône produit & ressources Windows** : icône géométrique originale *Scalpel* (`16` à `256 px` dans `assets/icons/lame-scalpel.ico`, distincte du logo LAME) compilée avec les métadonnées PE (`CompanyName`, `FileDescription`, `LegalCopyright`) directement via `rc.exe` du Windows SDK `10.0.22621.0`.
- **Distribution portable & installateur NSIS** : archive ZIP portable incluant le marqueur `.portable` et installateur NSIS par utilisateur (`RequestExecutionLevel user` dans `%LOCALAPPDATA%\Programs\LAME Scalpel`). La version bêta interne étant non signée numériquement (sans certificat Authenticode commercial à ce stade), elle est livrée avec `SHA256SUMS.txt` et mention explicite sans aucun contournement de SmartScreen.
