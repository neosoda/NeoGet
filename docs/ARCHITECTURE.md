# Architecture de NeoGet 3.0

## Vue d'ensemble

NeoGet est basé sur **Tauri 2.0**, alliant la puissance de **Rust** pour le backend et la flexibilité de **React 19** pour le frontend, sans aucune télémétrie ni dépendance cloud.

---

## Composants du Système

### 1. Frontend (React 19 + TypeScript)
- **Framework** : React 19 pour une gestion d'état réactive et performante.
- **Styling** : Tailwind CSS pour un design moderne, cohérent et responsive.
- **Animations** : Framer Motion pour des transitions fluides et un feedback utilisateur riche.
- **Communication** : Utilise `@tauri-apps/api` pour invoquer des commandes Rust (IPC) et écouter les événements d'opérations (`operation-changed`).
- **Réconciliation d'état** : [`src/operationState.ts`](../src/operationState.ts) garantit qu'un événement tardif `queued` ou `running` n'écrase jamais une opération déjà terminée (`success` ou `failed`).

### 2. Backend (Tauri 2.0 + Rust)
- **Runtime** : Rust avec le framework Tauri pour un exécutable léger (~6 Mo) et sécurisé.
- **Orchestration & File d'opérations (`OperationManager`)** : [`src-tauri/src/operations.rs`](../src-tauri/src/operations.rs) centralise les opérations WinGet (`install`, `upgrade`, `uninstall`), les déduplique par `(kind, package_id)` et les exécute séquentiellement via un sémaphore (`Semaphore::new(1)`).
- **Journalisation & Rotation** : [`src-tauri/src/lib.rs`](../src-tauri/src/lib.rs) initialise `tauri-plugin-log` vers `%LOCALAPPDATA%\NeoGet\logs\NeoGet.log` avec rotation automatique au-delà de 5 Mo (`NeoGet.log.1`).
- **Permissions** : Utilise le système de `capabilities` de Tauri 2.0 (`src-tauri/capabilities/default.json`), limitées à l'écoute des événements NeoGet.

### 3. Moteur Système (WinGet & Toolkit Windows)
- **Exécution WinGet** : Utilise `tokio::process::Command` pour lancer `winget` en arrière-plan (`CREATE_NO_WINDOW`) avec acceptation des licences (`--accept-package-agreements`, `--accept-source-agreements`) et support des modes `silent` et `interactive`.
- **Toolkit Windows** : [`src-tauri/src/toolkit.rs`](../src-tauri/src/toolkit.rs) expose la gestion des paquets AppX, du démarrage et des tâches planifiées.

### 4. Centre de nettoyage (v2.4.0)
- **Catalogue** : [`src-tauri/resources/cleanup-rules.json`](../src-tauri/resources/cleanup-rules.json) est embarqué dans le binaire (`include_str!`) et validé au chargement ([`cleanup/rules.rs`](../src-tauri/src/cleanup/rules.rs)). Aucune règle ne provient du frontend.
- **Garde-fous** : [`cleanup/safety.rs`](../src-tauri/src/cleanup/safety.rs) centralise les décisions de sécurité (chemins locaux uniquement, racines protégées, reparse points, flux alternatifs, revalidation avant suppression).
- **Moteur** : [`cleanup/engine.rs`](../src-tauri/src/cleanup/engine.rs) implémente l'analyse non destructive, la suppression contrôlée, l'annulation, les délais bornés et le bilan réel (estimé / supprimé / ignoré / erreurs).
- **Actions natives** : corbeille, Delivery Optimization et DISM `StartComponentCleanup` sans `/ResetBase`, déclenchées par identifiant fixe.

### 5. Stockage, sauvegarde et réversibilité (v2.4.0)
- **Stockage** : [`storage.rs`](../src-tauri/src/storage.rs) — volumes, occupation récursive, gros fichiers, types, doublons (taille puis SHA-256), analyses annulables et bornées.
- **Registre natif** : [`registry.rs`](../src-tauri/src/registry.rs) — lecture/écriture via `reg.exe` avec arguments directs, sans shell.
- **Optimisations déclaratives** : [`tweaks.rs`](../src-tauri/src/tweaks.rs) — catalogue typé, capture de l'état précédent, écriture, relecture de confirmation.
- **Journal** : [`journal.rs`](../src-tauri/src/journal.rs) — reçus de nettoyage et sauvegardes système dans `%LOCALAPPDATA%\NeoGet`, avec empreinte SHA-256 vérifiée avant restauration.
- **Empreintes** : [`util/sha256.rs`](../src-tauri/src/util/sha256.rs) — implémentation FIPS 180-4 sans dépendance, testée sur vecteurs officiels.

### 6. Services et démarrage
- **Services** : [`services.rs`](../src-tauri/src/services.rs) — inventaire CIM, type de démarrage via `sc.exe`, services critiques protégés, sauvegarde de l'état précédent.
- **Apps, démarrage, tâches** : [`toolkit.rs`](../src-tauri/src/toolkit.rs) — l'état `StartupApproved` est écrit valeur par valeur via le registre.

