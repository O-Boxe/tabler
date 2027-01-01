use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(Table::create().table(ToolCalls::Table).if_not_exists()
            .col(ColumnDef::new(ToolCalls::Uuid).uuid().not_null().primary_key())
            .col(ColumnDef::new(ToolCalls::GenerationUuid).uuid().not_null())
            .col(ColumnDef::new(ToolCalls::MessageUuid).uuid().null())
            .col(ColumnDef::new(ToolCalls::ToolName).string().not_null())
            .col(ColumnDef::new(ToolCalls::Arguments).json_binary().not_null().default(Expr::cust("'{}'::jsonb")))
            .col(ColumnDef::new(ToolCalls::Result).json_binary().null())
            .col(ColumnDef::new(ToolCalls::Status).string().not_null().default("pending"))
            .col(ColumnDef::new(ToolCalls::Error).text().null())
            .col(ColumnDef::new(ToolCalls::CreatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
            .col(ColumnDef::new(ToolCalls::CompletedAt).timestamp_with_time_zone().null())
            .foreign_key(ForeignKey::create().name("fk_ai_tool_calls_generation").from(ToolCalls::Table, ToolCalls::GenerationUuid).to(Generations::Table, Generations::Uuid).on_delete(ForeignKeyAction::Cascade))
            .foreign_key(ForeignKey::create().name("fk_ai_tool_calls_message").from(ToolCalls::Table, ToolCalls::MessageUuid).to(Messages::Table, Messages::Uuid).on_delete(ForeignKeyAction::SetNull))
            .to_owned()).await?;
        manager.create_index(Index::create().name("idx_ai_tool_calls_generation").table(ToolCalls::Table).col(ToolCalls::GenerationUuid).to_owned()).await
    }
    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(ToolCalls::Table).if_exists().to_owned()).await
    }
}
#[derive(DeriveIden)]
enum ToolCalls { Table, Uuid, GenerationUuid, MessageUuid, ToolName, Arguments, Result, Status, Error, CreatedAt, CompletedAt }
#[derive(DeriveIden)]
enum Generations { Table, Uuid }
#[derive(DeriveIden)]
enum Messages { Table, Uuid }
