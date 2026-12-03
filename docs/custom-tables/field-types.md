# Types de champs

`field_type` accepte les valeurs ci-dessous. Le type détermine le type SQL
physique, la validation des valeurs et les opérateurs de filtre disponibles.
Les filtres sont documentés séparément dans [Filtres](filters.md).

| `field_type` | Type PostgreSQL | Valeur JSON | Props et règles principales |
| --- | --- | --- | --- |
| `text` | `TEXT` | chaîne | `min_length`, `max_length` (entiers); `multiline` (booléen) |
| `number` | `DOUBLE PRECISION` | nombre | `min`, `max` numériques, vérifiés lors de la validation de la valeur |
| `decimal` | `NUMERIC(precision, scale)` | nombre | `precision` par défaut `18`, `scale` par défaut `2`; `min` et `max` sont validés comme props mais ne sont pas appliqués aux valeurs actuellement |
| `boolean` | `BOOLEAN` | booléen | Pas de prop spécifique |
| `date` | `DATE` | chaîne `YYYY-MM-DD` | Pas de prop spécifique |
| `date_time` | `TIMESTAMPTZ` | chaîne RFC3339 avec fuseau | Pas de prop spécifique |
| `select` | `TEXT` | valeur d'option | `options` requis |
| `multi_select` | `JSONB` | tableau de valeurs d'option | `options` requis |
| `json` | `JSONB` | toute valeur JSON | Pas de validation de forme spécifique |
| `relation` | `BIGINT` | ID entier positif ou `null` | `table_uuid` requis |
| `relation_multiple` | `JSONB` | tableau d'IDs, objet `null` ou objets imbriqués en écriture | `table_uuid` requis; IDs positifs et sans doublons |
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

## Valeurs automatiques

- Le champ système `id` est créé avec chaque table et utilise une séquence SQL.
  Ne l'envoyez pas à la création et ne le modifiez pas.
- Un champ métier `uuid` est initialisé avec un UUID v4 si sa valeur est absente
  ou `null` à la création. Une valeur explicite doit être valide.

Un champ `uuid` et l'identifiant système `id` sont deux champs distincts.
