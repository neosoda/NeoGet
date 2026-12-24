# Passer de NeoTech Toolkit à NeoGet

NeoGet 3.0 reprend les fonctions de NeoTech Toolkit dans une seule application. Aucun script, certificat ou module PowerShell n'est à installer.

## Où retrouver chaque fonction

| NeoTech Toolkit | NeoGet | Ligne de commande |
|---|---|---|
| Synthèse machine et OS (NTAudit) | Tableau de bord | `audit --categories system` |
| CPU, RAM, carte mère, GPU (NTAudit) | Matériel > Composants | `hardware` |
| Pilotes (NTAudit) | Matériel > Pilotes | `drivers` |
| Logiciels installés (NTAudit) | Logiciels > Installés | `software` |
| Windows Update (NTAudit) | Sécurité > Windows Update | `updates` |
| Audit réseau, ARP, Wi-Fi (NTNetwork) | Réseau > Interfaces, Connexions, Tests | `network`, `connections` |
| Volumes, disques, SMART (NTStorage) | Matériel > Disques et volumes | `storage` |
| Nettoyage des fichiers temporaires (NTStorage) | Optimisation > Nettoyage | interface uniquement |
| TPM, Secure Boot, BitLocker, Defender, pare-feu, UAC (NTSecurity) | Sécurité > État | `security` |
| Comptes locaux, stratégies de groupe (NTSecurity) | Sécurité > Comptes et stratégies | `security` |
| Batterie (NTPower) | Matériel > Composants | `hardware` |
| Modes d'alimentation (NTPower) | Performances > Alimentation | `power` |
| Démarrage, tâches planifiées (NTStartup) | Optimisation > Démarrage, Tâches planifiées | `startup`, `tasks` |
| Processus, mesures (NTPerformance) | Performances > Processus | `performance` |
| Services arrêtés (NTPerformance) | Performances > Services, tableau de bord | `services` |
| Événements (NTPerformance) | Performances > Événements | `events` |
| SFC, DISM, réinitialisation de Windows Update (NTRepair) | Réparation | `repair <id> --yes` |
| Rapport TXT et HTML (NTReport) | Rapports | `audit --format html,txt` |
| Outils MMC et panneau de configuration | Réparation > Outils Windows | interface uniquement |

## Ce qui change

- **Secure Boot** : l'ancien module affichait « activé » dès que la commande répondait, même quand elle répondait « non ». NeoGet lit l'état réel.
- **Administrateurs locaux** : le groupe est désigné par son SID. L'ancien module cherchait « Administrateurs » et échouait hors d'un Windows français.
- **DHCP** : l'état est lu sur la bonne interface. L'ancien module confondait deux numérotations.
- **Tests de connectivité** : l'ancien module ne transmettait pas l'hôte à son processus de test. Les tests NeoGet s'exécutent sur la cible saisie.
- **Services en échec** : les services à démarrage différé ou sur déclencheur ne sont plus signalés à tort.
- **Réinitialisation de Windows Update** : les dossiers sont mis de côté, et remis en place si une étape échoue.
- **Donnée absente** : elle est signalée comme inconnue, jamais comme conforme.
- **Rapports** : JSON et mode anonymisé en plus ; les fichiers vont dans `Documents\NeoGet`, plus sur le Bureau.

## Ce qui n'est pas repris

| Élément | Raison |
|---|---|
| Interface WPF, menu console, lanceurs BAT, PS2EXE | Remplacés par l'application et sa ligne de commande |
| Certificat auto-signé et son installation dans les magasins de confiance | Affaiblit la chaîne de confiance du poste |
| Sortie brute de `gpresult` | Dépendait de la langue. NeoGet liste les stratégies appliquées ; `gpresult /h` reste disponible pour le détail |
| Fichier `battery-report.html` sur le Bureau | Les capacités et l'usure sont affichées directement |
| Échantillonnage sur 3 à 30 secondes | Remplacé par le suivi continu de la page Processus |
| Suppression des miniatures sans contrôle | Remplacée par les règles du nettoyage |

## Retirer l'ancien outil

1. Vérifiez sur un poste représentatif que les rapports NeoGet couvrent vos besoins.
2. Remplacez les appels planifiés ou RMM par `NeoGet.exe audit` (voir [CLI.md](CLI.md)).
3. Si vous aviez installé le certificat « NeoTech Toolkit (TechSentinel) », supprimez-le des magasins *Autorités de certification racines de confiance* et *Éditeurs approuvés* avec `certlm.msc` et `certmgr.msc`.
4. Supprimez le dossier de NeoTech Toolkit.
