# Relations entre custom tables

Les champs `relation` et `relation_multiple` référencent une custom table cible
via `props.table_uuid`. Les réponses d'enregistrements contiennent des IDs,
pas les objets liés développés.

## Configuration des champs

```json
{
  "name": "client_id",
  "field_type": "relation",
  "props": {
    "table_uuid": "<uuid-de-la-table-clients>"
  }
}
```

Pour une liste de lignes liées, utilisez `field_type: "relation_multiple"` avec
la même propriété `table_uuid`.

### Relation simple (`relation`)

Une relation simple stocke un seul ID d'enregistrement positif dans une
colonne `BIGINT`. À la création ou mise à jour, la valeur attendue est un entier
positif ou `null` si le type accepte la valeur nulle.

```json
{
  "client_id": 42
}
```

Un champ `relation` n'accepte pas un objet d'enregistrement. La validation
vérifie la forme positive de l'ID mais ne vérifie pas actuellement l'existence
de la ligne cible. Il n'y a pas de contrainte de clé étrangère entre la colonne
et la table physique cible.

### Relation multiple (`relation_multiple`)

La valeur stockée et renvoyée est un tableau ordonné d'IDs :

```json
{
  "contacts": [42, 57]
}
```

Les IDs doivent être des entiers positifs et sans doublons. Les IDs fournis
directement doivent exister dans la table cible. La liste vide signifie
« aucun lien »; `null` est également accepté par le type.

Les props peuvent aussi activer `line_management` pour décrire un affichage en
lignes avec plusieurs colonnes, des champs empilés et des champs masqués
visuellement (`hidden: true`), avec la possibilité de masquer les libellés de
colonnes et de champs. Chaque champ configuré doit appartenir à la table cible.
Le format complet est documenté dans
[Types de champs](field-types.md#types-de-relation).

## Créer et modifier des lignes liées en ligne

Lors d'une création ou d'une mise à jour de l'enregistrement parent, chaque
élément de `relation_multiple` peut être :

1. un ID entier positif : lier une ligne existante;
2. un objet sans `id` : créer une ligne cible, puis la lier;
3. un objet avec `id` : modifier partiellement une ligne cible déjà liée, puis
   conserver ce lien.

Exemple complet :

```json
{
  "label": "Projet A",
  "contacts": [
    42,
    {
      "nom": "Charlie Martin",
      "email": "charlie@example.test"
    },
    {
      "id": 57,
      "nom": "Robert Martin"
    }
  ]
}
```

Le payload doit fournir les noms normalisés des champs de la table cible.
L'objet avec `id` ne met à jour que les champs présents dans l'objet. L'ID doit
déjà figurer dans la valeur actuelle de ce même champ relation multiple lors
d'une mise à jour du parent. Un objet avec `id` n'est donc pas un autre moyen
d'ajouter un lien existant : utilisez l'ID nu pour cela.

À la création d'un parent, aucun enregistrement n'est encore lié; les objets
avec `id` sont donc refusés. Envoyez un ID nu pour lier une ligne préexistante.

La réponse du parent continue de contenir seulement les IDs résolus :

```json
{
  "id": 10,
  "table_uuid": "<uuid-table-parent>",
  "values": {
    "id": 10,
    "label": "Projet A",
    "contacts": [42, 58, 57]
  }
}
```

## Remplacement de la liste et transactions

Lorsqu'un champ `relation_multiple` est présent dans un `PUT`, la liste fournie
remplace tous les liens précédents :

- les liens omis sont retirés;
- une liste vide enlève tous les liens;
- un champ omis du payload parent reste inchangé.

La création ou mise à jour du parent et toutes les créations/mises à jour
imbriquées réutilisent une même transaction SQL. Si une validation ou une
opération imbriquée échoue, l'ensemble est annulé : aucun parent ni enfant
partiel n'est conservé.

Quand `line_management.enabled` vaut `true`, une mise à jour remplace aussi
les lignes liées : tout ID présent auparavant mais absent de la nouvelle liste
est supprimé de la table cible, dans la même transaction que la mise à jour du
parent. La suppression passe par le traitement normal de suppression de
l'enregistrement; ses propres relations multiples avec `line_management`
activé sont également supprimées récursivement. Toute la cascade reste dans la
même transaction. Ce mode convient aux lignes possédées par le parent, pas aux
enregistrements partagés.

Les valeurs ordonnées sont conservées dans la colonne `JSONB`. Les liens de
recherche sont également indexés dans `relation_multiple_values`; les deux
représentations sont mises à jour ensemble. La migration SeaORM ajoute cette
table de liens, ses index et une clé étrangère en cascade vers le champ
relation_multiple.

## Métadonnées d'affichage et de filtre

La route suivante met à jour les deux propriétés de métadonnées de la table :

```http
PUT /custom-tables/{table_uuid}/relation-metadata
Content-Type: application/json

{
  "relation_display_fields": [
    ["<uuid-champ-prenom>", "<uuid-champ-nom>"],
    ["<uuid-champ-email>"]
  ],
  "relation_filter_fields": [
    "<uuid-champ-prenom>",
    "<uuid-champ-email>"
  ]
}
```

- `relation_display_fields` est un tableau de groupes de UUID de champs. Chaque
  sous-tableau décrit un groupe ordonné de champs d'affichage.
- `relation_filter_fields` est la liste des UUID de champs autorisés dans les
  filtres relationnels imbriqués.
- Les deux propriétés sont requises dans la requête. Utilisez `null` pour
  effacer l'une ou l'autre.
- Chaque UUID fourni doit appartenir à la table concernée.

Exemple pour effacer les deux valeurs :

```json
{
  "relation_display_fields": null,
  "relation_filter_fields": null
}
```

`relation_filter_fields` est utilisé par le filtrage SQL des relations. Les
valeurs relationnelles de l'API ne sont pas automatiquement transformées en
textes d'affichage.

## Nettoyage des liens et limite de suppression

- La suppression d'un champ `relation_multiple` supprime ses liens indexés.
- La suppression d'un enregistrement parent enlève ses liens sortants.
- Le vidage d'un champ relation multiple supprime aussi ses liens indexés.
- La suppression d'une table supprime ses champs; la clé étrangère de la table
  de liens supprime les liens associés à ces champs.

Les relations ne définissent pas de clé étrangère vers les enregistrements de
la table cible. La suppression d'une ligne cible ne supprime donc pas
automatiquement les IDs qui la référencent dans les autres tables. Il faut
gérer cette cohérence au niveau métier si elle est requise.
