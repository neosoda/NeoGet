<div align="center">

<img src="docs/assets/neoget-banner.svg" alt="NeoGet — Installez. Maintenez. Optimisez. Votre boîte à outils Windows." width="100%" />

<br />

**Le centre de contrôle de vos logiciels et de votre Windows.**

Installez vos applications, gardez-les à jour et prenez soin de votre système — depuis une interface unique, rapide et pensée pour le quotidien.

<br />

[![Télécharger NeoGet](https://img.shields.io/badge/T%C3%A9l%C3%A9charger-NeoGet-13B9AA?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/neosoda/NeoGet/releases/latest)
[![Voir les versions](https://img.shields.io/badge/Voir-les%20releases-223844?style=for-the-badge&logo=github&logoColor=white)](https://github.com/neosoda/NeoGet/releases)
[![Signaler un problème](https://img.shields.io/badge/Signaler-un%20probl%C3%A8me-223844?style=for-the-badge&logo=github&logoColor=white)](https://github.com/neosoda/NeoGet/issues/new)

<br />

[![Dernière version](https://img.shields.io/github/v/release/neosoda/NeoGet?label=version&color=13B9AA)](https://github.com/neosoda/NeoGet/releases/latest)
[![Build Windows](https://img.shields.io/github/actions/workflow/status/neosoda/NeoGet/windows-tauri-build.yml?branch=main&label=Windows%20CI)](https://github.com/neosoda/NeoGet/actions/workflows/windows-tauri-build.yml)
![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011-1675CC?logo=windows&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Backend-Rust-7C5C4C?logo=rust&logoColor=white)
![React](https://img.shields.io/badge/React-19-149ECA?logo=react&logoColor=white)
[![Stars](https://img.shields.io/github/stars/neosoda/NeoGet?style=flat&logo=github&label=stars)](https://github.com/neosoda/NeoGet/stargazers)

<br />

**[Fonctionnalités](#-tout-ce-quil-faut-pour-garder-windows-au-propre)** · [**Téléchargement**](#-télécharger-neoget) · [**Développement**](#-développement) · [**Documentation**](#-documentation)

</div>

---

## Une seule application. Moins de friction.

Installer dix logiciels après une réinstallation Windows, rechercher les mises à jour, supprimer des applications ou ajuster les paramètres système : tout cela ne devrait pas demander dix outils différents.

**NeoGet** réunit la puissance de **[Microsoft WinGet](https://learn.microsoft.com/windows/package-manager/winget/)** et un véritable **toolkit Windows** dans une application desktop construite avec **Tauri 2, Rust et React 19**.

> **Du premier démarrage à la maintenance régulière : vous gardez le contrôle.**

<div align="center">
  <img src="docs/assets/neoget-app.png" alt="Capture d'écran de l'interface NeoGet" width="94%" />
  <br />
  <sub>Un aperçu de l'application — catalogue, gestion des logiciels et outils système.</sub>
</div>

## ✨ Tout ce qu'il faut pour garder Windows au propre

| | Espace | Ce que vous pouvez faire |
|:---:|---|---|
| 📊 | **Tableau de bord** | État réel du poste : volumes, ressources, opérations en cours, dernière activité de nettoyage. |
| 📦 | **Starter Pack** | Choisir les logiciels essentiels et installer une sélection en une seule opération. |
| 🔎 | **Recherche WinGet** | Trouver des applications du catalogue WinGet et les ajouter directement au panier. |
| 🔄 | **Mises à jour** | Identifier les logiciels à actualiser et lancer une mise à jour individuelle ou groupée. |
| 🖥️ | **Applications installées** | Consulter l'inventaire local, rechercher et désinstaller des logiciels. |
| 🧹 | **Nettoyage** | Analyser les caches et fichiers temporaires, puis supprimer uniquement ce que vous validez. |
| 💾 | **Stockage** | Occupation par dossier, gros fichiers, types de fichiers et doublons. |
| ⚙️ | **Optimisation** | Réglages Windows réversibles, services protégés, démarrage et tâches planifiées. |
| 🩺 | **System Doctor** | Contrôles de santé, sévérité, recommandations et actions correctives. |
| 🕘 | **Historique** | Reçus de nettoyage et restaurations des sauvegardes système. |
| ⚙️ | **Paramètres** | Gérer les sources WinGet, les profils de maintenance et les préférences d'installation. |

### Pensé pour les opérations réelles

- **Panier multi-sélection** : préparez un lot d'applications avant de lancer l'installation.
- **Exécution séquentielle** : le backend orchestre les opérations WinGet et évite les demandes en double.
- **Suivi des opérations** : états en attente, en cours, réussis ou échoués, avec retour dans l'interface.
- **Import / export JSON** : conservez une sélection logicielle et réutilisez-la sur un autre poste.
- **Interface sombre et claire** : thème adapté à vos préférences, animations discrètes et palette de commandes.

### Bien plus qu'un frontend WinGet

Le nettoyage, l'analyse du stockage et les réglages système reposent sur un **moteur natif écrit en Rust**, pas sur des scripts PowerShell génériques :

- **Sélection explicite** : le frontend ne transmet que des identifiants de règles issues d'un catalogue embarqué, jamais un chemin arbitraire.
- **Garde-fous vérifiés** : racines système, profils d'autres utilisateurs, chemins réseau et points de jonction sont refusés ou jamais traversés.
- **Bilan honnête** : volume estimé, fichiers réellement supprimés, éléments ignorés et erreurs sont comptabilisés séparément.
- **Réversibilité réelle** : chaque réglage appliqué sauvegarde l'état précédent, vérifié par empreinte SHA-256 et restaurable depuis l'Historique.

---

## 🚀 Télécharger NeoGet

<div align="center">

### [⬇️ Accéder à la dernière version Windows](https://github.com/neosoda/NeoGet/releases/latest)

**Windows 10 / 11 · architecture x64**

</div>

Sur la page de la dernière release, choisissez le format adapté :

| Format | Fichier | Usage |
|---|---|---|
| **Installateur (conseillé)** | **NeoGet-Setup-VERSION-x64.exe** | Installation Windows via NSIS, raccourcis et désinstallation classique. |
| **Exécutable autonome** | **NeoGet-VERSION-x64.exe** | Lancement direct, sans passer par l'assistant d'installation. |
| **Empreintes** | **SHA256SUMS.txt** | Contrôle d'intégrité des binaires téléchargés. |

Remplacez *VERSION* par le numéro de la release affichée. Les fichiers sont disponibles dans ses **Assets**.

**Prérequis :** Windows 10/11 et **WinGet** (App Installer) fonctionnel. Certaines actions du Toolkit nécessitent les **droits administrateur** ; NeoGet signale les opérations concernées.

### Vérifier un téléchargement

~~~powershell
Get-FileHash .\NeoGet-Setup-2.3.5-x64.exe -Algorithm SHA256
~~~

Comparez la valeur obtenue avec le fichier **SHA256SUMS.txt** de la **même release** (adaptez le nom du fichier à la version téléchargée).

---

## 🧭 Un flux simple, du début à la fin

1. **Explorez** le Starter Pack ou recherchez des applications dans WinGet.
2. **Composez** votre panier et lancez l'installation.
3. **Gardez le poste à jour** grâce au centre de mises à jour.
4. **Entretenez Windows** avec le Toolkit et System Doctor.

NeoGet utilise WinGet pour les installations, mises à jour et désinstallations : vous retrouvez un moteur de gestion de paquets connu, avec une interface qui facilite son usage.

## 🔒 Local, contrôlable, traçable

- **Pas de compte NeoGet nécessaire.** L'application fonctionne localement et ne dépend pas d'un service cloud NeoGet.
- **Opérations explicites.** Les installations, mises à jour et actions système partent de vos choix.
- **Suivi et diagnostic.** Les opérations WinGet sont suivies par le backend Rust ; un journal local est conservé dans le dossier ci-dessous.
- **Privilèges Windows.** Les actions sensibles peuvent demander une exécution avec élévation.
- **Accès réseau ciblés.** Les téléchargements de logiciels passent par les sources utilisées par WinGet ; certaines fonctions de maintenance peuvent aussi récupérer des ressources en ligne.

~~~text
%LOCALAPPDATA%\NeoGet\logs\NeoGet.log
~~~

> **Conseil :** avant de modifier des réglages Windows sensibles ou de lancer un nettoyage important, vérifiez les options sélectionnées et gardez une sauvegarde de vos données.

---

## 🛠️ Développement

NeoGet est construit autour d'un **frontend React / TypeScript** et d'un **backend Rust** intégré à **Tauri 2**. Les opérations système sont exécutées côté Rust, sans serveur HTTP local à déployer.

**Environnement conseillé :** Windows 10/11, Node.js 24, Rust stable (cible MSVC), Visual Studio C++ Build Tools, Windows SDK et WinGet.

~~~powershell
# Cloner et installer les dépendances
git clone https://github.com/neosoda/NeoGet.git
cd NeoGet
npm ci

# Démarrer l'application en développement
npm run tauri:dev
~~~

**Contrôles qualité et compilation**

~~~powershell
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --locked

# Générer l'application et le bundle NSIS
npm run tauri:build
~~~

<details>
<summary><strong>Voir l'architecture du projet</strong></summary>

~~~text
NeoGet/
├── src/                  # Interface React, composants, hooks et état
├── src-tauri/
│   ├── src/              # Commandes système, IPC et moteur d'opérations Rust
│   ├── capabilities/     # Permissions Tauri
│   └── tauri.conf.json   # Configuration et bundle Windows
├── software.json         # Catalogue initial du Starter Pack
├── tests/                # Tests Node.js
├── docs/                 # Documentation du projet
├── .github/workflows/    # Pipeline CI Windows
└── build-release.ps1     # Script de construction et de packaging
~~~

Les opérations d'installation, mise à jour et désinstallation sont centralisées dans un gestionnaire Rust avec une **file séquentielle**, une **déduplication des requêtes** et des **événements de progression** destinés à l'interface.

</details>

## 📚 Documentation

| Ressource | Contenu |
|---|---|
| [Guide de l'utilisateur](docs/USER_GUIDE.md) | Installation, première utilisation, fonctionnalités, dépannage et FAQ |
| [Guide de démarrage](docs/SETUP.md) | Préparation de l'environnement et commandes de développement |
| [Architecture](docs/ARCHITECTURE.md) | Frontend, IPC Tauri, backend Rust et orchestration WinGet |
| [Changelog](docs/CHANGELOG.md) | Historique des versions, correctifs et évolutions |
| [Packaging](docs/PACKAGING.md) | Chaîne de release, empreintes SHA-256 et étude ARM64 |
| [Benchmark Kudu](docs/audit/KUDU_BENCHMARK.md) | Audit comparatif du projet de référence et décisions retenues |
| [Design system](docs/DESIGN_SYSTEM.md) | Principes de l'interface et conventions visuelles |
| [Maintenance des dépendances](docs/DEPENDENCY_MAINTENANCE.md) | Mises à niveau techniques et qualité des builds |

## 📄 Licences et droits

Le code original NeoGet est publié avec **droits réservés** (voir [LICENSE](LICENSE)). Les copies de référence de Winhance (**PolyForm Shield 1.0.0**) et d'optimizerDuck (**GPLv3**) ont été retirées de l'arborescence actuelle : elles n'étaient pas utilisées par les scripts de compilation examinés. Leurs licences restent applicables à leurs sources et aux anciennes révisions qui les contiennent. Voir [LICENSING.md](LICENSING.md) pour le détail des droits et les précautions avant redistribution.

## 🤝 Contribuer

Une idée pour améliorer NeoGet ? Un bug à signaler ? Les **[issues](https://github.com/neosoda/NeoGet/issues)** et les **[pull requests](https://github.com/neosoda/NeoGet/pulls)** sont les bienvenues.

Pour une contribution, privilégiez une modification ciblée, expliquez le problème résolu et vérifiez les tests adaptés.

---

<div align="center">

**NeoGet — Votre Windows, sans les complications.**

Développé par [**neosoda**](https://github.com/neosoda) · [Releases](https://github.com/neosoda/NeoGet/releases) · [Issues](https://github.com/neosoda/NeoGet/issues)

<sub>Si NeoGet vous est utile, une ⭐ sur le dépôt aide d'autres utilisateurs à le découvrir.</sub>

</div>
