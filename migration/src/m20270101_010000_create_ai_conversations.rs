use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(Table::create().table(Conversations::Table).if_not_exists()
            .col(ColumnDef::new(Conversations::Uuid).uuid().not_null().primary_key())
            .col(ColumnDef::new(Conversations::UserId).integer().not_null())
            .col(ColumnDef::new(Conversations::Title).string().not_null().default("Nouvelle discussion"))
            .col(ColumnDef::new(Conversations::Status).string().not_null().default("active"))
            .col(ColumnDef::new(Conversations::ProviderId).string().null())
            .col(ColumnDef::new(Conversations::ModelId).string().null())
            .col(ColumnDef::new(Conversations::SystemInstruction).json_binary().null())
            .col(ColumnDef::new(Conversations::GenerationConfig).json_binary().not_null().default(Expr::cust("'{}'::jsonb")))
            .col(ColumnDef::new(Conversations::Metadata).json_binary().not_null().default(Expr::cust("'{}'::jsonb")))
            .col(ColumnDef::new(Conversations::CreatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
            .col(ColumnDef::new(Conversations::UpdatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
            .col(ColumnDef::new(Conversations::DeletedAt).timestamp_with_time_zone().null())
            .foreign_key(ForeignKey::create().name("fk_ai_conversations_user").from(Conversations::Table, Conversations::UserId).to(Users::Table, Users::Id).on_delete(ForeignKeyAction::Cascade))
            .to_owned()).await?;
        manager.create_index(Index::create().name("idx_ai_conversations_user_updated").table(Conversations::Table).col(Conversations::UserId).col(Conversations::UpdatedAt).to_owned()).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(Conversations::Table).if_exists().to_owned()).await
    }
}

#[derive(DeriveIden)]
enum Conversations { Table, Uuid, UserId, Title, Status, ProviderId, ModelId, SystemInstruction, GenerationConfig, Metadata, CreatedAt, UpdatedAt, DeletedAt }
#[derive(DeriveIden)]
enum Users { Table, Id }
