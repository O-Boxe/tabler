# Tabler ERP

Backend Rust avec Axum et SeaORM, utilisant PostgreSQL pour gérer des tables
métier personnalisables.

Les custom tables possèdent des métadonnées (tables, champs, règles et
configuration des relations) ainsi qu'une table PostgreSQL dédiée pour leurs
enregistrements. Les migrations sont gérées par SeaORM.

## Dépôt associé

Ce backend est conçu pour fonctionner avec le dépôt frontend du projet.

- **Frontend :** [tabler-app](https://github.com/O-Boxe/tabler-app)

## Get started

Cette section décrit le démarrage du backend en local après avoir cloné le
dépôt.

### Prérequis

Installez les outils suivants :

- **Rust** et Cargo (toolchain stable ; Rust 1.85 ou supérieur est requis par
  le projet de migrations).
- **SeaORM CLI** pour exécuter les migrations.
- **Docker** avec le plugin **Docker Compose**.
- **Git**.

Vérifiez les installations :

```bash
rustc --version
cargo --version
docker --version
docker compose version
sea-orm-cli --version
```

Si SeaORM CLI n'est pas encore installé :

```bash
cargo install sea-orm-cli
```

### 1. Cloner le dépôt

```bash
git clone https://github.com/O-Boxe/tabler.git
cd tabler
```

### 2. Démarrer PostgreSQL avec Docker

Le fichier `compose.yml` fourni démarre PostgreSQL 18 et expose le port
`5432` sur la machine hôte.

```bash
docker compose up -d
```

Vérifiez que le conteneur est démarré :

```bash
docker compose ps
```

La configuration Docker par défaut est la suivante :

| Paramètre | Valeur |
| --- | --- |
| Host | `localhost` |
| Port | `5432` |
| Database | `seaorm_api` |
| User | `postgres` |
| Password | `postgres` |

Ces identifiants sont prévus pour le développement local uniquement. Modifiez
le fichier `compose.yml` avant toute utilisation dans un environnement
accessible à d'autres personnes.

### 3. Configurer les variables d'environnement

À la racine du dépôt, créez un fichier `.env` :

```env
DATABASE_URL=postgres://postgres:postgres@localhost:5432/seaorm_api
JWT_SECRET=replace-with-a-long-random-secret
```

- `DATABASE_URL` indique à SeaORM où se trouve PostgreSQL.
- `JWT_SECRET` est utilisé pour signer les tokens d'authentification. Remplacez
  impérativement la valeur d'exemple par un secret aléatoire.

Vous pouvez générer un secret avec OpenSSL :

```bash
openssl rand -hex 32
```

Le fichier `.env` est ignoré par Git : ne commitez jamais vos secrets.

### 4. Appliquer les migrations

Depuis la racine du dépôt, avec le fichier `.env` configuré, exécutez :

```bash
sea-orm-cli migrate up
```

SeaORM CLI utilise le projet de migrations situé dans `./migration` et applique
les migrations en attente à la base indiquée par `DATABASE_URL`. Cette commande
doit être exécutée avant le premier lancement du serveur, puis à nouveau après
avoir récupéré des changements qui ajoutent des migrations.

Pour consulter l'état des migrations :

```bash
sea-orm-cli migrate status
```

Pour créer une nouvelle migration :

```bash
sea-orm-cli migrate generate nom_de_la_migration
```

### 5. Lancer l'API Rust

Toujours depuis la racine du dépôt :

```bash
cargo run
```

Cargo télécharge les dépendances et compile le projet lors du premier lancement.
Une fois démarrée, l'API écoute sur :

```text
http://127.0.0.1:3000
```

Le serveur doit notamment afficher les messages de connexion à PostgreSQL et
de démarrage de l'API.

### 6. Gérer le conteneur PostgreSQL

Pour arrêter le conteneur sans supprimer les données :

```bash
docker compose stop
```

Pour le redémarrer après un `stop` :

```bash
docker compose start
```

Pour vérifier son état :

```bash
docker compose ps
```

`docker compose up -d` reste la commande à utiliser au premier démarrage : elle
crée le conteneur si nécessaire puis le démarre. `start` ne fait que démarrer un
conteneur déjà créé. Pour supprimer les conteneurs et le réseau Compose, utilisez
`docker compose down` ; ajoutez `-v` uniquement si vous souhaitez aussi supprimer
le volume PostgreSQL et toutes les données locales.

## Documentation des custom tables

| Guide | Contenu |
| --- | --- |
| [Vue d'ensemble](docs/custom-tables/index.md) | Architecture, concepts et ordre conseillé |
| [API HTTP](docs/custom-tables/api.md) | Routes, schémas JSON, pagination, erreurs et exemples |
| [Types de champs](docs/custom-tables/field-types.md) | Types SQL, valeurs, options et validation |
| [Filtres](docs/custom-tables/filters.md) | Syntaxe, opérateurs effectifs et filtres relationnels |
| [Relations](docs/custom-tables/relations.md) | Métadonnées, payloads imbriqués et transactions |
| [Vues d'enregistrement](docs/custom-tables/views.md) | Vues multiples par table, composants imbriqués et étapes `select` |
| [Configuration et migrations](docs/custom-tables/operations.md) | Variables d'environnement, migrations SeaORM et lancement |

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
