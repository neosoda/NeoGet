# Guide de l'utilisateur — NeoGet 2.4

NeoGet réunit la gestion de logiciels (WinGet) et l'entretien de Windows (nettoyage, stockage,
optimisations, diagnostics) dans une seule application desktop. Ce guide couvre l'installation, la
première utilisation, les fonctions principales, le dépannage et les questions fréquentes.

---

## 1. Installation

### Prérequis

- Windows 10 (1809 ou plus) ou Windows 11, architecture x64.
- **WinGet** (Application Installer) fonctionnel : `winget --version` doit répondre dans un terminal.
- 300 Mo d'espace disque (application et dépendances WebView2).

### Installation

1. Téléchargez `NeoGet-Setup-<version>-x64.exe` depuis la page des versions.
2. Vérifiez l'empreinte du fichier avec `SHA256SUMS.txt` :

   ~~~powershell
   Get-FileHash .\NeoGet-Setup-<version>-x64.exe -Algorithm SHA256
   ~~~

3. Lancez l'installateur. L'application s'installe pour l'utilisateur courant ; aucune élévation
   n'est demandée au démarrage.

Un exécutable autonome (`NeoGet-<version>-x64.exe`) est également publié pour les environnements
gérés.

### Droits administrateur

NeoGet démarre **sans** privilèges élevés. Certaines opérations les demandent au cas par cas :

| Opération | Droits requis |
|---|---|
| Installer, mettre à jour, désinstaller un logiciel | Non |
| Nettoyage des zones utilisateur, navigateurs, caches de développement | Non |
| Nettoyage du cache Windows Update, des journaux système, maintenance DISM | **Administrateur** |
| Modification du type de démarrage d'un service | **Administrateur** |
| Actions correctives du System Doctor (DISM, SFC, chkdsk) | **Administrateur** |

Quand une règle exige des privilèges et que l'application ne les a pas, elle est grisée et
l'explication s'affiche dans l'interface.

---

## 2. Première utilisation

1. **Tableau de bord** — un état réel du poste s'affiche : volumes, mémoire, opérations en cours,
   nombre de sauvegardes restaurables, dernier nettoyage.
2. **Starter Pack** — une sélection de logiciels de base. Cochez, ajoutez au panier, installez.
3. **Nettoyage** — cliquez sur « Analyser » : le catalogue de règles mesure l'occupation de chaque
   zone. Rien n'est supprimé avant votre confirmation.
4. **System Doctor** — les contrôles de santé précisent ce qui va bien et ce qui mérite une
   action.

### Deux réflexes utiles

- **Créez un point de restauration** avant toute manipulation importante :
  *Historique → Point de restauration Windows*.
- **Vérifiez les exclusions** dans l'espace Nettoyage si un dossier contient des fichiers que vous
  ne voulez jamais voir supprimés.

---

## 3. Fonctions principales

### 3.1 Nettoyage

- **Analyse** non destructive : le catalogue embarqué contient 26 règles (temporaires, miniatures,
  rapports de plantage, caches de navigateurs, shaders GPU, caches de jeux, caches de
  développement, cache WinGet, corbeille, maintenance système).
- **Sélection explicite** : chaque règle est cochée par vous. Seules les règles à risque faible et
  sans privilèges sont présélectionnées.
- **Bilan réel** : après exécution, l'application sépare le volume *estimé*, les octets *supprimés*,
  les fichiers *supprimés*, les éléments *ignorés* (verrouillés, protégés, trop récents) et les
  *erreurs*.
- **Annulation** possible pendant l'exécution ; un délai maximal borne l'opération.
- **Exclusions** : un motif de chemin ou de nom (`C:\Users\moi\Documents\*`) ne peut que réduire le
  périmètre nettoyé.

> Les fichiers supprimés ne sont pas restaurables. Seuls les *réglages* système dispose d'une
> sauvegarde.

### 3.2 Stockage

- **Volumes** : espace libre et taux d'occupation par lecteur ; cliquez pour analyser.
- **Occupation** : taille récursive de chaque sous-dossier, navigation par drill-down, ouverture
  dans l'Explorateur.
- **Gros fichiers** : fichiers de plus de 50 Mo, suppressibles après sélection.
- **Types** : répartition de l'espace par extension.
- **Doublons** : regroupement par taille puis par empreinte SHA-256 ; le premier exemplaire est
  marqué « Conserver ».
- **Historique** : instantanés d'occupation du dossier (50 maximum, conservés localement), avec
  évolution comparée entre deux relevés.
- Les analyses sont annulables et bornées ; sur de très gros volumes, l'interface signale une
  analyse partielle.

