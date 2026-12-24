# Changelog — NeoGet

Tous les changements importants de ce projet sont documentés dans ce fichier.

Le format suit [Keep a Changelog](https://keepachangelog.com/en/1.0.0/) et le versioning suit [Semantic Versioning](https://semver.org/).

## [3.0.0] — 2026-12-24

NeoGet devient une suite de gestion, de diagnostic et de maintenance Windows, et reprend les fonctions de NeoTech Toolkit.

### Ajouté
- **15 collecteurs en lecture seule** partagés par l'interface, les rapports et la ligne de commande : système, matériel, stockage, pilotes, réseau, connexions, sécurité, mises à jour, performances, alimentation, services, démarrage, tâches, événements, logiciels.
- **Constats** avec cinq états distincts : critique, à corriger, inconnu, non applicable, conforme.
- **Rapports** HTML autonome, JSON et TXT, avec sélection des catégories et mode anonymisé.
- **Ligne de commande** : `audit`, `repairs`, `repair`, codes de sortie pour les RMM.
- **13 réparations** avec sortie en direct et progression annoncée par l'outil, interruptibles quand elles ne modifient rien.
- **Tests réseau** : ping, traceroute, résolution DNS, port TCP.
- **Outils Windows** : accès aux consoles réellement présentes sur l'édition installée.
- **Interface en français et en anglais**, selon la langue de Windows ou au choix.
- Installation de WinGet proposée lorsqu'il est absent.

### Modifié
- Navigation en dix sections, avec onglets. Pages chargées à la demande.
- System Doctor est remplacé par le tableau de bord et la section Réparation.
- `commands.rs` est découpé en `winget`, `toolkit`, `system` et `exec`.
- Le démarrage couvre aussi les entrées 32 bits (`WOW6432Node`).

### Corrigé
- Un service désactivé était affiché « Manuel ».
- Les textes de remplissage du firmware (« None », « Default string ») et les vitesses nulles ne sont plus présentés comme des valeurs.
- L'application affiche une véritable icône à la place d'un carré bleu.
- Les refus d'accès renvoyés par le service CIM sont reconnus comme tels, dans toutes les langues.
- Les échecs de DISM (fichiers source introuvables) et de la réinitialisation TCP/IP (entrée protégée par Windows) sont expliqués.
- Le diagnostic affichait 16 Go de RAM et 250 Go de disque quand la lecture échouait.
- La progression des installations WinGet était estimée par une minuterie.
- Activer ou désactiver une entrée de démarrage effaçait l'état enregistré des autres entrées.
- Les entrées de démarrage dont le chemin contient des espaces ou des variables étaient déclarées invalides.
- L'analyse du stockage refusait la racine d'un volume, sa cible par défaut.
- Le service Windows Update, arrêté au repos, était signalé comme une anomalie.
- La page Paramètres affichait une version et une licence erronées, et un dossier d'installation sans effet.
- Le Starter Pack affichait « WinGet OK » sans vérification.

### Sécurité
- Les apostrophes typographiques, que PowerShell traite comme des délimiteurs, sont désormais échappées.
- Le paquet WinGet téléchargé n'est installé que si sa signature Microsoft est valide.
- À l'échéance d'un délai, tout l'arbre de processus est arrêté.
- Politique de contenu et permissions Tauri réduites au nécessaire ; polices distantes retirées.
- Les secrets passés en argument d'une commande sont masqués dans tous les rapports.

---

## [2.4.0] — 2026-12-24

### 🧹 Centre de nettoyage sécurisé (nouveau)
- **Moteur Rust natif** remplaçant le nettoyage PowerShell récursif (`Remove-Item -Recurse -Force` avec erreurs masquées).
- **Catalogue déclaratif embarqué** (`src-tauri/resources/cleanup-rules.json`) : 26 règles, bases de chemins autorisées, motifs d'inclusion/exclusion, ancienneté minimale, niveau de risque, prérequis de privilèges et d'application fermée. Schéma validé au chargement, tests de validation inclus.
- **Garde-fous** : identifiants de règles stricts (aucun chemin fourni par le frontend), rejet des racines de volume, chemins réseau, namespaces périphériques, flux alternatifs et traversées ; racines système et profils d'autres utilisateurs protégés ; points de jonction et liens jamais suivis ni supprimés ; revalidation de chaque cible avant suppression.
- **Bilan réel** : distinction volume estimé / fichiers supprimés / éléments ignorés / erreurs, par règle, journalisé dans `%LOCALAPPDATA%\NeoGet\history`.
- **Maintenance native** : corbeille, Delivery Optimization et DISM `StartComponentCleanup` **sans** `/ResetBase`, jamais présélectionnées.
- **Exclusions utilisateur** configurables, validées, ne pouvant que réduire le périmètre.
- **Annulation** et délais bornés.

### 💾 Analyse du stockage (nouveau)
- Inventaire des volumes, occupation récursive par dossier, gros fichiers, répartition par type, doublons (taille puis empreinte SHA-256 complète ou partielle).
- Analyses en lecture seule, annulables, bornées en temps et en nombre d'entrées, sans suivre les points de jonction.
- Suppression de fichiers sélectionnés via les mêmes garde-fous, avec reçu journalisé.
- **Historique d'occupation** : instantanés locaux par dossier (50 maximum), avec évolution comparée entre deux relevés.

### ↩️ Sauvegarde et restauration (nouveau)
- Toute optimisation capture l'état réel précédent (valeurs de registre, présence de clé, commande) dans une sauvegarde vérifiée par empreinte SHA-256.
- Restauration individuelle et groupée, détection des sauvegardes altérées, création facultative d'un point de restauration Windows.
- Les optimisations sont désormais appliquées nativement via `reg.exe` (arguments directs, sans shell) au lieu de scripts PowerShell.

### 🖥️ Interface
- Navigation reorganisée en espaces groupés : tableau de bord, logiciels, mises à jour, nettoyage, stockage, optimisation, System Doctor, historique, paramètres.
- Tableau de bord alimenté par des données réelles (volumes, ressources, opérations, dernière activité).
- Suppression des données de démonstration hors runtime Tauri : plus aucune fonctionnalité simulée.

### ⚙️ Services Windows (nouveau)
- Liste complète des services (CIM) avec état, type de démarrage, compte de service et chemin du binaire.
- Édition du type de démarrage (automatique / manuel), démarrage et arrêt, pour les services non critiques.
- Liste explicite de services critiques protégés : toute modification les concernant est refusée côté backend, et la désactivation complète est interdite.
- Sauvegarde du type de démarrage précédent, restaurable depuis l'espace Historique.

### 🚀 Démarrage enrichi
- Chemin de la cible, existence du binaire, éditeur signataire et état de signature pour chaque entrée de démarrage ; marqueur « entrée invalide » quand la cible a disparu.
- La valeur `StartupApproved` précédente est sauvegardée avant écriture : la modification est réversible.

### 🩺 System Doctor enrichi
- Contrôles de santé en lecture seule avec sévérité (nominal / vigilance / critique), détail et recommandation : redémarrage en attente, santé des disques, protection en temps réel de Defender, service Windows Update, espace disque.
- Actions correctives explicites sous droits administrateur : réparation DISM + SFC, analyse du disque (`chkdsk /scan`), réactivation de la protection en temps réel.

### 🔐 Sécurité
- Règles nécessitant des privilèges refusées côté backend pour un utilisateur non élevé.
- Suppression des constantes et commandes de nettoyage PowerShell héritées.
- Audit comparatif Kudu documenté dans `docs/audit/KUDU_BENCHMARK.md`, attributions dans `LICENSING.md`.

### 📦 Packaging
- Le pipeline de release s'arrête désormais si l'installateur NSIS est introuvable, au lieu de copier le binaire portable sous le nom de l'installateur (artefact mal étiqueté, empreintes trompeuses).

---

## [2.3.5] — 2026-10-25

### ♻️ Maintenance des dépendances
- **Vite 5 → 8** : migration complète (Rolldown, Oxc, Lightning CSS), `@vitejs/plugin-react` 4 → 6 (suppression de Babel), TypeScript 5.9 → 7.0, React 19.3.
- **Tailwind CSS 3 → 4** : `@tailwindcss/vite` remplace la chaîne PostCSS, `postcss` et `autoprefixer` supprimés. Rendu visuel préservé utilitaire par utilitaire (échelle `shadow-*`/`blur-*`, couleur de bordure par défaut, animations du design system).
- **Compatibilité visuelle Tailwind 4** : les modificateurs d'opacité (`bg-accent/10`, `bg-error/10`…) sont de nouveau générés, et les 60 teintes de la palette par défaut utilisées par l'application sont épinglées sur leurs valeurs v3 (v4 redéfinit sa palette, rendue en `lab()` par WebView2).
- **Corrections révélées** : les dégradés Tailwind définis dans `software.json` n'étaient jamais générés en CSS (globs `content` trop étroits) — ils le sont désormais. `tsc -b` masquait `vite.config.ts` avec un `vite.config.js` compilé à la racine.
- **Reproductibilité** : `src-tauri/Cargo.lock` est versionné et la CI construit en `--locked`.
- **Sécurité** : `npm audit` passe de 1 vulnérabilité modérée à **0**. Audit Rust ajouté en CI (`rustsec/audit-check`), avec les deux exceptions justifiées (dépendance Linux non corrigible, crate non maintenu).
- **CI** : Node 24, `npm audit`, `npm test`, `cargo fmt`/`clippy`/`test` en mode verrouillé.
- **Portabilité** : plus aucun chemin absolu codé en dur dans les scripts de build et de release.
- Détail complet : [docs/DEPENDENCY_MAINTENANCE.md](DEPENDENCY_MAINTENANCE.md).

---

## [2.3.4] — 2026-10-25

### 🐛 Corrections WinGet
- **Mise à jour sans `--force`** : le forçage n'est plus appliqué par défaut lors d'un `upgrade`, ce qui évite les réinstallations inutiles et les échecs sur les paquets déjà à jour.
- **Timeouts réseau explicites** : délais de 60 s pour les appels de métadonnées et 300 s pour les téléchargements GitHub, avec validation des assets attendus et propagation des codes de sortie réels.
- **Classification des échecs affinée** : distinction précise des erreurs de certificat, des paquets MSIX et des annulations utilisateur, sans faux positifs.
- **Validation des identifiants assouplie** : les caractères réellement présents dans les identifiants WinGet (dont `+`) sont acceptés, sans relâcher les contrôles de sécurité.

### 🔧 Fiabilisation opérationnelle
- **File d'opérations** : exécution séquentielle consolidée avec déduplication stricte des demandes.
- **Réconciliation d'état** : le frontend resynchronise l'état de la file après reconnexion ou rafraîchissement.

### 🩹 Gestion des erreurs
- **Démarrage Tauri** : suppression des paniques au lancement, y compris en cas de ressource indisponible.
- **Messages d'erreur exploitables** : le code de sortie du processus est remonté avec le message, et les erreurs sont propagées clairement jusqu'à l'interface.

### 🔒 Sécurité
- **Tests d'injection PowerShell** : ajout de cas couvrant les tentatives d'injection sur les identifiants et arguments.
- **Échappement vérifié** : couverture automatisée de l'échappement des valeurs injectées dans les scripts.

### 🧪 Tests & CI
- **CI complète** : `cargo fmt --check`, `cargo clippy -D warnings`, les tests Rust et les tests Node s'exécutent dans GitHub Actions.
- **Couverture** : 22 tests Rust (dont 21 exécutés) et la suite de tests Node.

---

## [2.3.3] — 2026-10-18

### 🐛 Correctifs & Améliorations
- **Résolution intégrale de l'encodage du menu "Sources"** : Élimination définitive de l'ensemble des caractères corrompus (mojibake UTF-8) dans `SettingsView.tsx`, garantissant un affichage textuel impeccable de l'ensemble des libellés, explications et profils de maintenance des sources WinGet.
- **Harmonisation Anti-Slop globale** :
  - Remplacement des cartes d'aperçu placeholders du *Toolkit Windows* par des indicateurs dynamiques contextuels (taux d'application des tweaks, volume total des nettoyages, statut de la vue active).
  - Anonymisation propre du label système dans le shell de l'application (`Poste local`).
  - Assainissement du fichier `README.md` et des scripts d'automatisation pour supprimer les textes mal encodés et les tournures marketing superflues.
