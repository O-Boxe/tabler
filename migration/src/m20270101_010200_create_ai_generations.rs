use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(Table::create().table(Generations::Table).if_not_exists()
            .col(ColumnDef::new(Generations::Uuid).uuid().not_null().primary_key())
            .col(ColumnDef::new(Generations::ConversationUuid).uuid().not_null())
            .col(ColumnDef::new(Generations::AssistantMessageUuid).uuid().null())
            .col(ColumnDef::new(Generations::ProviderId).string().not_null())
            .col(ColumnDef::new(Generations::ModelId).string().not_null())
            .col(ColumnDef::new(Generations::Status).string().not_null().default("pending"))
            .col(ColumnDef::new(Generations::InputTokens).big_integer().null())
            .col(ColumnDef::new(Generations::OutputTokens).big_integer().null())
            .col(ColumnDef::new(Generations::TotalTokens).big_integer().null())
            .col(ColumnDef::new(Generations::DurationMs).big_integer().null())
            .col(ColumnDef::new(Generations::FinishReason).string().null())
            .col(ColumnDef::new(Generations::ProviderResponse).json_binary().null())
            .col(ColumnDef::new(Generations::Error).text().null())
            .col(ColumnDef::new(Generations::CreatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
            .col(ColumnDef::new(Generations::CompletedAt).timestamp_with_time_zone().null())
            .foreign_key(ForeignKey::create().name("fk_ai_generations_conversation").from(Generations::Table, Generations::ConversationUuid).to(Conversations::Table, Conversations::Uuid).on_delete(ForeignKeyAction::Cascade))
            .foreign_key(ForeignKey::create().name("fk_ai_generations_message").from(Generations::Table, Generations::AssistantMessageUuid).to(Messages::Table, Messages::Uuid).on_delete(ForeignKeyAction::SetNull))
            .to_owned()).await?;
        manager.create_index(Index::create().name("idx_ai_generations_conversation_created").table(Generations::Table).col(Generations::ConversationUuid).col(Generations::CreatedAt).to_owned()).await
    }
    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(Generations::Table).if_exists().to_owned()).await
    }
}
#[derive(DeriveIden)]
enum Generations { Table, Uuid, ConversationUuid, AssistantMessageUuid, ProviderId, ModelId, Status, InputTokens, OutputTokens, TotalTokens, DurationMs, FinishReason, ProviderResponse, Error, CreatedAt, CompletedAt }
#[derive(DeriveIden)]
enum Conversations { Table, Uuid }
#[derive(DeriveIden)]
enum Messages { Table, Uuid }
