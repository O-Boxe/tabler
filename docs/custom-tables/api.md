# API HTTP des custom tables

Les routes ci-dessous sont définies sans préfixe global dans l'application.
Elles nécessitent une session authentifiée. Le navigateur peut envoyer le cookie
`access_token`; pour un client non navigateur, le middleware accepte également
`Authorization: Bearer <access-token>`.

Les exemples utilisent `https://api.example.test` comme origine et des UUID
fictifs. Remplacez-les par les identifiants retournés par l'API.

## Tables

| Méthode | Route | Description |
| --- | --- | --- |
| `GET` | `/custom-tables` | Liste les tables |
| `GET` | `/custom-tables/{uuid}` | Lit une table |
| `POST` | `/custom-tables` | Crée une table et son champ `id` |
| `PUT` | `/custom-tables/{uuid}` | Modifie les propriétés de la table |
| `DELETE` | `/custom-tables/{uuid}` | Supprime la table |
| `PUT` | `/custom-tables/{uuid}/relation-metadata` | Remplace les métadonnées relationnelles |
| `GET` | `/custom-tables/{table_uuid}/views` | Liste les vues d'enregistrements |
| `POST` | `/custom-tables/{table_uuid}/views` | Crée une vue |
| `GET` | `/custom-tables/{table_uuid}/views/{view_uuid}` | Lit une vue |
| `PUT` | `/custom-tables/{table_uuid}/views/{view_uuid}` | Remplace partiellement le nom et/ou la mise en page |
| `DELETE` | `/custom-tables/{table_uuid}/views/{view_uuid}` | Supprime une vue |

Ajouter `?include=fields` aux deux routes `GET` pour inclure `custom_fields`.
Sans cette option, `custom_fields` vaut `null`.

### Créer une table

```http
POST /custom-tables
Content-Type: application/json

{
  "plural_name": "clients",
  "singular_name": "client",
  "symbol": "CL"
}
```

`plural_name`, `singular_name` et `symbol` sont des chaînes. Les deux premiers
ne peuvent pas être vides. Les noms normalisés et le `slug` sont calculés par
le serveur. La réponse contient notamment `uuid`, `plural_name`,
`singular_name`, `normalized_name`, `slug`, `symbol`, les métadonnées de
relation et les dates de création/modification.

La création ajoute automatiquement le champ `id`. Exemple de table retournée :

```json
{
  "uuid": "8b990d39-36cc-481d-893f-e3546bc15fbe",
  "plural_name": "clients",
  "singular_name": "client",
  "normalized_name": "clients",
  "slug": "clients",
  "symbol": "CL",
  "relation_display_fields": null,
  "relation_filter_fields": null,
  "custom_fields": null,
  "created_at": "2026-12-02T00:00:00Z",
  "updated_at": "2026-12-02T00:00:00Z"
}
```

