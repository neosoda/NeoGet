# Design system de NeoGet 3.0

Outil d'administration consulté longtemps : dense, lisible, sans décor. Une couleur porte toujours une information.

## Principes

- **Une page, un titre.** L'en-tête porte la navigation, la page porte son titre et ses actions.
- **Pas de carte dans une carte.** Un panneau contient un tableau, des fiches ou une liste séparée par des filets.
- **L'état n'est jamais donné par la seule couleur** : icône et libellé l'accompagnent.
- **Rien d'inventé.** Une valeur absente s'affiche « Non renseigné » ou « — », jamais zéro.
- **Pas d'animation décorative.** `prefers-reduced-motion` est respecté.

## Couleurs

Définies dans `tailwind.config.js`.

| Rôle | Classe |
|---|---|
| Action principale, élément actif | `accent` |
| Critique | `error` |
| À corriger | `warning` |
| Inconnu, information | `primary` |
| Conforme | `success` |

En thème clair, les textes d'état utilisent les teintes foncées (`rose-600`, `amber-700`, `emerald-700`, `sky-700`) pour garder un contraste suffisant.

## Typographie

Polices de Windows : Segoe UI Variable pour le texte, Cascadia Mono pour les commandes. Aucune police téléchargée. Chiffres tabulaires dans les mesures.

## Composants (`src/components/ui`)

| Composant | Usage |
|---|---|
| `PageHeader` | Titre, description, actions |
| `Panel` | Bloc de contenu avec titre et nombre d'éléments |
| `DataTable` | Liste triable, filtrable au-delà de huit lignes |
| `Facts` | Couples libellé et valeur |
| `FindingList`, `StateMark` | Constats et états |
| `Meter` | Taux mesuré |
| `Issues` | Données non lues et leur cause |
| `Loading`, `Empty`, `ErrorNote` | États de chargement, vide et d'erreur |

Une nouvelle page d'inventaire se décrit dans `InventoryView.tsx`, sans composant dédié.

## Accessibilité

Navigation complète au clavier, focus visible, en-têtes de tableau triables annoncés par `aria-sort`, progression annoncée par `role="status"`. La barre latérale se réduit aux icônes sous 1024 px.
