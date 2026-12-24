# Ligne de commande

`NeoGet.exe` s'exécute sans interface dès qu'il reçoit un argument. Les collecteurs, les constats et les rapports sont exactement ceux de l'application.

## Auditer un poste

```powershell
# Audit complet en JSON sur la sortie standard
.\NeoGet.exe audit | Out-File audit.json -Encoding utf8

# Rapports HTML et JSON dans un dossier existant
.\NeoGet.exe audit --format html,json --output C:\Audits

# Sécurité et stockage seulement, en échec si un constat est critique
.\NeoGet.exe audit --categories security,storage --fail-on critical --quiet
```

| Option | Effet | Par défaut |
|---|---|---|
| `--categories a,b` | Catégories à collecter | toutes |
| `--format html,json,txt` | Un ou plusieurs formats | `json` |
| `--output <chemin>` | Fichier, dossier existant, ou `-` pour la sortie standard | `-` pour un seul format, sinon le dossier courant |
| `--anonymize` | Remplace noms, adresses et numéros de série par des alias | non |
| `--lang fr` ou `en` | Langue du rapport | langue de Windows |
| `--fail-on warning` ou `critical` | Code de sortie 10 si le seuil est atteint | non |
| `--quiet` | Pas de progression sur la sortie d'erreur | non |

Catégories : `system`, `hardware`, `storage`, `drivers`, `network`, `connections`, `security`, `updates`, `performance`, `power`, `services`, `startup`, `tasks`, `events`, `software`.

La catégorie `updates` interroge le service de mise à jour et peut durer plusieurs minutes. Retirez-la pour un audit rapide.

## Réparer

```powershell
.\NeoGet.exe repairs                      # liste des réparations et commandes exécutées
.\NeoGet.exe repair dism_scan --yes       # exécution, depuis une console élevée
```

`--yes` est obligatoire pour toute réparation, y compris en lecture seule. La sortie de l'outil s'affiche sur la sortie d'erreur ; le résultat est renvoyé en JSON sur la sortie standard.

> **SFC** : l'outil de Microsoft renvoie 0 même s'il trouve des violations d'intégrité. Lisez `verdict` et `output`, pas seulement le code de sortie.

## Codes de sortie

| Code | Signification |
|---|---|
| 0 | Réussite |
| 1 | Échec de l'opération |
| 2 | Arguments invalides |
| 10 | Seuil `--fail-on` atteint |

## Attendre la fin depuis un script

NeoGet est une application graphique : une console ne l'attend pas d'elle-même. Redirigez sa sortie, ou utilisez `Start-Process` pour lire le code de sortie :

```powershell
$p = Start-Process .\NeoGet.exe -ArgumentList 'audit','--output','C:\Audits\poste.json','--fail-on','critical' -Wait -PassThru
$p.ExitCode
```

## Contrat JSON

`schema_version` vaut 1 et change à chaque rupture de contrat.

- `summary` : nombre de constats par état (`critical`, `warning`, `unknown`, `ok`, `not_applicable`).
- `findings` : constats, avec `id` stable, `state`, textes traduits et `params` bruts.
- `sections` : données par catégorie. `null` signifie « non renseigné » ; `issues` donne la cause des lectures en échec (`denied`, `unsupported`, `error`).
- `elevated` : un audit sans droits administrateur contient davantage de constats `unknown`.

Pour un traitement automatique, appuyez-vous sur `id`, `state` et les noms de champs, jamais sur les textes.
