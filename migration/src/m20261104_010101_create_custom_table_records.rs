use sea_orm_migration::prelude::*;

pub struct Migration;

#[derive(DeriveIden)]
enum CustomTableRecords {
    Table,
    Uuid,
    TableUuid,
    Values,
    CreatedAt,
    UpdatedAt,
}

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261104_010101_create_custom_table_records"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(CustomTableRecords::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(CustomTableRecords::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(CustomTableRecords::TableUuid).uuid().not_null())
                    .col(ColumnDef::new(CustomTableRecords::Values).json_binary().not_null())
                    .col(
                        ColumnDef::new(CustomTableRecords::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .col(
                        ColumnDef::new(CustomTableRecords::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_custom_table_records_table")
                            .from(CustomTableRecords::Table, CustomTableRecords::TableUuid)
                            .to(crate::m20261104_002005_create_table_system::CustomTables::Table, crate::m20261104_002005_create_table_system::CustomTables::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_custom_table_records_table_uuid")
                    .table(CustomTableRecords::Table)
                    .col(CustomTableRecords::TableUuid)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(CustomTableRecords::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}
