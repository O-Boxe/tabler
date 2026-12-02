# Tabler ERP - Tables dynamiques

Ce projet fournit un backend Rust avec Axum et SeaORM pour gérer un système de tables personnalisées (custom tables) inspiré d’un ERP.

Le cœur du système repose sur :
- une table de métadonnées `custom_tables` pour définir les objets métier
- une table de métadonnées `custom_table_fields` pour définir les champs de chaque objet
- un type Rust fort `FieldType` pour limiter les types autorisés (`text`, `number`, `decimal`, `boolean`, `date`, `datetime`, `select`, `multiselect`, `json`, `relation`)
- un système qui crée une veritable table sur base des infos d'une custom table

## Architecture rapide

```text
custom_tables
└── custom_table_fields
```

- `custom_tables` : définit un objet métier (ex. `clients`, `fournisseurs`, `contrats`)
- `custom_table_fields` : définit les colonnes de cet objet (nom, type, règles, props)

## Cas d’usage typiques

### 1. Gestion des clients

Créer une table `clients` avec des champs :
- `nom` : `text`
- `email` : `text`
- `age` : `number`
- `actif` : `boolean`
- `date_creation` : `date`
- `categorie` : `select`
- `tags` : `multiselect`

Exemple de création de table :

```http
POST /custom-tables
Content-Type: application/json

{
  "plural_name": "clients",
  "singular_name": "client",
  "symbol": "CL"
}
```

Exemple de création de champs :

```http
POST /custom-tables/{table_uuid}/fields
Content-Type: application/json

{
  "name": "nom",
  "field_type": "text",
  "is_required": true,
  "props": {
    "min_length": 2,
    "max_length": 120
  }
}
```

```http
POST /custom-tables/{table_uuid}/fields
Content-Type: application/json

{
  "name": "categorie",
  "field_type": "select",
  "is_required": true,
  "props": {
    "options": [
      { "value": "prospect", "label": "Prospect" },
      { "value": "client", "label": "Client" },
      { "value": "vip", "label": "VIP" }
    ]
  }
}
```

Ensuite, créer une ligne métier :

```http
POST /custom-tables/{table_uuid}/records
Content-Type: application/json

{
  "nom": "Alice Martin",
  "email": "alice@example.com",
  "age": 32,
  "actif": true,
  "date_creation": "2026-11-04",
  "categorie": "client",
  "tags": ["premium", "international"]
}
```

### 2. Gestion des produits

Table `produits` :
- `libelle` : `text`
- `prix` : `decimal`
- `stock` : `number`
- `disponible` : `boolean`
- `couleur` : `select`
- `attributs` : `json`

Exemple :

```http
POST /custom-tables
Content-Type: application/json

{
  "plural_name": "produits",
  "singular_name": "produit",
  "symbol": "PR"
}
```

```http
POST /custom-tables/{table_uuid}/records
Content-Type: application/json

{
  "libelle": "Ordinateur portable 14\"",
  "prix": 1299.99,
  "stock": 21,
  "disponible": true,
  "couleur": "noir",
  "attributs": {
    "marque": "Dell",
    "processeur": "i7",
    "ram": "16Go"
  }
}
```

### 3. Gestion des documents / contrats

Table `contrats` :
- `numero` : `text`
- `client_id` : `relation`
- `date_debut` : `date`
- `date_fin` : `date`
- `montant` : `decimal`
- `signature` : `json`

Le champ `relation` permet de pointer vers une autre table custom :

```http
POST /custom-tables/{table_uuid}/fields
Content-Type: application/json

{
  "name": "client_id",
  "field_type": "relation",
  "is_required": true,
  "props": {
    "table_uuid": "<uuid-de-la-table-clients>"
  }
}
```

## Types supportés

Le type `FieldType` couvre les cas usuels du métier :

- `text` : texte avec `min_length`, `max_length`
- `number` : entier ou numérique simple avec `min`, `max`
- `decimal` : type décimal, validation semblable à `number`
- `boolean` : booléen
- `date` : date ISO `YYYY-MM-DD`
- `datetime` : RFC3339
- `select` : liste de valeurs autorisées via `options`
- `multiselect` : tableau de valeurs depuis `options`
- `json` : payload JSON libre
- `relation` : référence vers une autre table via `table_uuid`

## Endpoints principaux

### Tables

```http
GET /custom-tables
POST /custom-tables
GET /custom-tables/{uuid}
PUT /custom-tables/{uuid}
DELETE /custom-tables/{uuid}
```

### Champs

```http
GET /custom-tables/{uuid}/fields
POST /custom-tables/{uuid}/fields
PUT /custom-fields/{field_uuid}
DELETE /custom-fields/{field_uuid}
```

### Lignes de données

```http
GET /custom-tables/{uuid}/records
POST /custom-tables/{uuid}/records
DELETE /custom-tables/{uuid}/records
GET /custom-tables/{uuid}/records/{record_uuid}
PUT /custom-tables/{uuid}/records/{record_uuid}
DELETE /custom-tables/{uuid}/records/{record_uuid}
DELETE /custom-tables/{uuid}/fields/{field_uuid}/values
```