### 7. Diagnostic, réparation et rapports (v3.0.0)

```text
scripts/*.ps1 ──> collect ──> Section ──> findings ──> Finding ──> report ──> HTML / JSON / TXT
 (lecture seule)     │                       │                       │
                     └────────── interface ──┴───────── CLI ─────────┘
```

| Module | Rôle |
|---|---|
| [`exec.rs`](../src-tauri/src/exec.rs) | Seul point de lancement de PowerShell et des outils suivis : délais, arrêt de l'arbre de processus, annulation, décodage UTF-16, UTF-8 et OEM |
| [`collect/`](../src-tauri/src/collect) | 15 collecteurs en lecture seule, cache par catégorie, trois collectes simultanées au plus |
| [`findings.rs`](../src-tauri/src/findings.rs) | Règles pures : sections en entrée, constats en sortie |
| [`report/`](../src-tauri/src/report) | Assemblage, masquage des secrets, anonymisation, rendu |
| [`repair.rs`](../src-tauri/src/repair.rs) | Catalogue fixe de réparations, exécution suivie |
| [`nettools.rs`](../src-tauri/src/nettools.rs) | Ping, traceroute, DNS, port TCP, mode d'alimentation |
| [`cli.rs`](../src-tauri/src/cli.rs) | Analyse des arguments ; aucune logique propre |
| [`i18n.rs`](../src-tauri/src/i18n.rs) | Catalogues partagés avec l'interface |

**Contrat d'une section.** Un champ `null` n'est pas renseigné. Une liste vide signifie « rien à signaler ». Quand la lecture d'une liste échoue, elle devient `null` et `issues` porte la cause.

**Convention de nommage.** Le suffixe d'un champ fixe sa mise en forme, à l'identique en Rust et en TypeScript : `_bytes`, `_percent`, `_celsius`, `_secs`, `_at`, etc. Les valeurs codées sont en minuscules et traduites par `labels.json`.

**Ajouter une donnée.** Émettre le champ dans le script, ajouter son libellé dans `src/i18n/labels.json`, puis sa traduction dans `en.json`. Les tests signalent tout oubli.

### 8. Internationalisation
Le français est la langue source : le texte lui-même sert de clé. `src/i18n/en.json` contient l'anglais, utilisé pour toute langue système autre que le français. `npm test` échoue si une traduction manque. La sortie des outils Windows n'est pas traduite.

---

## Flux de données : File d'Opérations (`OperationManager`)

1. **Frontend** : L'utilisateur lance une action unitaire ou par lot via [`useInstallation.ts`](../src/hooks/useInstallation.ts).
2. **Invoke** : Le frontend appelle `queue_install`, `queue_install_batch`, `queue_upgrade`, `queue_upgrade_batch` ou `queue_uninstall`.
3. **Admission & Déduplication** :
   - `OperationManager::enqueue` vérifie la validité du paquet et rattache toute requête dupliquée en cours au `OperationRecord` existant.
   - Crée un enregistrement `queued` horodaté et émet immédiatement `operation-changed`.
4. **Exécution Séquentielle** :
   - Chaque tâche attend la fin de la précédente et acquiert le permis exclusif du sémaphore.
   - Passe à l'état `running`, exécute la commande `winget`, puis passe à `success` ou `failed` en émettant `operation-changed`.
5. **UI Update** : Le frontend combine l'écoute temps réel (`listen('operation-changed')`) et un rafraîchissement périodique (`list_operations`) tant qu'une opération est active.

---

## Sécurité et Robustesse

- **ACL (Access Control Lists)** : Le dossier `src-tauri/capabilities` définit précisément quelles commandes et quels événements sont autorisés.
- **Exclusion Mutuelle** : Les opérations du Toolkit Windows utilisent `OperationManager::try_exclusive()` pour éviter les exécutions système concurrentes.
- **Gestion des Fenêtres** : Utilise le flag Windows `CREATE_NO_WINDOW` (`0x08000000`) pour masquer les consoles enfants.
- **Privilèges** : Détection des erreurs de privilèges (`0x80070005` / `Access is denied`) et verrouillage explicite des actions nécessitant le mode Administrateur.

---

## Structure du code source

```text
src/
  ├── App.tsx                  # Coquille et pages chargées à la demande
  ├── navigation.ts            # Sections et onglets
  ├── components/ui/           # Tableau, fiches, constats, états vides
  ├── components/InventoryView.tsx  # Pages d'inventaire décrites par configuration
  ├── hooks/                   # Collecte, installation, thème
  └── i18n/                    # Traductions et libellés partagés avec Rust

src-tauri/src/
  ├── lib.rs, cli.rs           # Entrées interface et ligne de commande
  ├── exec.rs, system.rs       # Processus, privilèges, outils natifs
  ├── collect/, findings.rs, report/, repair.rs, nettools.rs
  ├── winget.rs, operations.rs # WinGet et file d'opérations
  ├── toolkit.rs, services.rs, tweaks.rs, registry.rs, journal.rs
  └── cleanup/, storage.rs, util/
```
