# Tabler ERP

Backend Rust avec Axum et SeaORM, utilisant PostgreSQL pour gérer des tables
métier personnalisables.

Les custom tables possèdent des métadonnées (tables, champs, règles et
configuration des relations) ainsi qu'une table PostgreSQL dédiée pour leurs
enregistrements. Les migrations sont gérées par SeaORM.

## Dépôt associé

Ce backend est conçu pour fonctionner avec le dépôt frontend du projet.

- **Frontend :** [tabler-app](https://github.com/O-Boxe/tabler-app)

## Documentation des custom tables


| Guide                                                           | Contenu                                                            |
| --------------------------------------------------------------- | ------------------------------------------------------------------ |
| [Vue d'ensemble](docs/custom-tables/index.md)                   | Architecture, concepts et ordre conseillé                         |
| [API HTTP](docs/custom-tables/api.md)                           | Routes, schémas JSON, pagination, erreurs et exemples             |
| [Types de champs](docs/custom-tables/field-types.md)            | Types SQL, valeurs, options et validation                          |
| [Filtres](docs/custom-tables/filters.md)                        | Syntaxe, opérateurs effectifs et filtres relationnels             |
| [Relations](docs/custom-tables/relations.md)                    | Métadonnées, payloads imbriqués et transactions                 |
| [Vues d'enregistrement](docs/custom-tables/views.md)            | Vues multiples par table, composants imbriqués et étapes`select` |
| [Configuration et migrations](docs/custom-tables/operations.md) | Variables d'environnement, migrations SeaORM et lancement          |

## À retenir

- Les routes `/custom-tables` sont privées et nécessitent une session
  authentifiée.
- Chaque nouvelle custom table reçoit automatiquement un champ `id` numérique,
  unique et généré par PostgreSQL.
- Les noms de champs normalisés sont utilisés dans les payloads et les réponses.
- La liste des enregistrements renvoie un total global correspondant au filtre,
  indépendamment de la page demandée.

Consultez la [vue d'ensemble des custom tables](docs/custom-tables/index.md)
pour commencer.
