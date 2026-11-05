use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum Sessions {
    Table,
    AccessToken,
    AccessTokenExpiresAt,
    RefreshToken,
    RefreshTokenHash,
    PreviousRefreshTokenHash,
}

const IDX_REFRESH_HASH: &str = "idx_sessions_refresh_token_hash";
const IDX_PREVIOUS_REFRESH_HASH: &str = "idx_sessions_previous_refresh_token_hash";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Les anciens tokens étaient stockés en clair : on invalide toutes les sessions.
        // C'est aussi nécessaire pour ajouter une colonne NOT NULL sans valeur par défaut.
        manager
            .get_connection()
            .execute_unprepared("DELETE FROM sessions")
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(Sessions::Table)
                    .drop_column(Sessions::AccessToken)
                    .drop_column(Sessions::AccessTokenExpiresAt)
                    .drop_column(Sessions::RefreshToken)
                    .add_column(ColumnDef::new(Sessions::RefreshTokenHash).string().not_null())
                    .add_column(ColumnDef::new(Sessions::PreviousRefreshTokenHash).string().null())
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .name(IDX_REFRESH_HASH)
                    .table(Sessions::Table)
                    .col(Sessions::RefreshTokenHash)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .name(IDX_PREVIOUS_REFRESH_HASH)
                    .table(Sessions::Table)
                    .col(Sessions::PreviousRefreshTokenHash)
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_index(
                Index::drop()
                    .name(IDX_PREVIOUS_REFRESH_HASH)
                    .table(Sessions::Table)
                    .to_owned(),
            )
            .await?;

        manager
            .drop_index(
                Index::drop()
                    .name(IDX_REFRESH_HASH)
                    .table(Sessions::Table)
                    .to_owned(),
            )
            .await?;

        // Les hashes ne peuvent pas redevenir des tokens : on vide la table
        // pour pouvoir recréer les colonnes NOT NULL.
        manager
            .get_connection()
            .execute_unprepared("DELETE FROM sessions")
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(Sessions::Table)
                    .drop_column(Sessions::RefreshTokenHash)
                    .drop_column(Sessions::PreviousRefreshTokenHash)
                    .add_column(ColumnDef::new(Sessions::AccessToken).string().not_null())
                    .add_column(
                        ColumnDef::new(Sessions::AccessTokenExpiresAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .add_column(ColumnDef::new(Sessions::RefreshToken).string().not_null())
                    .to_owned(),
            )
            .await?;

        Ok(())
    }
}