- **Fiabilisation des tests asynchrones & CI** :
  - Élimination de la condition de course sur `rapid_duplicate_requests_execute_once_and_recover_after_error` via `tokio::sync::Notify` garantissant un passage déterministe à 100 % sous forte charge.
  - Mise à niveau du workflow GitHub Actions vers Node.js 22 LTS.

---

## [2.3.2] — 2026-10-18

### 🐛 Correctifs & Stabilité
- **Résolution définitive du crash au lancement de "Tout mettre à jour" (`missing Tokio 1.x runtime reactor`)** :
  - **Conversion des commandes IPC Tauri en fonctions asynchrones (`async fn`)** : `queue_upgrade_batch`, `queue_install_batch`, `queue_upgrade`, `queue_install`, et `queue_uninstall` s'exécutent désormais directement dans le contexte du réacteur asynchrone Tauri/Tokio au lieu des threads de travail synchrones du pool de commandes.
  - **Remplacement de `tokio::spawn` par `tauri::async_runtime::spawn`** : Garantit la compatibilité du cycle de vie des tâches asynchrones, quel que soit le contexte d'appel ou de déclenchement.
  - **Gestion résiliente des exceptions asynchrones** : La tâche d'exécution intercepte désormais les paniques éventuelles sans interrompre la file d'attente globale séquentielle.

