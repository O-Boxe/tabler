use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(
            Table::create()
                .table(CustomTableSavedViews::Table)
                .if_not_exists()
                .col(ColumnDef::new(CustomTableSavedViews::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(CustomTableSavedViews::TableUuid).uuid().not_null())
                .col(ColumnDef::new(CustomTableSavedViews::ViewType).string_len(64).not_null())
                .col(ColumnDef::new(CustomTableSavedViews::Name).string().not_null())
                .col(ColumnDef::new(CustomTableSavedViews::Config).json_binary().not_null().default(Expr::cust("'{}'::jsonb")))
                .col(ColumnDef::new(CustomTableSavedViews::CreatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .col(ColumnDef::new(CustomTableSavedViews::UpdatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .foreign_key(
                    ForeignKey::create()
                        .name("fk_custom_table_saved_views_table_uuid")
                        .from(CustomTableSavedViews::Table, CustomTableSavedViews::TableUuid)
                        .to(CustomTables::Table, CustomTables::Uuid)
                        .on_delete(ForeignKeyAction::Cascade)
                        .on_update(ForeignKeyAction::Cascade),
                )
                .to_owned(),
        ).await?;

        manager.create_index(
            Index::create()
                .if_not_exists()
                .name("idx_custom_table_saved_views_table_uuid")
                .table(CustomTableSavedViews::Table)
                .col(CustomTableSavedViews::TableUuid)
                .to_owned(),
        ).await?;

        manager.create_index(
            Index::create()
                .if_not_exists()
                .name("uq_custom_table_saved_views_table_name")
                .table(CustomTableSavedViews::Table)
                .col(CustomTableSavedViews::TableUuid)
                .col(CustomTableSavedViews::Name)
                .unique()
                .to_owned(),
        ).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(CustomTableSavedViews::Table).if_exists().to_owned()).await
    }
}

#[derive(DeriveIden)]
enum CustomTableSavedViews { Table, Uuid, TableUuid, ViewType, Name, Config, CreatedAt, UpdatedAt }

#[derive(DeriveIden)]
enum CustomTables { Table, Uuid }
