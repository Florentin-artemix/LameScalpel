# Limites honnêtes de détection — LAME Scalpel

LAME Scalpel privilégie la transparence : une mesure absente ou impossible à confirmer en compte standard est toujours indiquée comme **« Indisponible »** ou **« À vérifier »**, jamais inventée.

## Ce que LAME Scalpel observe de manière fiable
- Modèle système, mode d'amorçage (UEFI/BIOS), présence Secure Boot et puce TPM déclarés par Windows.
- Modèle processeur, cœurs physiques/logiques, fréquences courantes et architecture.
- Mémoire installée vs utilisable, nombre d'emplacements et barrettes exposés par SMBIOS Type 17 (lorsque le firmware les renseigne correctement).
- Distinction disque physique vs partition logique, bus (NVMe/SATA/USB), nature SSD vs HDD mécanique, alerte SMART prédictive basique.
- Carte graphique intégrée/dédiée, VRAM dédiée et mémoire partagée via DXGI.
- Capacité actuelle de charge maximale de batterie par rapport à la capacité d'origine et nombre de cycles lorsque le contrôleur ACPI les expose.
- Événements Windows récents (WHEA, Kernel-Power 41, erreurs disque sur 30 jours) dans les journaux existants.

## Ce qu'un logiciel NE PEUT PAS voir ou garantir
1. **État physique et réparations antérieures** : carte mère réparée/soudée, pâte thermique sèche, ventilateur encrassé, traces d'oxydation/liquide, batterie physiquement gonflée, charnières fragilisées ou faux contact mécanique du connecteur de charge.
2. **Durée réelle d'autonomie batterie** : même une batterie affichant 70 % de capacité peut couper brusquement sous charge (chute de 35 % à 5 %). Seul un essai réel sur batterie débranchée renseigne sur sa stabilité.
3. **Santé détaillée SMART complète et puces NAND fatiguées** : en compte standard sans pilote propriétaire, Windows expose surtout l'indicateur prédictif général ; un SSD sans alerte peut déjà ralentir fortement en écriture longue ou contenir des secteurs réalloués non exposés par ce canal.
4. **Capacité maximale RAM ou présence réelle d'un slot libre M.2/SO-DIMM** : certains firmwares déclarent un plafond SMBIOS théorique supérieur ou différent des limites physiques de la carte mère, ou ne signalent pas si une barrette est soudée. Vérifiez la fiche modèle exacte avant d'acheter de la RAM ou un SSD.
5. **Compatibilité garantie à 100 % avec Windows 11 ou ESU Windows 10** : l'estimation locale contrôle les critères de base (UEFI, TPM 2.0, RAM >= 4 Go, stockage >= 64 Go, famille CPU), mais ne remplace pas la liste officielle Microsoft des références exactes ni le statut commercial d'une éventuelle licence ESU.
6. **Journaux Windows vides après réinstallation** : un vendeur ayant réinstallé Windows la veille repart avec des journaux à zéro erreurs sur 30 jours ; 0 erreur enregistrée ne prouve pas l'absence d'incident matériel antérieur.
7. **Capteur thermique universel** : sans pilote administrateur dédié par fabricant, beaucoup de PC portables n'exposent pas leur température CPU aux API standard ; le test actif reste donc borné à 10 s et surveillé à l'oreille et au toucher.
8. **Panne future imprévisible et verdict d'achat** : un PC conforme aujourd'hui peut tomber en panne plus tard. LAME Scalpel fournit des faits pour discuter calmement, jamais un certificat ou un feu vert juridique.