### 3.3 Optimisation

- **Optimisations** : réglages de l'Explorateur, de la barre des tâches, du menu contextuel, de la
  confidentialité et des performances. Chaque application sauvegarde l'état précédent et crée une
  entrée restaurable dans l'Historique.
- **Services** : inventaire complet, type de démarrage, démarrage et arrêt. Les **services
  critiques sont protégés** : ils ne peuvent pas être modifiés, et la désactivation complète est
  refusée.
- **Applications Windows** : apps AppX installées, suppression possible pour celles qui sont
  démontables.
- **Démarrage** : entrées de démarrage avec cible, éditeur signataire et état de signature ; les
  entrées dont la cible a disparu sont signalées.
- **Tâches planifiées** : activation et désactivation.

### 3.4 System Doctor

Contrôles en lecture seule, chacun avec une sévérité (nominal, vigilance, critique), un détail et
une recommandation :

- Redémarrage en attente (clé de registre CBS / Windows Update).
- Santé des disques (état SMART agrégé).
- Protection en temps réel de Microsoft Defender.
- État du service Windows Update.
- Espace disque système.

Actions correctives disponibles : réparation DISM + SFC, analyse du disque (`chkdsk /scan`),
réactivation de Defender. Elles exigent des droits administrateur et peuvent durer plusieurs
minutes.

### 3.5 Historique

- **Reçus de nettoyage** : date, volume supprimé, volume estimé, erreurs, détail par règle.
- **Sauvegardes système** : chaque optimisation appliquée est listée et restaurable, individuellement
  ou en groupe. Une sauvegarde dont l'empreinte d'intégrité ne correspond plus est refusée.

---

## 4. Dépannage

| Symptôme | Cause probable | Solution |
|---|---|---|
| « Aucune règle sélectionnée » | Rien n'est coché, ou les règles exigeant l'administrateur sont verrouillées | Relancez l'analyse ; cochez une règle à risque faible |
| Une règle reste « indisponible » | Application encore ouverte (navigateur, jeu) ou dossier absent | Fermez l'application indiquée, relancez l'analyse |
| Le nettoyage ne libère rien | Fichiers verrouillés ou en cours d'utilisation | Le bilan indique les éléments ignorés : fermez l'application concernée et relancez |
| « Droits administrateur requis » | Opération système protégée | Relancez NeoGet en administrateur depuis le menu contextuel de l'icône |
| La recherche WinGet ne renvoie rien | Sources WinGet désynchronisées | System Doctor → « Réparer WinGet » |
| Un service refuse la modification | Service critique protégé | Aucune contournement n'est proposé, par conception |
| L'analyse du stockage s'interrompt | Volume très volumineux ou délai maximal | Analysez un sous-dossier plutôt que la racine du lecteur |

### Journaux

~~~text
%LOCALAPPDATA%\NeoGet\logs\NeoGet.log
~~~

~~~text
%LOCALAPPDATA%\NeoGet\history\cleanup-receipts.json   # reçus de nettoyage
%LOCALAPPDATA%\NeoGet\backups\system-backups.json      # sauvegardes système
~~~

---

## 5. Questions fréquentes

**Le nettoyage est-il risqué ?**
Chaque règle est explicitement listée avec son estimation et son niveau de risque. Rien n'est
supprimé sans validation. Les points de jonction, les chemins réseau et les racines système sont
refusés par construction.

**Puis-je annuler un nettoyage ?**
Pendant l'exécution, oui. Après, non : la suppression est définitive. Les *réglages* système, eux,
sont restaurables.

**NeoGet a-t-il besoin d'un compte ?**
Non. Aucune donnée n'est transmise à un service NeoGet ; tout est local.

**Pourquoi un service est-il refusé ?**
Parce qu'il appartient à la liste des services critiques du système. La stabilité du poste prime sur
la liberté de réglage.

**Que se passe-t-il si l'empreinte d'une sauvegarde ne correspond plus ?**
La restauration est refusée : il vaut mieux ne rien faire que restaurer un état inconnu.

**ARM64 est-il supporté ?**
La pile Tauri 2 le permet et l'étude est documentée dans `docs/PACKAGING.md`, mais aucune build
ARM64 n'est publiée : la cible x64 reste la référence.

---

## 6. Confidentialité

- Aucun compte, aucun envoi de données vers un serveur NeoGet.
- Les journaux, reçus et sauvegardes restent dans `%LOCALAPPDATA%\NeoGet`.
- Les accès réseau servent au téléchargement des paquets via WinGet et aux commandes de
  maintenance Windows qui interrogent les services en ligne.
