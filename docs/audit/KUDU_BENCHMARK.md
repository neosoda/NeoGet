# NeoGet — benchmark technique Kudu (audit complet)

Date : 2026-12-24.

| Référence | Valeur |
|---|---|
| NeoGet (base de l'audit) | `b401aa4` (main, v2.3.5) |
| Kudu audité | [adventdevinc/kudu](https://github.com/adventdevinc/kudu) — commit `29f2d67` (v3.17.0), licence **MIT** © 2026 Advent Development Inc |
| Clone d'audit | répertoire temporaire hors du dépôt NeoGet, lecture seule, aucun fichier modifié |

## 1. Méthode et périmètre

Audit du code applicatif Kudu par recherches structurées et lectures ciblées : architecture, IPC et
frontières de sécurité, services Windows, moteurs de nettoyage, catalogue de règles JSON,
protections contre les suppressions dangereuses, privilèges, sauvegardes/restauration,
désinstallation et résidus, analyse du stockage, optimisations et diagnostics, processus/services/
démarrage, interface, tests, packaging et distribution. Les assets, bundles, dépendances et
lockfiles n'ont pas été chargés.

Kudu est une application **Electron** (Node/TypeScript + React, ~2,3 Mo de TS, 224 canaux IPC,
40 pages, 229 fichiers de test). NeoGet est **Tauri 2 / Rust / React** : aucune transposition
mécanique n'est possible ni souhaitable. **Aucun code Kudu n'a été copié** : les enseignements
sont réimplémentés nativement en Rust.

Limite assumée : les modules Kudu les plus volumineux (nettoyeur de registre, scanner malware,
software-updater, privacy-shield, agent cloud) ont été parcourus par balayage d'exports et de
handlers, pas ligne à ligne. L'audit est statique : aucun nettoyeur Kudu n'a été exécuté.

## 2. Matrice comparative

| Domaine | Kudu (v3.17.0) | NeoGet avant | NeoGet après cette branche |
|---|---|---|---|
| Catalogue de règles | 8 fichiers JSON/plateforme, schéma draft-07 validé en CI, règles embarquées au build | 7 zones codées en dur dans un script PowerShell | `src-tauri/resources/cleanup-rules.json` embarqué (`include_str!`), 26 règles, schéma validé au chargement, tests de validation |
| Résolution des chemins | Variables `${VAR}` + `childSubdir` / `recursiveMatch` / `fileMatch` | Variables d'environnement en dur dans le script | Bases autorisées explicites + sous-chemins validés + segments `*` résolus sans suivre de jonction |
| Suppression | `safeDelete` + garde-fous G1–G30, pool parallèle borné | `Remove-Item -Recurse -Force` avec `-ErrorAction SilentlyContinue` | Moteur Rust : validation par chemin, revalidation avant suppression, aucun reparse point suivi, fichiers verrouillés comptabilisés |
| Erreurs | Codes de raison normalisés, reçus, journal optionnel | Erreurs masquées, aucun bilan | Reçu journalisé : estimé / supprimé / ignoré / erreurs, par règle |
| Exclusions | Préfixe + extension, exclusion transitive fail-closed, alias résolus | Aucune | Motifs utilisateur validés (chemin ou nom), appliqués en plus des exclusions de règle |
| Maintenance native | DISM **sans** `/ResetBase`, Delivery Optimization, pruneurs d'outils | Aucune | 3 actions natives à identifiant fixe (corbeille, Delivery Optimization, DISM sans ResetBase), jamais sélectionnées par défaut |
| Privilèges | Exécutable manifesté `requireAdministrator` (toute l'UI élevée) | Élévation à la demande, mais nettoyage admin non vérifié | Élévation à la demande conservée ; règles admin refusées côté backend si non élevé |
| Sauvegarde/restauration | Journal de récupération chiffré (DPAPI), backup registre scellé SHA-256, point de restauration | Aucune : les tweaks écrivaient des valeurs « par défaut » | Sauvegarde systématique avant écriture (registre, clé, commande), empreinte SHA-256, restauration individuelle et groupée, point de restauration à la demande |
| Analyse du stockage | Arbre de tailles, gros fichiers, doublons (taille puis SHA-256), historique, treemap | Absente | Volumes, occupation récursive, gros fichiers, types, doublons (taille puis SHA-256 complet ou partiel), annulation |
| Démarrage / services | `StartupApproved`, base de connaissances services, journal de récupération | Gestionnaires démarrage/tâches sans état précédent | Inchangés dans cette branche (voir §6) |
| Interface | 40 pages, confirmations systématiques, receipts | 7 onglets, données de démonstration hors Tauri | 11 espaces groupés, tableau de bord réel, plus aucune donnée simulée |
| Tests | 229 fichiers Vitest, tests de sécurité de suppression | 2 tests JS, quelques tests Rust | 86 tests Rust dont sécurité des chemins, jonctions, exclusions, annulation, SHA-256, registre, catalogue |

## 3. Bonnes pratiques transférées (et où elles sont implémentées)

| Pratique Kudu | Implémentation NeoGet |
|---|---|
| Ne jamais suivre un lien dans une opération récursive | `cleanup::safety::is_reparse_point` + test `junction_targets_are_never_deleted` |
| Rejeter racine de volume, UNC, namespaces périphériques | `cleanup::safety::validate_local_path` + tests |
| Revalider la cible entre analyse et suppression | `safety::revalidate_file_target` + re-canonicalisation du dossier parent à chaque descente |
| Distinguer estimation et suppression réelle | `WalkStats.seen_*` vs `handled_*`, reçu `CleanupReceipt` |
| Fichiers verrouillés : ne pas masquer | Suppression refusée comptabilisée en erreur, attribut lecture seule levé puis nouvel essai |
| Récence (fichiers récents préservés) | `min_age_days` par règle |
| Actions natives à identifiant fixe, jamais de commande fournie par une règle | `engine::native_action_script` (liste blanche de 3 actions) |
| DISM sans `/ResetBase` | Test `component_store_script_never_uses_resetbase` |
| Reçus sans fuite de chemins privés dans l'index | Les reçus sont stockés localement dans `%LOCALAPPDATA%\NeoGet\history` |
| Intégrité des sauvegardes | Empreinte SHA-256 vérifiée avant restauration (`journal::BackupEntry::verify`) |
| Ne jamais supprimer la dernière copie d'un doublon | Le premier exemplaire d'un groupe est marqué « Conserver » dans l'interface |

## 4. Défauts de Kudu non reproduits

| Défaut constaté | Décision NeoGet |
|---|---|
| Toute l'application tourne élevée (`requireAdministrator`), avec repli `--no-sandbox` persistant | L'interface reste non élevée ; l'élévation est demandée par opération |
| Aucune liste noire codée en dur de répertoires système : un bug de règle pointant `C:\Windows` passerait | Racines protégées, sous-arbres interdits (System32, WinSxS, Boot, Recovery) et profils d'autres utilisateurs refusés |
| Clé API cloud renvoyée au renderer et stockée en clair | Aucun compte, aucun cloud, aucune télémétrie |
| Suppressions du nettoyeur non restaurables, présentées sans avertissement explicite | Le bilan indique clairement que les fichiers supprimés ne sont pas restaurables |
| Sauvegarde registre non scellée = non restaurable en mode non-admin | La sauvegarde est locale et vérifiée par empreinte, sans dépendance à un sceau HKLM |
| Tâche planifiée `HighestAvailable` créée au logon (escalade silencieuse) | Non reproduite |
| Règles YARA téléchargées du cloud, agent cloud avec capacités distantes | Hors périmètre : aucune règle ni commande externe n'est exécutée |

## 5. Licence et attributions

- Kudu est sous **licence MIT** (© 2026 Advent Development Inc). Aucune obligation d'attribution
  ne s'applique à une inspiration fonctionnelle, et **aucun fichier source Kudu n'a été copié**.
- Le catalogue de règles NeoGet est une **adaptation native** : chemins, identifiants et libellés
  ont été réécrits pour Windows 10/11 et validés par nos propres tests.
- Le détail des obligations et des dépendances figure dans [`LICENSING.md`](../../LICENSING.md).

## 6. Écarts restants (assumés)

- Fermeture gracieuse des applications qui verrouillent des fichiers : non implémentée (les règles
  concernées sont simplement ignorées quand le processus tourne).
- Enrichissement du gestionnaire de démarrage au-delà de l'éditeur de commande : la cible absente,
  l'éditeur signataire et l'état restaurable sont couverts, mais pas la modification de la
  commande de démarrage elle-même.
- Comparaison de snapshots du stockage : implémentée (instantanés locaux par dossier, évolution
  entre deux relevés), mais sans projection ni alerte sur seuil de diskette.
- System Doctor : la santé des disques, la protection en temps réel, le service Windows Update,
  l'espace disque et le redémarrage en attente sont couverts ; les capteurs SMART détaillés
  (température, secteurs défectueux), les redémarrages anticipés et l'historique réseau ne le
  sont pas.

## 7. Résultats de la seconde passe (services, démarrage, System Doctor)

| Domaine | Kudu | NeoGet après la seconde passe |
|---|---|---|
| Services | Base de connaissances de sécurité (services critiques interdits), édition du type de démarrage, points de restauration système | Liste complète des services (CIM), édition du type de démarrage (auto / manuel), démarrage et arrêt, liste de services critiques explicitement protégés, sauvegarde du type de démarrage précédent restaurable depuis l'historique. La désactivation complète est refusée |
| Démarrage | `StartupApproved` + alias + état précédent | Idem, enrichi : chemin de la cible, existence de la cible, éditeur signataire, état de signature, marqueur « entrée invalide », et sauvegarde de la valeur binaire `StartupApproved` avant toute écriture |
| System Doctor | Surveillance continue, score, actions recommandées, correctifs en un clic | Contrôles de santé en lecture seule avec sévérité (nominal / vigilance / critique), recommandation et action corrective associée (DISM + SFC, `chkdsk /scan`, réactivation de Defender), toutes sous droits administrateur |
