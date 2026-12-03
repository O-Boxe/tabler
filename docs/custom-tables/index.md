# Custom tables

Les custom tables permettent de définir à l'exécution des objets métier et
leurs champs, puis de créer, lire, mettre à jour et supprimer leurs
enregistrements avec l'API HTTP.

## Guides

1. [API HTTP](api.md) — routes et payloads.
2. [Types de champs](field-types.md) — valeurs acceptées et propriétés.
3. [Filtres](filters.md) — filtrage SQL, pagination et opérateurs.
4. [Relations](relations.md) — relations simples, multiples et entrées imbriquées.
5. [Vues d'enregistrement](views.md) — mise en page et composants associés aux champs.
6. [Configuration et migrations](operations.md) — environnement, migrations SeaORM et lancement.

## Modèle de données

```text
custom_tables                 métadonnées de chaque table
└── custom_table_fields       métadonnées de chaque champ

custom_table_<slug>           données métier de la table

relation_multiple_values      index des liens des champs relation_multiple
```

La création d'une custom table crée une table PostgreSQL nommée
`custom_table_<slug>`. Chaque champ métier devient une colonne SQL. `id` est
créé automatiquement comme clé d'identification numérique générée par
PostgreSQL; ce n'est pas un UUID.

Les métadonnées et les colonnes sont utilisées ensemble par les services pour
valider les valeurs, construire les requêtes SQL et reformer les réponses JSON.
Il faut donc utiliser l'API pour gérer les tables et champs plutôt que de
modifier directement les tables physiques.

## Parcours courant

1. Créer une table avec `POST /custom-tables`.
2. Ajouter ses champs avec `POST /custom-tables/{table_uuid}/fields`.
3. Créer des enregistrements avec `POST /custom-tables/{table_uuid}/records`.
4. Lister les enregistrements, éventuellement avec filtres et pagination.
5. Modifier ou supprimer les champs, les enregistrements ou la table.

La table est créée avec un champ `id` obligatoire, unique et de type `id`.
Tout autre champ doit être ajouté explicitement. Les nouveaux champs sont
facultatifs par défaut.

## Accès et conventions

- Les routes de custom tables nécessitent une session authentifiée. Les cookies
  de session sont utilisés par le navigateur; le middleware accepte aussi
  `Authorization: Bearer <access-token>`.
- Les identifiants de tables et de champs sont des UUID.
- Les identifiants d'enregistrements sont des entiers positifs.
- Les payloads et les réponses utilisent JSON.
- Les réponses d'enregistrement exposent les valeurs sous leur
  `normalized_name`.
- Les erreurs sont des objets JSON `{ "error": "..." }`. Les erreurs de
  validation retournent `400`, l'absence de session `401`, et les erreurs de
  base de données `500`.

La route de connexion est publique (`POST /auth/login`) et établit les cookies
d'authentification; elle renvoie `204 No Content`.
