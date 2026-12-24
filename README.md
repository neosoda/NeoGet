<div align="center">

<img src="docs/assets/neoget-banner.svg" alt="NeoGet — Installez. Maintenez. Optimisez. Votre boîte à outils Windows." width="100%" />

<br />

**Gestion, diagnostic et maintenance de Windows 10 et 11, dans une seule application locale.**

Logiciels, matériel, réseau, sécurité, performances, réparations et rapports d'audit. Interface en français et en anglais, plus un mode ligne de commande.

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

**[Fonctionnalités](#ce-que-fait-neoget)** · [**Téléchargement**](#-télécharger-neoget) · [**Développement**](#-développement) · [**Documentation**](#-documentation)

</div>

---

<div align="center">
<img src="docs/assets/neoget-tableau-de-bord.png" alt="Tableau de bord de NeoGet 3.0 : anomalies à traiter, ressources et accès rapides" width="100%" />
</div>

## Ce que fait NeoGet

| Section | Contenu |
|---|---|
| **Tableau de bord** | Anomalies à traiter, ressources, volumes et accès rapides |
| **Logiciels** | Starter Pack, recherche WinGet, mises à jour, inventaire, import et export |
| **Matériel** | Composants, disques et SMART, occupation, périphériques et pilotes, batterie |
| **Réseau** | Interfaces, connexions, ports en écoute, ARP, routage, ping, traceroute, DNS, port TCP |
| **Sécurité** | Defender, pare-feu, TPM, Secure Boot, BitLocker, UAC, comptes, stratégies, Windows Update |
| **Performances** | Processus, services, journaux d'événements, alimentation |
| **Optimisation** | Nettoyage, réglages réversibles, démarrage, tâches planifiées, apps intégrées |
| **Réparation** | SFC, DISM, volume système, Windows Update, WinGet, réseau, outils Windows natifs |
| **Rapports** | Audit HTML, JSON ou TXT, avec mode anonymisé, historique et restaurations |

| Sécurité | Réparation | Performances |
|---|---|---|
| <img src="docs/assets/neoget-securite.png" alt="État de la sécurité, avec les constats classés par gravité" /> | <img src="docs/assets/neoget-reparation.png" alt="Réparations, avec la commande exacte et le niveau de risque" /> | <img src="docs/assets/neoget-performances.png" alt="Processus et ressources du poste" /> |

<sub>Captures prises par la CI sur une machine virtuelle Windows Server 2025.</sub>

### Des données vérifiables

- Une information que Windows refuse ou ne fournit pas est signalée comme **inconnue**, avec sa cause. Elle ne compte jamais comme conforme.
- Aucune mesure ni progression n'est simulée : le pourcentage affiché est celui qu'annonce l'outil.
- La collecte s'appuie sur des valeurs numériques et des identifiants, pas sur des textes traduits.

### Des modifications maîtrisées

- L'application démarre sans droits administrateur. L'élévation se demande quand une action l'exige.
- L'interface transmet des identifiants issus de catalogues embarqués, jamais une commande.
- La commande exacte est affichée avant une réparation, et une confirmation est demandée si elle modifie le système.
- Les réglages sauvegardent l'état précédent, restaurable depuis l'historique.

### Automatisation

```powershell
.\NeoGet.exe audit --categories security,storage,updates --format html,json --output C:\Audits
```

Le même exécutable sert à l'interface et aux interventions automatisées. Voir le [guide de la ligne de commande](docs/CLI.md).

> **Vous utilisez NeoTech Toolkit ?** NeoGet 3.0 en reprend les fonctions. Suivez le [guide de migration](docs/MIGRATION_NEOTECH.md).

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

**Prérequis :** Windows 10/11, le runtime **WebView2** (présent sur les postes à jour ; l'installateur l'ajoute s'il manque, pas l'exécutable autonome) et **WinGet** (App Installer) pour la gestion des logiciels ; le reste fonctionne sans lui. Certaines actions nécessitent les **droits administrateur** ; NeoGet signale les opérations concernées.

### Vérifier un téléchargement

~~~powershell
Get-FileHash .\NeoGet-Setup-3.0.0-x64.exe -Algorithm SHA256
~~~

Comparez la valeur obtenue avec le fichier **SHA256SUMS.txt** de la **même release** (adaptez le nom du fichier à la version téléchargée).

---

## 🔒 Local, contrôlable, traçable

- **Pas de compte NeoGet nécessaire.** L'application fonctionne localement et ne dépend pas d'un service cloud NeoGet.
- **Opérations explicites.** Les installations, mises à jour et actions système partent de vos choix.
- **Suivi et diagnostic.** Les opérations WinGet sont suivies par le backend Rust ; un journal local est conservé dans le dossier ci-dessous.
- **Privilèges Windows.** Les actions sensibles peuvent demander une exécution avec élévation.
- **Accès réseau ciblés.** WinGet télécharge depuis ses sources, Windows Update est interrogé pour les mises à jour en attente, et DISM peut télécharger des composants. Aucune télémétrie, aucune police ni ressource distante dans l'interface.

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
| [Ligne de commande](docs/CLI.md) | Audits et réparations sans interface, codes de sortie, contrat JSON |
| [Migration depuis NeoTech Toolkit](docs/MIGRATION_NEOTECH.md) | Correspondance des fonctions et différences |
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
