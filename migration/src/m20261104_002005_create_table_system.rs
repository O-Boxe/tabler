use sea_orm_migration::prelude::*;

pub struct Migration;

#[derive(DeriveIden)]
enum CustomTables {
    Table,
    Uuid,
    PluralName,
    SingularName,
    NormalizedName,
    Slug,
    Symbol,
    UpdatedAt,
    CreatedAt,
}

#[derive(DeriveIden)]
enum CustomTableFields {
    Table,
    Uuid,
    TableUuid,
    Name,
    NormalizedName,
    Type,
    IsUnique,
    IsRequired,
    Props,
    UpdatedAt,
    CreatedAt,
}

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261104_002005_create_table_system"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(CustomTables::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(CustomTables::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(CustomTables::PluralName).string().not_null())
                    .col(ColumnDef::new(CustomTables::SingularName).string().not_null())
                    .col(ColumnDef::new(CustomTables::NormalizedName).string().not_null())
                    .col(ColumnDef::new(CustomTables::Slug).string().not_null().unique_key())
                    .col(ColumnDef::new(CustomTables::Symbol).string().not_null())
                    .col(
                        ColumnDef::new(CustomTables::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .col(
                        ColumnDef::new(CustomTables::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(CustomTableFields::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(CustomTableFields::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(CustomTableFields::TableUuid).uuid().not_null())
                    .col(ColumnDef::new(CustomTableFields::Name).string().not_null())
                    .col(ColumnDef::new(CustomTableFields::NormalizedName).string().not_null())
                    .col(ColumnDef::new(CustomTableFields::Type).string().not_null())
                    .col(ColumnDef::new(CustomTableFields::IsUnique).boolean().not_null().default(false))
                    .col(ColumnDef::new(CustomTableFields::IsRequired).boolean().not_null().default(false))
                    .col(ColumnDef::new(CustomTableFields::Props).json_binary().not_null())
                    .col(
                        ColumnDef::new(CustomTableFields::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .col(
                        ColumnDef::new(CustomTableFields::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_custom_table_fields_table")
                            .from(CustomTableFields::Table, CustomTableFields::TableUuid)
                            .to(CustomTables::Table, CustomTables::Uuid)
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
                    .name("idx_custom_tables_normalized_name")
                    .table(CustomTables::Table)
                    .col(CustomTables::NormalizedName)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_custom_table_fields_table_uuid")
                    .table(CustomTableFields::Table)
                    .col(CustomTableFields::TableUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_custom_table_fields_normalized_name")
                    .table(CustomTableFields::Table)
                    .col(CustomTableFields::NormalizedName)
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(CustomTableFields::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await?;

        manager
            .drop_table(
                Table::drop()
                    .table(CustomTables::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}
