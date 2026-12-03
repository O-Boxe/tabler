# Types de champs

`field_type` accepte les valeurs ci-dessous. Le type détermine le type SQL
physique, la validation des valeurs et les opérateurs de filtre disponibles.
Les filtres sont documentés séparément dans [Filtres](filters.md).

| `field_type` | Type PostgreSQL | Valeur JSON | Props et règles principales |
| --- | --- | --- | --- |
| `text` | `TEXT` | chaîne | `min_length`, `max_length` (entiers); `multiline` (booléen) |
| `number` | `DOUBLE PRECISION` | nombre | `min`, `max` numériques, vérifiés lors de la validation de la valeur |
| `decimal` | `NUMERIC(precision, scale)` | nombre | `precision` par défaut `18`, `scale` par défaut `2`; `min` et `max` numériques limitent les valeurs |
| `boolean` | `BOOLEAN` | booléen | Pas de prop spécifique |
| `date` | `DATE` | chaîne `YYYY-MM-DD` | Pas de prop spécifique |
| `date_time` | `TIMESTAMPTZ` | chaîne RFC3339 avec fuseau | Pas de prop spécifique |
| `created_at` | `TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP` | chaîne RFC3339 avec fuseau | Automatique; la valeur du payload est ignorée |
| `updated_at` | `TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP` | chaîne RFC3339 avec fuseau | Automatique; régénéré avant chaque mise à jour |
| `calculation` | `DOUBLE PRECISION` | nombre ou `null` | Calcul dérivé de deux champs `number`, `decimal` ou `id` |
| `select` | `TEXT` | valeur d'option | `options` requis |
| `multi_select` | `JSONB` | tableau de valeurs d'option | `options` requis |
| `json` | `JSONB` | toute valeur JSON | Pas de validation de forme spécifique |
| `relation` | `BIGINT` | ID entier positif ou `null` | `table_uuid` requis |
| `relation_multiple` | `JSONB` | tableau d'IDs, objet `null` ou objets imbriqués en écriture | `table_uuid` requis; IDs positifs et sans doublons; `line_management` optionnel pour configurer l'affichage en lignes |
| `uuid` | `UUID` | chaîne UUID | Généré en création si omis ou `null`; une valeur fournie doit être un UUID valide |
| `id` | `BIGINT` identity | entier positif | Champ système, unique, obligatoire et généré automatiquement |

`id` est le type du champ d'identification système. Pour stocker un UUID métier,
ajoutez plutôt un champ `uuid`; il ne remplace pas l'ID numérique de la table.

## Propriétés de champ

Exemple de création d'un champ :

```json
{
  "name": "nom complet",
  "normalized_name": "nom_complet",
  "field_type": "text",
  "is_required": true,
  "is_unique": false,
  "props": {
    "min_length": 2,
    "max_length": 120
  }
}
```

- `name` est le libellé du champ.
- `normalized_name` est le nom de colonne et la clé utilisée dans les
  enregistrements. S'il n'est pas fourni, il est calculé à partir de `name`.
- `is_required` ajoute une contrainte non-null au niveau SQL et exige la
  présence du champ à la création.
- `is_unique` crée une contrainte d'unicité sur la colonne.
- `props` configure le type. Il est retourné tel quel dans la réponse du champ.

Les champs sont facultatifs par défaut. Omettre un champ facultatif à la
création laisse sa valeur SQL à `NULL`. Un champ facultatif absent d'un `PUT`
n'est pas modifié. Une valeur JSON `null` explicitement fournie est validée
comme une valeur du type et n'est donc pas équivalente à une omission pour tous
les types. Utilisez l'endpoint de vidage des valeurs pour mettre à `NULL`
l'ensemble d'un champ facultatif.

Les clés de champ utilisées dans les payloads doivent être les noms normalisés
retournés par l'API. Utilisez des noms simples compatibles avec les colonnes
SQL, par exemple `nom_complet`, `date_creation` ou `client_id`.

## Types avec options

`select` et `multi_select` exigent une propriété `options`, qui doit être un
tableau de chaînes ou d'objets :

```json
{
  "options": [
    { "value": "prospect", "label": "Prospect" },
    { "value": "client", "label": "Client" }
  ]
}
```

Une valeur d'enregistrement doit correspondre à un `value` déclaré. Les
chaînes simples sont également acceptées comme options :

```json
{
  "options": ["prospect", "client"]
}
```

Avec `select`, fournissez une seule option, par exemple `"client"`. Avec
`multi_select`, fournissez un tableau, par exemple `["client", "vip"]`.

## Types de relation