---

## [2.3.1] — 2026-10-17

### 🐛 Correctifs & Stabilité
- **Résolution du crash BEX64 / Fast Fail (0xc0000409) sur "Tout mettre à jour"** :
  - **Détachement propre de `stdin`** : Configuration explicite de `cmd.stdin(Stdio::null())` pour tous les sous-processus WinGet lancés sous `CREATE_NO_WINDOW`, évitant les avortements brutaux du CRT (`ucrtbase`) liés à des descripteurs de console inexistants ou invalides.
  - **Suppression de la cible WebView orpheline** : Élimination du canal de journalisation direct vers le Webview dans `tauri-plugin-log` pour préserver le pont IPC asynchrone lors des rafales d'événements.
  - **Capture globale des paniques** : Ajout d'un hook `std::panic::set_hook` écrivant automatiquement les erreurs critiques avec horodatage dans `%LOCALAPPDATA%\NeoGet\logs\NeoGet.log`.
  - **Profil Release durci** : Configuration de `panic = "unwind"` et `debug = 1` pour permettre un débobinage ordonné et un diagnostic immédiat en cas d'anomalie.

---

## [2.3.0] — 2026-10-17

### ✨ Nouveautés
- **Toolkit Windows Étendu (19 optimisations)** :
  - **Explorateur** : Ouvrir sur Ce PC (`launch_to_this_pc`), Historique du presse-papiers Win+V (`clipboard_history`).
  - **Interface** : Alignement barre des tâches à gauche (`taskbar_left_align`), Bouton Fin de tâche au clic droit (`taskbar_end_task`).
  - **Apparence** : Mode sombre natif Windows et applications (`dark_mode`).
  - **Gaming** : Désactivation de la précision du pointeur pour mouvement 1:1 (`disable_mouse_acceleration`).
  - **Confidentialité** : Désactivation des suggestions web Bing dans la recherche Démarrer (`disable_bing_search`).
  - **Performance** : Accélération d'affichage des menus et suppression des délais Explorer (`speed_up_menus`).
  - **Système** : Activation automatique du pavé numérique au démarrage (`numlock_on_boot`).