`DELETE /custom-tables/{uuid}/records` supprime tous les enregistrements de la table sans réinitialiser la séquence des identifiants. `DELETE /custom-tables/{uuid}/fields/{field_uuid}/values` met à `NULL` toutes les valeurs d’un champ facultatif ; la requête est refusée pour un champ obligatoire ou le champ `id`.

## Système de filtres

Les enregistrements des tables dynamiques peuvent être filtrés via un objet JSON envoyé au endpoint de listing.

Le format attendu est le suivant :

```json
{
  "$filters": {
    "$and": [
      { "status": { "eq": "active" } },
      { "age": { "gte": 18 } },
      { "email": { "contains": "example" } }
    ]
  }
}
```

Ou plus simplement :

```json
{
  "status": { "eq": "active" },
  "age": { "gte": 18 }
}
```

### Opérateurs supportés

Les filtres sont construits en SQL par le type du champ. Le tableau ci-dessous décrit les opérateurs actuellement implémentés pour les requêtes SQL :

| Type de champ | Opérateurs SQL |
| --- | --- |
| `text` | `eq`, `ne`, `contains`, `starts_with`, `ends_with` |
| `number` | `eq`, `ne`, `gt`, `gte`, `lt`, `lte` |
| `decimal` | Aucun pour le moment |
| `boolean` | `eq`, `ne` |
| `date` | `eq`, `ne`, `gt`, `gte`, `lt`, `lte` |
| `datetime` | `eq`, `ne`, `gt`, `gte`, `lt`, `lte` |
| `select` | `eq`, `ne`, `in`, `contains` |
| `multiselect` | `eq`, `ne`, `contains`, `in` |
| `relation` | `eq`, `ne`, `in` |
| `uuid` | `eq`, `ne`, `in`, `contains`, `starts_with`, `ends_with` |
| `id` | `eq`, `ne`, `gt`, `gte`, `lt`, `lte`, `in`, `contains`, `starts_with`, `ends_with` |
| `json` | Aucun pour le moment |

`in` attend un tableau de valeurs. Les autres opérateurs attendent une seule valeur. Les comparaisons `contains`, `starts_with` et `ends_with` sur `text`, `select`, `uuid` et `id` sont insensibles à la casse. Pour `multiselect`, `contains` vérifie la présence exacte d’une valeur dans le tableau JSONB ; ce n’est pas une recherche partielle dans le texte d’une option.

`in` fonctionne actuellement pour `select`, `multiselect`, `relation`, `uuid` et `id`. Bien que des branches SQL existent aussi pour `text`, `number`, `boolean`, `date` et `datetime`, leur validation attend une valeur simple avant d’atteindre ces branches ; elles rejettent donc les tableaux `in`.

Les champs `decimal` et `json` sont actuellement exclus des filtres SQL, même si certaines comparaisons peuvent exister dans d’autres parties du système.

### Combinaisons

Le système accepte aussi les filtres combinés :

```json
{
  "$filters": {
    "$or": [
      { "categorie": { "eq": "vip" } },
      { "$and": [
        { "actif": { "eq": true } },
        { "age": { "gte": 25 } }
      ] }
    ]
  }
}
```

### Exemple de requête HTTP

```http
GET /custom-tables/{table_uuid}/records?$filters={"$and":[{"status":{"eq":"active"}},{"age":{"gte":18}}]}
```

Ou, via le body/JSON de l’API si votre route le supporte :

```json
{
  "$filters": {
    "$and": [
      { "nom": { "contains": "alice" } },
      { "actif": { "eq": true } }
    ]
  }
}
```

### Implémentation technique

Les filtres sont appliqués au niveau de la requête PostgreSQL sur les champs, et non après récupération de toutes les lignes en mémoire.

Exemple de condition générée côté base :

```sql
t.age >= 18
```

ou :

```sql
LOWER(t.name) LIKE '%alice%'
```

Cela permet de garder la logique métier dans les fichiers de type (`text.rs`, `number.rs`, `date.rs`, etc.) tout en appliquant la condition directement dans PostgreSQL.

## Règles de validation intégrées

La validation des champs est faite au niveau métier avec les hooks de cycle de vie :
- avant création
- après création
- avant mise à jour
- après mise à jour
- avant suppression
- après suppression

Cela permet de sécuriser les règles métier sur chaque type et de garantir qu’un champ ne reçoit pas une valeur incompatible.

## Exemple complet de flux

1. Créer une table `clients`
2. Ajouter les champs `nom`, `email`, `categorie`, `actif`
3. Vérifier la validation des props (`select.options`, `min_length`, etc.)
4. Insérer une ligne dans `custom_table_records`
5. Récupérer les lignes via `/custom-tables/{uuid}/records`
6. Modifier ou supprimer une ligne dynamiquement
