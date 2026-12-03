# Filtres des enregistrements

Les filtres sont passés au paramètre de query string `$filters` de
`GET /custom-tables/{table_uuid}/records`. Sa valeur est un objet JSON encodé
dans l'URL. Ils sont traduits en conditions SQL exécutées par PostgreSQL;
`total` dans la réponse compte les lignes filtrées avant application de
`offset` et `limit`.

## Syntaxe

Une valeur seule équivaut à une égalité :

```json
{
  "actif": true
}
```

Forme équivalente avec opérateur explicite :

```json
{
  "actif": { "eq": true }
}
```

Un champ peut recevoir plusieurs opérateurs; ils sont combinés par `AND`.
Plusieurs champs dans le même objet sont également combinés par `AND`.
L'opérateur peut aussi être préfixé par `$` :

```json
{
  "age": { "gte": 18, "lt": 65 },
  "nom_complet": { "$contains": "martin" }
}
```

Les filtres logiques sont :

```json
{
  "$and": [
    { "actif": { "eq": true } },
    { "age": { "gte": 18 } }
  ]
}
```

`$or` accepte également un tableau de critères. `$not` accepte un seul critère :

```json
{
  "$or": [
    { "categorie": { "eq": "client" } },
    { "age": { "gte": 65 } }
  ]
}
```

Utilisez un opérateur logique comme objet racine; ne mélangez pas ses clés avec
des critères de champ au même niveau.

Les noms de champ à utiliser sont les `normalized_name` de la définition de
table. L'opérateur `in` attend un tableau. Les autres opérateurs attendent une
valeur scalaire, sauf indication ci-dessous. Les opérateurs `equal`,
`not_equal`, `greater_than`, `greater_than_or_equal`, `less_than` et
`less_than_or_equal` sont aussi reconnus comme alias de leurs formes abrégées.
Il n'existe pas actuellement d'opérateur `is_null` ou `not_null`; comparer un
champ à `null` n'est pas pris en charge.

## Opérateurs SQL effectivement utilisables

| Type | Opérateurs utilisables dans la route |
| --- | --- |
| `text` | `eq`, `ne`, `contains`, `starts_with`, `ends_with` |
| `number` | `eq`, `ne`, `gt`, `gte`, `lt`, `lte` |
| `decimal` | Aucun actuellement |
| `boolean` | `eq`, `ne` |
| `date` | `eq`, `ne`, `gt`, `gte`, `lt`, `lte` |
| `date_time` | `eq`, `ne`, `gt`, `gte`, `lt`, `lte` |
| `select` | `eq`, `ne`, `in`, `contains` |
| `multi_select` | `eq`, `ne`, `contains`, `in` |
| `json` | Aucun actuellement |
| `relation` | `eq`, `ne`, `in`, ou filtre imbriqué |
| `relation_multiple` | `contains`, `in`, ou filtre imbriqué |
| `uuid` | `eq`, `ne`, `in`, `contains`, `starts_with`, `ends_with` |
| `id` | `eq`, `ne`, `gt`, `gte`, `lt`, `lte`, `in`, `contains`, `starts_with`, `ends_with` |

Les opérateurs `in` n'acceptent pas actuellement tous les types pour lesquels
une branche SQL existe : ils sont notamment rejetés pour `text`, `number`,
`boolean`, `date` et `date_time`. `decimal` et `json` n'ont pas de générateur de
filtre SQL opérationnel.

## Sens précis des opérateurs

- Pour `text`, `contains`, `starts_with` et `ends_with` sont des recherches
  partielles insensibles à la casse. `eq` et `ne` sont des égalités SQL.
- Pour `select`, `contains` est une recherche partielle insensible à la casse
  sur la valeur texte de l'option. `in` vérifie si la valeur est dans le tableau
  transmis.
- Pour `multi_select`, `contains` vérifie la présence exacte d'une valeur dans
  le tableau JSONB. Un scalaire vérifie un élément; un tableau avec plusieurs
  éléments vérifie qu'ils sont tous présents. `eq` et `ne` comparent le tableau
  entier. `in` réussit lorsqu'au moins l'une des valeurs fournies est présente.
- Pour `relation`, `in` attend un tableau d'IDs positifs.
- Pour `relation_multiple`, `contains` attend un ID positif; `in` attend un
  tableau d'IDs positifs et réussit si au moins un ID est lié. Un tableau vide
  ne correspond à aucun enregistrement.
- Pour `uuid`, les comparaisons d'égalité et `in` attendent des UUID complets
  valides. Les recherches `contains`, `starts_with` et `ends_with` utilisent
  leur représentation texte.
- Pour `id`, les comparaisons numériques acceptent un entier; les recherches
  textuelles acceptent une chaîne ou un entier.

## Relations imbriquées

Pour chercher une ligne cible correspondant à un critère, imbriquez les
conditions sous le nom du champ de relation :

```json
{
  "client_id": {
    "nom_complet": { "contains": "alice" }
  }
}
```

Le filtre cible est restreint aux UUID de champs configurés dans
`relation_filter_fields` sur la table liée. Cette métadonnée est configurée via
`PUT /custom-tables/{table_uuid}/relation-metadata`; consultez
[Relations](relations.md).

- Pour `relation`, la recherche sélectionne l'unique ligne référencée par l'ID.
- Pour `relation_multiple`, le critère doit être satisfait par au moins une
  des lignes liées.
- Les filtres imbriqués sont pris en charge sur un seul niveau. Les relations
  contenues à leur tour dans le filtre imbriqué ne sont pas résolues.
- Les valeurs retournées dans les enregistrements restent des IDs; l'API ne
  développe pas automatiquement les enregistrements liés.

Un filtre direct de relation utilise un opérateur :

```json
{
  "client_id": { "eq": 42 }
}
```

## Exemple HTTP

Exemple `curl` avec encodage automatique du JSON de filtre :

```sh
curl --get 'https://api.example.test/custom-tables/<table_uuid>/records' \
  -H 'Authorization: Bearer <access-token>' \
  --data-urlencode '$filters={"$and":[{"actif":{"eq":true}},{"age":{"gte":18}}]}' \
  --data-urlencode 'offset=0' \
  --data-urlencode 'limit=50'
```

Un `$filters` qui n'est pas un JSON valide, un champ inconnu ou un opérateur
non pris en charge provoque une erreur `400 Bad Request`.