- **Nettoyage CrashDumps** : Nouvelle cible de nettoyage pour les fichiers de vidage mémoire locaux des applications plantées (`%LOCALAPPDATA%\CrashDumps`).
- **Sécurité et Contrôle d'Intégrité** : Whitelists strictes Rust pour les identifiants d'optimisation et de nettoyage.
- **Sécurisation Export JSON** : Encodage hexadécimal UTF-8 avant injection dans les dialogues PowerShell.
- **Portabilité du Pipeline** : Résolution dynamique de `%USERPROFILE%` / `$env:USERPROFILE` dans les scripts de build et de release.
- **Intégration Sentinel SDD** : Spécification complète et traçabilité des critères d'acceptation, des tâches et des preuves de vérification.

---

## [2.2.0] — 2026-08-09

### ✨ Nouveautés
- **Installateur Windows Officiel NSIS** : Génération automatique de l'installateur autonome `NeoGet-Setup-2.2.0-x64.exe` avec intégration dans le menu Démarrer Windows, raccourcis et désinstallateur propre.
- **Pipeline de Release One-Click (`build-release.ps1`)** : Script PowerShell fail-fast automatisant les vérifications, tests, builds, génération d'installateur et hachage SHA-256 (`SHA256SUMS.txt`).
- **Gestion des Logs & Rotation** : Migration du dossier de logs vers `%LOCALAPPDATA%\NeoGet\logs\NeoGet.log` avec rotation automatique (> 5 Mo -> `.1`).
- **Écran À Propos** : Section dédiée dans l'interface affichant dynamiquement la version 2.2.0, l'éditeur et la licence MIT.

