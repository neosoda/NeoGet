# Packaging, empreintes et cible ARM64

Ce document décrit la chaîne de publication de NeoGet (Tauri 2, Windows) et l'état de l'étude de la
cible ARM64.

## 1. Pipeline de release

`build-release.ps1` orchestre la publication locale :

| Étape | Action | Échec |
|---|---|---|
| 1 | Vérification des prérequis (`node`, `npm`, `cargo`, `winget`) | arrêt |
| 2 | Build frontend (`npm run build`) | arrêt |
| 3 | Tests Rust (`cargo test --lib`) | arrêt |
| 4 | Build Tauri release + bundle NSIS (`npm run tauri:build`) | arrêt |
| 5 | Collecte des artefacts dans `releases/` | arrêt si le binaire est introuvable |
| 6 | Empreintes SHA-256 (`releases/SHA256SUMS.txt`) | arrêt |

**Intégrité des artefacts** : si l'installateur NSIS est introuvable, le pipeline s'arrête au lieu
de recopier le binaire portable sous le nom de l'installateur. Un artefact mal étiqueté avec une
empreinte valide est le pire des deux mondes : il passe les contrôles d'intégrité tout en
installant le mauvais contenu.

Sur `main`, la CI prépare aussi un brouillon de release avec l'exécutable et l'installateur qu'elle
vient de tester, leurs empreintes et les captures de contrôle. Avant de publier : relire les captures,
retirer `captures-de-controle.zip`, puis publier le brouillon, ce qui crée l'étiquette. Une version
déjà publiée n'est jamais modifiée.

## 2. Empreintes SHA-256

`releases/SHA256SUMS.txt` contient une ligne par artefact, au format `sha256sum` :

```text
<empreinte> *NeoGet-<version>-x64.exe
<empreinte> *NeoGet-Setup-<version>-x64.exe
```

Le même algorithme est implémenté nativement dans l'application
(`src-tauri/src/util/sha256.rs`, FIPS 180-4, testée sur les vecteurs officiels) et sert à
sceller les sauvegardes système : une sauvegarde dont l'empreinte ne correspond plus est refusée
avant toute restauration.

## 3. Installation

- **NSIS** (par défaut) : installateur `-setup.exe`, installation pour l'utilisateur courant.
  Prend en charge les installations par utilisateur et par machine selon les options NSIS.
- **WebView2** : runtime Evergreen fourni par Windows 11 et les Windows 10 à jour ; l'installateur le télécharge s'il manque.
  Aucune dépendance supplémentaire n'est nécessaire sur les postes cibles.

## 4. Cible ARM64 — état de l'étude

Tauri 2 supporte officiellement la cible Rust `aarch64-pc-windows-msvc`. Les points de friction
identifiés :

| Point | Constat |
|---|---|
| Chaîne de compilation | Il faut installer les outils « MSVC v143 – VS 2022 C++ ARM64 build tools » et `rustup target add aarch64-pc-windows-msvc`, puis `npm run tauri build -- --target aarch64-pc-windows-msvc` |
| Installateur NSIS | L'installateur reste en x86 et s'exécute par émulation sur un poste ARM64 ; le binaire de l'application, lui, est natif ARM64. C'est un comportement documenté de Tauri |
| WebView2 | Le runtime WebView2 est fourni par le système sur Windows 11 (y compris ARM64) ; sur Windows 10 ARM64, la disponibilité dépend de la version |
| Dépendances Rust | Aucune dépendance à code natif C n'a été ajoutée : `serde`, `tokio`, `tauri` compilent pour `aarch64-pc-windows-msvc`. Les accès système passent par `reg.exe`, `tasklist.exe`, `explorer.exe` et les cmdlets PowerShell, qui sont indépendants de l'architecture |
| WinGet | WinGet est conscient de l'architecture : les paquets proposés dépendent de l'architecture du poste, sans impact sur NeoGet |
| Effort restant | Ajouter une étape CI ARM64 et un second fichier d'empreintes ; vérifier le comportement du nettoyage sur un poste ARM64 réel |

**Décision** : ARM64 reste supporté *en théorie* mais non publié. La cible x64 reste la référence
jusqu'à ce qu'une build ARM64 soit qualifiée sur un poste physique. L'étude montre que le blocage
est industriel (CI et machine de test), pas technique.

## 5. Vérifications avant publication

1. `npm test`, `npm run build`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
   `cargo test --locked`.
2. `scripts/smoke-cli.ps1` et `scripts/smoke-ui.mjs` sur le binaire final, en lecture seule (également exécutés par la CI).
3. Tests manuels sur VM jetable : utilisateur standard, puis administrateur ; fichiers verrouillés ;
   point de jonction ; service critique ; entrée de démarrage dont la cible a disparu.
4. Comparaison des empreintes `SHA256SUMS.txt` avec les artefacts publiés.
5. Publication des notes de version issues de `docs/CHANGELOG.md`.
