use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum IntegrationSettings {
    Table,
    IntegrationId,
    EncryptedSecret,
    Config,
    CreatedAt,
    UpdatedAt,
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(
            Table::create()
                .table(IntegrationSettings::Table)
                .if_not_exists()
                .col(ColumnDef::new(IntegrationSettings::IntegrationId).string().not_null().primary_key())
                .col(ColumnDef::new(IntegrationSettings::EncryptedSecret).text().null())
                .col(ColumnDef::new(IntegrationSettings::Config).json_binary().not_null().default("{}"))
                .col(ColumnDef::new(IntegrationSettings::CreatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .col(ColumnDef::new(IntegrationSettings::UpdatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .to_owned(),
        ).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(IntegrationSettings::Table).if_exists().to_owned()).await
    }
}
