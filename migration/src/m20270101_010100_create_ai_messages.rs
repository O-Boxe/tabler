use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(Table::create().table(Messages::Table).if_not_exists()
            .col(ColumnDef::new(Messages::Uuid).uuid().not_null().primary_key())
            .col(ColumnDef::new(Messages::ConversationUuid).uuid().not_null())
            .col(ColumnDef::new(Messages::ParentMessageUuid).uuid().null())
            .col(ColumnDef::new(Messages::Sequence).big_integer().not_null())
            .col(ColumnDef::new(Messages::Role).string().not_null())
            .col(ColumnDef::new(Messages::Content).json_binary().not_null().default(Expr::cust("'{}'::jsonb")))
            .col(ColumnDef::new(Messages::Status).string().not_null().default("completed"))
            .col(ColumnDef::new(Messages::ProviderId).string().null())
            .col(ColumnDef::new(Messages::ModelId).string().null())
            .col(ColumnDef::new(Messages::Metadata).json_binary().not_null().default(Expr::cust("'{}'::jsonb")))
            .col(ColumnDef::new(Messages::CreatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
            .col(ColumnDef::new(Messages::UpdatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
            .foreign_key(ForeignKey::create().name("fk_ai_messages_conversation").from(Messages::Table, Messages::ConversationUuid).to(Conversations::Table, Conversations::Uuid).on_delete(ForeignKeyAction::Cascade))
            .foreign_key(ForeignKey::create().name("fk_ai_messages_parent").from(Messages::Table, Messages::ParentMessageUuid).to(Messages::Table, Messages::Uuid).on_delete(ForeignKeyAction::SetNull))
            .to_owned()).await?;
        manager.create_index(Index::create().name("uq_ai_messages_conversation_sequence").table(Messages::Table).col(Messages::ConversationUuid).col(Messages::Sequence).unique().to_owned()).await?;
        manager.create_index(Index::create().name("idx_ai_messages_conversation_created").table(Messages::Table).col(Messages::ConversationUuid).col(Messages::CreatedAt).to_owned()).await
    }
    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(Messages::Table).if_exists().to_owned()).await
    }
}
#[derive(DeriveIden)]
enum Messages { Table, Uuid, ConversationUuid, ParentMessageUuid, Sequence, Role, Content, Status, ProviderId, ModelId, Metadata, CreatedAt, UpdatedAt }
#[derive(DeriveIden)]
enum Conversations { Table, Uuid }
