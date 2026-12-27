# Guide d'utilisation — LAME Scalpel

**« LAME Scalpel — vérifiez un PC avant de payer »**
Édité par **LAME informatique** (*On répare, on conseille, on simplifie* — Bukavu, Sud-Kivu, RDC).

---

## 1. À quoi sert LAME Scalpel ?

LAME Scalpel aide toute personne qui achète un ordinateur portable ou de bureau (**neuf ou d'occasion**), ou qui veut comprendre son propre PC Windows, à vérifier **en quelques minutes et 100 % hors ligne** :

- Les composants réels détectés par Windows (modèle, processeur et génération, RAM installée et emplacements libres déclarés, disques physiques HDD/SSD, carte graphique, écran, batterie et état secteur).
- Le fonctionnement des organes de base grâce à une inspection guidée étape par étape (écran, clavier AZERTY/QWERTY, pavé tactile ou souris, audio gauche/droite, microphone et webcam avec votre consentement explicite, ports USB avec une 2e clé, châssis et chargeur).
- La cohérence entre l'annonce du vendeur et ce que Windows observe réellement (y compris les écarts normaux comme `500 Go` affichés `465,8 Gio`).
- Les usages raisonnables du PC, les conseils concrets d'amélioration (sans dépense d'abord) et l'export d'un rapport **HTML autonome lisible sur WhatsApp** ou **JSON pour comparer plusieurs PC**.

LAME Scalpel **ne donne jamais de score magique sur 100**, **n'accuse jamais de fraude** et **ne remplace pas une garantie ni un examen interne en atelier**.

---

## 2. Démarrer sur clé USB (mode portable) ou après installation

### Sur clé USB (recommandé devant un vendeur)
1. Copiez le contenu de l'archive portable (`lame-scalpel.exe`, `.portable`, guides) sur une clé USB dédiée.
2. Demandez l'autorisation au vendeur : *« Avant d'acheter, je souhaite brancher une clé contenant un outil de lecture seul LAME Scalpel qui ne modifie rien sur votre Windows ni ne lit vos fichiers personnels. »*
3. Double-cliquez sur `lame-scalpel.exe` (fonctionne en compte utilisateur standard).
4. Si la présence du fichier `.portable` est détectée à côté du programme, la barre supérieure indique **Mode portable USB actif**.

### Version installée
Exécutez `LAME-Scalpel-Setup-Windows-x64.exe` : l'installation s'effectue uniquement dans votre dossier utilisateur (`%LOCALAPPDATA%\Programs\LAME Scalpel`) sans demander de droits administrateur.

---

## 3. Les 7 écrans du logiciel

| Onglet | Rôle principal |
|---|---|
| **Accueil** | Choisir la situation (*Achat d'occasion*, *Achat neuf*, *Mon PC actuel*) et le format (*Portable*, *Bureau*), lire les précautions face au vendeur, et démarrer l'inspection. |
| **Inspection** | **1 test à la fois** : 8 étapes physiques guidées + 3 vérifications actives bornées et annulables à tout instant (CPU <= 10 s, RAM <= 128 Mio, lecture disque temporaire <= 32 Mio). |
| **Mon PC** | Fiches en français clair + volet déroulant pour emplacements RAM SMBIOS, volumes logiques, SMART basique, périphériques PnP, journaux Windows 30 j (WHEA, Kernel-Power 41, disque) et estimation Windows 11. |
| **Conseils** | Conseils structurés (*ce qui se passe → ce que ça veut dire → action gratuite → option matérielle → vérification avant achat*), repères modèles (ProBook/EliteBook, Latitude, ThinkPad), 10 usages concrets et simulateur d'évolution sans chiffres inventés. |
| **Comparer** | Comparaison structurée avec les annonces du vendeur (RAM, stockage Go/Gio, SSD/HDD, batterie neuve) + comparaison multi-PC par import de rapports JSON. |
| **Rapports** | Export d'un fichier HTML autonome (sans script, logo officiel intégré, optimisé mobile/WhatsApp) ou JSON v1.0. Aucune donnée personnelle, clé Windows, MAC ou numéro de série n'est incluse. |
| **Paramètres & À propos** | Thème clair / sombre, effacement complet des saisies et résultats en mémoire, version de la base de connaissances et attribution Slint (`AboutSlint`). |

---

## 4. Rappel important sur SmartScreen (version bêta interne)

La présente diffusion bêta interne n'est pas encore signée avec un certificat Authenticode commercial. Avant de l'exécuter sur une machine de confiance, vérifiez l'empreinte `SHA-256` dans `SHA256SUMS.txt` avec PowerShell :

```powershell
Get-FileHash .\lame-scalpel.exe -Algorithm SHA256
```