Pour `relation` et `relation_multiple`, `props.table_uuid` doit contenir l'UUID
de la custom table cible :

```json
{
  "field_type": "relation",
  "props": {
    "table_uuid": "8b990d39-36cc-481d-893f-e3546bc15fbe"
  }
}
```

`relation` stocke une seule valeur numérique. Sa validation vérifie le format
positif de l'ID, mais ne vérifie pas actuellement que la ligne cible existe.
`relation_multiple` vérifie l'existence des IDs envoyés directement et prend
également en charge la création ou la mise à jour imbriquée; voir
[Relations](relations.md).

Pour activer l'affichage de gestion en lignes, ajoutez `line_management` aux
props. Chaque champ d'une colonne référence un UUID de champ de la table liée;
`hidden: true` le masque dans l'affichage sans retirer sa valeur ni son lien.
`header_field_uuid` référence facultativement un champ affiché au-dessus du
tableau; `footer_field_uuid` référence un champ affiché en dessous. Les UUID
configurés doivent appartenir à la table déclarée par `table_uuid`.

```json
{
  "field_type": "relation_multiple",
  "props": {
    "table_uuid": "8b990d39-36cc-481d-893f-e3546bc15fbe",
    "line_management": {
      "enabled": true,
      "hide_column_labels": true,
      "hide_field_labels": true,
      "show_row_numbers": true,
      "header_field_uuid": "bd237926-7a73-40ac-9cc3-a865a76857fe",
      "columns": [
        {
          "label": "Description",
          "fields": [
            { "field_uuid": "e927a544-dd85-42fa-a330-87a351c49d2f" },
            {
              "field_uuid": "05a76c51-a0b1-40d0-81d1-ece48561db34",
              "hidden": true
            }
          ]
        },
        {
          "label": "P.U./Qté",
          "fields": [
            { "field_uuid": "bd237926-7a73-40ac-9cc3-a865a76857fe" }
          ]
        }
      ],
      "footer_field_uuid": "bd237926-7a73-40ac-9cc3-a865a76857fe"
    }
  }
}
```

Les champs sont rendus de haut en bas dans chaque colonne. `enabled` doit être
`true` ou `false`; un mode activé exige au moins une colonne et au moins un
champ par colonne. `hide_column_labels` masque les libellés de toutes les
colonnes et `hide_field_labels` masque les libellés de tous les champs; ces
options valent `false` par défaut. `show_row_numbers` affiche un numéro à côté
de chaque ligne et vaut également `false` par défaut. `hidden` est facultatif
et vaut `false` par défaut pour chaque champ.

## Valeurs automatiques

- Le champ système `id` est créé avec chaque table et utilise une séquence SQL.
  Ne l'envoyez pas à la création et ne le modifiez pas.
- Un champ métier `uuid` est initialisé avec un UUID v4 si sa valeur est absente
  ou `null` à la création. Une valeur explicite doit être valide.
- `created_at` et `updated_at` utilisent le défaut PostgreSQL
  `CURRENT_TIMESTAMP`; les valeurs fournies dans le payload sont ignorées.
  `updated_at` est actualisé avant chaque mise à jour d'enregistrement.

## Champs calculés

Un champ `calculation` exige deux noms de colonnes normalisés et une opération :

```json
{
  "field_type": "calculation",
  "props": {
    "left_field": "prix",
    "right_field": "quantite",
    "operation": "multiply"
  }
}
```

Les opérations acceptées sont `add`, `subtract`, `multiply`, `divide`, `ratio`
et `percentage`. `ratio` multiplie la valeur de gauche par celle de droite.
`percentage` applique à la valeur de gauche le pourcentage indiqué à droite :
si le champ droit est configuré avec `max: 1`, il est interprété comme une
fraction (par exemple `0.25` = 25 %); sinon, il est interprété sur l'échelle
0–100 (par exemple `25` = 25 %). Configurez le champ droit en `decimal` avec
`min: 0` et `max: 1` ou `max: 100` selon l'échelle souhaitée.
Les deux champs référencés peuvent être de type `number`, `decimal`, `id` ou
`calculation`. Les dépendances entre champs calculés sont résolues dans l'ordre
nécessaire; les références circulaires sont rejetées.
La valeur du champ calculé envoyée par le client est ignorée; le résultat est
recalculé à la création et à chaque mise à jour. Si l'un des opérandes est
`null` ou absent, il vaut `0`, y compris quand il s'agit d'un champ calculé
utilisé par un autre calcul. Une division par zéro est rejetée.

Un champ `uuid` et l'identifiant système `id` sont deux champs distincts.