Les vues sont associées à une table et plusieurs vues peuvent être créées pour
la même table. Leur structure est décrite dans le
[guide des vues d'enregistrement](views.md).

### Modifier ou supprimer une table

`PUT /custom-tables/{uuid}` accepte les propriétés partielles :

```json
{
  "plural_name": "organisations",
  "symbol": "ORG"
}
```

`DELETE /custom-tables/{uuid}` supprime les métadonnées et la table physique.

## Champs

| Méthode | Route | Description |
| --- | --- | --- |
| `GET` | `/custom-tables/{table_uuid}/fields` | Liste les champs |
| `POST` | `/custom-tables/{table_uuid}/fields` | Ajoute un champ |
| `PUT` | `/custom-fields/{field_uuid}` | Modifie un champ |
| `DELETE` | `/custom-fields/{field_uuid}` | Supprime un champ et sa colonne |

### Ajouter un champ

```http
POST /custom-tables/{table_uuid}/fields
Content-Type: application/json

{
  "name": "nom complet",
  "field_type": "text",
  "is_required": true,
  "is_unique": false,
  "props": {
    "min_length": 2,
    "max_length": 120
  }
}
```

| Propriété | Requise | Valeur par défaut / règle |
| --- | --- | --- |
| `name` | oui | Nom affiché; ne doit pas être vide |
| `normalized_name` | non | Calculé depuis `name` si absent |
| `field_type` | non | `text` |
| `is_required` | non | `false` |
| `is_unique` | non | `false` |
| `props` | non | `{}` |

La réponse contient `uuid`, `table_uuid`, `name`, `normalized_name`,
`field_type`, `is_required`, `is_unique`, `props`, `created_at` et `updated_at`.
Les propriétés spécifiques aux types sont décrites dans le
[guide des types](field-types.md).

### Modifier et supprimer un champ

`PUT /custom-fields/{field_uuid}` accepte les propriétés partielles parmi
`name`, `field_type`, `is_required`, `is_unique` et `props`.

- Le champ `id` ne peut pas être renommé, supprimé ou converti vers un autre
  type.
- `relation_multiple` ne peut pas être converti depuis ou vers un autre type.
- Passer un champ à `is_required: true` est refusé si des enregistrements
  existants ont une valeur manquante pour ce champ.
- La suppression enlève la métadonnée et la colonne physique. Pour
  `relation_multiple`, ses liens indexés sont également supprimés.

## Enregistrements

| Méthode | Route | Description |
| --- | --- | --- |
| `GET` | `/custom-tables/{table_uuid}/records` | Liste avec filtres et pagination |
| `POST` | `/custom-tables/{table_uuid}/records` | Crée un enregistrement |
| `GET` | `/custom-tables/{table_uuid}/records/{record_id}` | Lit un enregistrement |
| `PUT` | `/custom-tables/{table_uuid}/records/{record_id}` | Modifie un enregistrement |
| `DELETE` | `/custom-tables/{table_uuid}/records/{record_id}` | Supprime un enregistrement |
| `DELETE` | `/custom-tables/{table_uuid}/records` | Supprime tous les enregistrements |
| `DELETE` | `/custom-tables/{table_uuid}/fields/{field_uuid}/values` | Vide un champ facultatif |

### Créer un enregistrement

```http
POST /custom-tables/{table_uuid}/records
Content-Type: application/json

{
  "nom_complet": "Alice Martin",
  "email": "alice@example.test",
  "age": 32,
  "actif": true
}
```

Le payload est un objet JSON dont les clés correspondent aux noms normalisés
des champs. Tous les champs obligatoires doivent être fournis. Le champ `id`
est généré par PostgreSQL; il ne faut pas l'inclure.

Un champ facultatif omis est laissé à `NULL` lors d'une création et inchangé
lors d'une mise à jour. Le comportement d'une valeur explicitement `null`
dépend du type; pour vider en masse un champ facultatif, utilisez la route
`.../fields/{field_uuid}/values`.

### Lire et modifier un enregistrement

La réponse individuelle a cette forme :

```json
{
  "id": 42,
  "table_uuid": "8b990d39-36cc-481d-893f-e3546bc15fbe",
  "values": {
    "id": 42,
    "nom_complet": "Alice Martin",
    "email": "alice@example.test",
    "age": 32,
    "actif": true
  }
}
```

`PUT` est une mise à jour partielle : les champs absents restent inchangés.
Les champs `id` ne peuvent pas être mis à jour.

### Liste, total et pagination

La liste est ordonnée par `id` décroissant. Les paramètres sont facultatifs :

| Paramètre | Type | Effet |
| --- | --- | --- |
| `offset` | entier positif ou nul | Nombre de lignes à ignorer |
| `limit` | entier positif ou nul | Nombre maximal de lignes retournées |
| `$filters` | objet JSON encodé dans la query string | Filtre SQL; voir le [guide des filtres](filters.md) |

La réponse contient la page demandée et `total`, qui est le nombre total de
résultats correspondant au filtre avant pagination :

```json
{
  "records": [
    {
      "id": 42,
      "table_uuid": "8b990d39-36cc-481d-893f-e3546bc15fbe",
      "values": {
        "id": 42,
        "nom_complet": "Alice Martin"
      }
    }
  ],
  "total": 1
}
```

Exemple avec `curl` :

```sh
curl --get 'https://api.example.test/custom-tables/<table_uuid>/records' \
  -H 'Authorization: Bearer <access-token>' \
  --data-urlencode 'offset=0' \
  --data-urlencode 'limit=20' \
  --data-urlencode '$filters={"actif":{"eq":true}}'
```

Les options de filtre doivent être encodées comme paramètres de query string;
`curl --data-urlencode` s'en charge dans cet exemple.

### Suppressions et vidage

- `DELETE /custom-tables/{table_uuid}/records` supprime les lignes sans
  réinitialiser la séquence des IDs. Les liens sortants des champs
  `relation_multiple` sont supprimés aussi.
- `DELETE .../fields/{field_uuid}/values` met à `NULL` toutes les valeurs d'un
  champ facultatif. La requête est refusée pour un champ obligatoire ou `id`.
- La suppression d'un enregistrement supprime aussi ses liens sortants
  `relation_multiple`.
- Les routes de suppression renvoient un corps vide en cas de succès.

## Erreurs

Les erreurs sont sérialisées sous la forme :

```json
{ "error": "message explicatif" }
```

Les erreurs de validation (champ inconnu, valeur incorrecte, filtre invalide,
table introuvable, etc.) retournent `400 Bad Request`. Une requête sans session
valide retourne `401 Unauthorized`. Une erreur de base de données retourne
`500 Internal Server Error`.
