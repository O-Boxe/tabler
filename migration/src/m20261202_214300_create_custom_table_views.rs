use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum CustomTableViews {
    Table,
    Uuid,
    TableUuid,
    Name,
    Layout,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum CustomTables {
    Table,
    Uuid,
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(CustomTableViews::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(CustomTableViews::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(CustomTableViews::TableUuid)
                            .uuid()
                            .not_null(),
                    )
                    .col(ColumnDef::new(CustomTableViews::Name).string().not_null())
                    .col(
                        ColumnDef::new(CustomTableViews::Layout)
                            .json_binary()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(CustomTableViews::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(CustomTableViews::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_custom_table_views_table")
                            .from(CustomTableViews::Table, CustomTableViews::TableUuid)
                            .to(CustomTables::Table, CustomTables::Uuid)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_custom_table_views_table_name")
                    .table(CustomTableViews::Table)
                    .col(CustomTableViews::TableUuid)
                    .col(CustomTableViews::Name)
                    .unique()
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(CustomTableViews::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}
