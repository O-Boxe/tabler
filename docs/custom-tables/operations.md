# Configuration, migrations et lancement

## PostgreSQL

L'application utilise PostgreSQL via SeaORM. Configurez `DATABASE_URL` pour
pointer vers la base de données utilisée par l'API et par les migrations :

```text
postgres://<user>:<password>@<host>:5432/<database>
```

Le serveur exige également `JWT_SECRET`. Au démarrage, il charge les variables
du fichier `.env` s'il est présent, puis se connecte à PostgreSQL.

Exemple PowerShell depuis la racine du dépôt :

```powershell
$env:DATABASE_URL = "postgres://user:password@localhost:5432/tabler"
$env:JWT_SECRET = "<secret-de-session>"
cargo run
```

Le serveur écoute actuellement sur `http://127.0.0.1:3000`.

## Migrations SeaORM

Les migrations versionnent le schéma commun du service, notamment les tables
de métadonnées des custom tables et l'index de liens `relation_multiple`.
Elles sont dans `migration/src/` et enregistrées dans
`migration/src/lib.rs`.

Depuis la racine, définissez la connexion puis appliquez toutes les migrations
qui ne l'ont pas encore été :

```powershell
$env:DATABASE_URL = "postgres://user:password@localhost:5432/tabler"
cargo run --manifest-path migration/Cargo.toml -- up
```

Pour consulter leur état :

```powershell
cargo run --manifest-path migration/Cargo.toml -- status
```

Appliquez les migrations avant de lancer les routes qui dépendent du schéma
correspondant. Par exemple, `relation_multiple` nécessite la table
`relation_multiple_values` et ses index. Les vues d'enregistrement nécessitent
la table `custom_table_views`.

Les custom tables créées par l'API sont différentes des migrations :

- les migrations modifient le schéma commun du service;
- la création ou la modification d'une custom table ajoute ou modifie
  dynamiquement sa table PostgreSQL et ses colonnes via les routes de l'API.

Ne modifiez pas manuellement le schéma physique d'une custom table sans mettre
à jour également ses métadonnées.

## Authentification API

Les routes de custom tables sont privées. `POST /auth/login` est une route
publique qui reçoit :

```json
{
  "email": "utilisateur@example.test",
  "password": "<mot-de-passe>"
}
```

Une connexion réussie renvoie `204 No Content` et définit les cookies
`access_token` et `refresh_token`. Le cookie d'accès est envoyé sur les routes
de custom tables; le cookie de rafraîchissement est utilisé par les routes
`/auth/refresh` et `/auth/logout`.

Le middleware accepte aussi le header `Authorization: Bearer <access-token>`.
Les valeurs de cookie sont `HttpOnly`; les clients navigateur n'ont pas besoin
de les lire côté JavaScript.
