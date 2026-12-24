# NeoGet — benchmark technique Kudu (revue initiale)
 
Date : 2026-12-24. Références figées :
- NeoGet : [bfa83aa](https://github.com/neosoda/NeoGet/tree/bfa83aa6cc7ee078e0781ee7fb6280f149247f32).
- Kudu : [29f2d67](https://github.com/adventdevinc/kudu/tree/29f2d674d887d058457def55bf7a6d7d8245ab28), MIT (Advent Development Inc).
 
Périmètre : inventaire exhaustif de l'arbre Git (Kudu : 1 790 fichiers suivis, 591 fichiers JS/TS/TSX dans src, 234 fichiers de tests), lecture ciblée de la documentation et des modules ci-dessous. **Ce n'est pas un audit exhaustif de chaque fichier ni un audit dynamique.** Aucune exécution des nettoyeurs ; pas de VM Windows ni de clone local accessible depuis cette session.
 
## Constats et décisions
 
| Sujet | Source Kudu | Application à NeoGet | Priorité |
|---|---|---|---|
| Bilan des suppressions | [cleanup-receipts](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/src/main/services/cleanup-receipts.ts), [measurement](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/src/main/services/cleanup-measurement.ts) | Ne plus masquer les erreurs, rescanner après échec, distinguer estimation et suppression constatée. Première étape dans cette PR. | P0 |
| Confinement des chemins | [deletion-path-policy](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/src/main/services/deletion-path-policy.ts), [cleaner-blockers](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/src/main/services/cleaner-blockers.ts) | Remplacer le parcours/destructeur récursif PowerShell existant par un moteur Rust testable. Refuser racines, UNC, chemins périphériques, reparse points/jonctions, contrôler chaque cible et la reconfirmer à l'exécution ; traiter explicitement les changements entre scan et nettoyage. **Non corrigé dans cette PR.** | P0 |
| Règles déclaratives | [rules](https://github.com/adventdevinc/kudu/tree/29f2d674d887d058457def55bf7a6d7d8245ab28/rules/win32), [loader](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/src/main/rules/loader.ts) | Catalogue JSON embarqué et validé, identifiants fixes, aperçu par application, protections et exclusions, aucun script provenant des règles. Ne jamais intégrer les règles en masse sans revue. | P1 |
| Maintenance native | [managed-cleanup](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/docs/managed-cleanup.md) | DISM StartComponentCleanup sans ResetBase, Delivery Optimization via cmdlet native ; sélection explicite, délais bornés, pas d'estimation inventée. Évaluer le retrait de Prefetch et du nettoyage brut Windows Update. | P1 |
| Réversibilité | [restore-point](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/src/main/services/restore-point.ts), [registry-backups](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/src/main/services/registry-backups.ts) | Sauvegarde ciblée des valeurs et état initial, restauration contrôlée, point de restauration facultatif avec échec visible. Ne pas ajouter de nettoyeur de registre générique. | P1 |
| Désinstallation | [program-uninstaller](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/src/main/services/program-uninstaller.ts), [uninstall-leftovers](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/src/main/services/uninstall-leftovers.ts) | Conserver WinGet et sa file d'opérations ; explorer les restes en lecture seule, sans suppression automatique ni rapprochement approximatif. | P2 |
| Diagnostic stockage | [disk-analyzer](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/src/main/ipc/disk-analyzer.ipc.ts) | Ajouter analyse des volumes, gros fichiers et distribution par type, lecture seule et annulation. Réutiliser System Doctor. | P2 |
| Démarrage | [startup-manager](https://github.com/adventdevinc/kudu/blob/29f2d674d887d058457def55bf7a6d7d8245ab28/src/main/ipc/startup-manager.ipc.ts) | Enrichir le gestionnaire existant : éditeur, cible absente, état précédent, sauvegarde et restauration. | P2 |
 
## Première PR : périmètre volontairement limité
 
- Refus côté Rust des zones nécessitant l'administration pour un utilisateur non élevé, déduplication des identifiants.
- Confirmation en deux temps, estimation alignée sur les zones accessibles, actualisation après erreur.
- Déduplication des chemins identiques et remontée des erreurs PowerShell ; une erreur n'est plus un succès.
- Aucun nouveau chemin supprimé, aucun code source Kudu copié, aucune dépendance nouvelle. Les droits réservés sur le code original NeoGet sont conservés.
 
## Validation obligatoire avant fusion
 
- `npm ci`, `npm test`, `npm run build`, `cargo test --manifest-path src-tauri/Cargo.toml --locked` sur Windows.
- VM jetable : utilisateur standard vs admin, refus d'identifiant inconnu, doublons, dossier absent, fichier verrouillé, accès refusé, sélection annulée/changée, retour UI après échec partiel.
- Les risques de chemins (racine, jonction, alias, répertoires personnalisés et changement après scan) restent à traiter avant d'étendre le moteur de nettoyage. Ne pas présenter cette PR comme une garantie contre les suppressions hors périmètre.
- L'audit intégral Kudu (IPC, services, règles, tests, UI, dépendances/CI) reste à réaliser à partir d'un clone local à la révision indiquée. Prioriser les modules Windows et leur pertinence ; ne pas importer le cloud, les fonctions multiplateformes ni un antivirus maison sans besoin démontré.
