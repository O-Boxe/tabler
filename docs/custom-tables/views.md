# Vues d'enregistrement

Une vue décrit la mise en page de présentation des valeurs d'un enregistrement
pour une custom table. Une table peut avoir plusieurs vues indépendantes,
chacune avec un nom et son propre arbre de composants.

Le backend stocke et valide les définitions de vues. Il ne contient pas de
renderer frontend : le client lit `layout` et décide comment afficher chaque
composant.

## Routes

| Méthode | Route | Description |
| --- | --- | --- |
| `GET` | `/custom-tables/{table_uuid}/views` | Liste les vues de la table |
| `POST` | `/custom-tables/{table_uuid}/views` | Crée une vue |
| `GET` | `/custom-tables/{table_uuid}/views/{view_uuid}` | Lit une vue |
| `PUT` | `/custom-tables/{table_uuid}/views/{view_uuid}` | Modifie son nom et/ou sa mise en page |
| `DELETE` | `/custom-tables/{table_uuid}/views/{view_uuid}` | Supprime la vue |

Toutes ces routes sont privées. Chaque vue appartient à une seule table. Son
nom doit être non vide et unique au sein de cette table.

### Créer une vue

```http
POST /custom-tables/{table_uuid}/views
Content-Type: application/json

{
  "name": "Fiche principale",
  "layout": [
    {
      "type": "block_3",
      "children": [
        {
          "type": "field_value",
          "field_uuid": "<uuid-du-champ-nom>"
        },
        {
          "type": "field_value",
          "field_uuid": "<uuid-du-champ-email>"
        },
        {
          "type": "select_steps",
          "field_uuid": "<uuid-du-champ-statut>",
          "order": ["todo", "in_progress", "done"]
        }
      ]
    }
  ]
}
```

La réponse contient `uuid`, `table_uuid`, `name`, `layout`, `created_at` et
`updated_at`. `layout` est un tableau ordonné de composants racine. Il peut
être vide pendant la préparation d'une vue.

### Lire, modifier et supprimer

`GET` sur la route individuelle renvoie la définition sauvegardée. La liste
renvoie les vues de la table, triées par nom.

`PUT` accepte un objet partiel :

```json
{
  "name": "Fiche client",
  "layout": [
    {
      "type": "field_value",
      "field_uuid": "<uuid-du-champ-nom>"
    }
  ]
}
```

Quand `layout` est fourni, il remplace la mise en page précédente. Les
propriétés de composant inconnues et les références invalides sont refusées.
`DELETE` supprime uniquement la vue sélectionnée.

## Composants pris en charge

### Blocs à deux et trois enfants

`block_2` et `block_3` organisent respectivement exactement deux et trois
composants enfants. Les enfants peuvent être d'autres blocs ou des composants
liés à des champs :

```json
{
  "type": "block_2",
  "children": [
    { "type": "field_value", "field_uuid": "<uuid-champ-a>" },
    {
      "type": "block_3",
      "children": [
        { "type": "field_value", "field_uuid": "<uuid-champ-b>" },
        { "type": "field_value", "field_uuid": "<uuid-champ-c>" },
        { "type": "field_value", "field_uuid": "<uuid-champ-d>" }
      ]
    }
  ]
}
```

La validation est récursive. Un bloc avec un nombre d'enfants différent de
celui indiqué par son type est rejeté.

### Afficher la valeur d'un champ

`field_value` référence un champ de la même table par UUID :

```json
{
  "type": "field_value",
  "field_uuid": "<uuid-du-champ>"
}
```

Le composant générique ne restreint pas le type de champ. Il appartient au
renderer client de convertir la valeur JSON en présentation adaptée.

### Étapes liées à un champ `select`

`select_steps` est réservé aux champs de type `select`. `order` contient des
valeurs d'options dans l'ordre souhaité :

```json
{
  "type": "select_steps",
  "field_uuid": "<uuid-du-champ-statut>",
  "order": ["todo", "in_progress", "done"]
}
```

Les valeurs doivent exister dans `props.options` du champ, et ne peuvent pas
être répétées. Pour une option objet, la valeur comparée est sa propriété
`value`; pour une option chaîne, c'est la chaîne elle-même. La liste peut être
partielle, par exemple pour ne mettre en avant que certaines étapes.

## Validation et cycle de vie des champs

- Chaque `field_uuid` doit référencer un champ de la table propriétaire de la
  vue.
- `select_steps` échoue si le champ n'est pas de type `select` ou si une valeur
  ordonnée n'existe pas dans ses options.
- Les noms de vues sont uniques par table.
- Une modification des options ou du type d'un champ est refusée si elle rend
  invalide une vue sauvegardée qui le référence.
- La suppression d'un champ référencé est refusée. Il faut d'abord modifier ou
  supprimer les vues qui l'utilisent.
- La suppression d'une custom table supprime ses vues par cascade.

## Stockage

La migration SeaORM ajoute `custom_table_views` avec un UUID par vue, une clé
étrangère vers `custom_tables`, un nom, la mise en page JSONB et les dates de
création/modification. L'index unique `(table_uuid, name)` permet plusieurs
vues par table tout en empêchant les noms identiques dans une même table.

Le contenu JSONB garde l'arbre de composants flexible; la validation
applicative garde les contraintes de structure et de compatibilité des champs.
