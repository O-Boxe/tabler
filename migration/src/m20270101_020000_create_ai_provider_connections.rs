use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum AiProviderConnections {
    Table,
    Uuid,
    ProviderId,
    Name,
    EncryptedSecret,
    Config,
    IsDefault,
    IsEnabled,
    CreatedAt,
    UpdatedAt,
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(
            Table::create()
                .table(AiProviderConnections::Table)
                .if_not_exists()
                .col(ColumnDef::new(AiProviderConnections::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(AiProviderConnections::ProviderId).string().not_null())
                .col(ColumnDef::new(AiProviderConnections::Name).string().not_null())
                .col(ColumnDef::new(AiProviderConnections::EncryptedSecret).text().not_null())
                .col(ColumnDef::new(AiProviderConnections::Config).json_binary().not_null().default("{}"))
                .col(ColumnDef::new(AiProviderConnections::IsDefault).boolean().not_null().default(false))
                .col(ColumnDef::new(AiProviderConnections::IsEnabled).boolean().not_null().default(true))
                .col(ColumnDef::new(AiProviderConnections::CreatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .col(ColumnDef::new(AiProviderConnections::UpdatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .to_owned(),
        ).await?;

        manager.create_index(
            Index::create()
                .name("idx_ai_provider_connections_provider")
                .table(AiProviderConnections::Table)
                .col(AiProviderConnections::ProviderId)
                .to_owned(),
        ).await?;

        // Preserve the existing single Gemini configuration as the first named connection.
        manager.get_connection().execute_unprepared(
            "INSERT INTO ai_provider_connections (uuid, provider_id, name, encrypted_secret, config, is_default, is_enabled) SELECT gen_random_uuid(), 'google-gemini', 'Gemini principal', encrypted_secret, config, TRUE, TRUE FROM integration_settings WHERE integration_id = 'google-gemini' AND encrypted_secret IS NOT NULL ON CONFLICT DO NOTHING"
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(AiProviderConnections::Table).if_exists().to_owned()).await
    }
}