---

## [2.1.0] — 2026-05-30

### ✨ Nouveautés
- **WinGet non bloquant** : upgrade global via `winget upgrade --all` depuis l'interface.
- **Arguments intelligents** : gestion UI des options `--include-unknown` et `--force`, plus mode `silent`/`interactive`.
- **Sources WinGet** : actions dédiées `source update`, `source reset --force`, suppression `msstore`, restauration des sources.
- **Maintenance guidée** : profils rapides (`fast-upgrade`, `repair-sources`, `full-maintenance`).
- **Ops système WinGet** : nettoyage du cache DiagOutputDir et accès direct à Delivery Optimization.

### 🔧 Changements
- Les commandes install/upgrade/uninstall utilisent maintenant les options runtime cohérentes avec le mode d’exécution utilisateur.
- Le flux "Tout mettre à jour" remplace la boucle applicative par un appel `winget` global plus rapide.

---

## [2.0.0] — 2026-04-06

### ✨ Nouveautés (Réécriture Majeure)

#### Architecture Moderne (Tauri 2.0 + React 19)
- **Frontend** : Migration complète vers React 19 avec TypeScript.
- **Backend** : Remplacement du moteur Go par un backend Rust ultra-léger via Tauri 2.0.
- **Design** : Nouveau design system basé sur Tailwind CSS avec support natif du Mode Sombre.
- **Animations** : Intégration de Framer Motion pour des transitions fluides et un feedback utilisateur interactif.

#### Système d'Installation Batch
- **Parallélisme sécurisé** : Orchestration des installations via les tâches asynchrones de Rust (Tokio).
- **Suivi en temps réel** : Système d'événements IPC pour remonter la progression détaillée vers l'interface.
- **Robustesse** : Ajout de délais de synchronisation pour garantir la réception des événements sur le frontend.

#### Fonctionnalités WinGet
- **Recherche Globale** : Possibilité de rechercher et d'ajouter n'importe quel logiciel du dépôt WinGet officiel.
- **Auto-Installation WinGet** : Script Rust/PowerShell intégré pour installer WinGet s'il est manquant.
- **Permissions granulaires** : Utilisation du système de `capabilities` de Tauri 2.0 pour une sécurité accrue.

### 🔧 Changements
- **Suppression du Go** : Le dossier `legacy/` (anciennement cœur de l'app) a été supprimé au profit d'une implémentation 100% Rust/JS.
- **Poids de l'exécutable** : Réduction drastique de la taille finale (~6MB).
- **Performance** : Démarrage quasi instantané et consommation mémoire optimisée.

### 🐛 Bug Fixes
- **Correction du blocage "Préparation"** : Résolution du problème d'événements IPC bloqués par l'absence de permissions Tauri 2.0.
- **Race conditions** : Élimination des conflits d'accès lors des installations multiples grâce au modèle d'ownership de Rust.

---

## [1.0.0] — 2026-04-06

### ✨ Nouveautés
- **Architecture modulaire** (4 managers en Go).
- **Tests unitaires** (17 tests, ~85% couverture).
- **Thread-safety** : Utilisation de Mutexes pour protéger l'état de WinGet.
- **Timeouts** : Prévention des blocages lors des appels système.

---

## [0.1.0] — Initial (OpenNinite)

### ✨ Initiales
- Interface Fyne (Go) basique.
- Installation séquentielle via WinGet.
- Catalogue de 50+ logiciels.

---

## Roadmap v2.x

- [ ] **Historique local** : Journal des installations passées.
- [ ] **Auto-updater** : Mise à jour automatique de NeoGet via Tauri.
- [ ] **Import/Export** : Sauvegarde des listes de logiciels favoris.
- [ ] **Internationalisation** : Support multi-langues (FR/EN).
