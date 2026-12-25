use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(ImportedCustomTables::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(ImportedCustomTables::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(ImportedCustomTables::ModuleUuid).uuid().not_null())
                    .col(ColumnDef::new(ImportedCustomTables::OriginalTableUuid).uuid().not_null())
                    .col(ColumnDef::new(ImportedCustomTables::CreatedTableUuid).uuid().not_null())
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(ImportedCustomTableFields::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(ImportedCustomTableFields::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(ImportedCustomTableFields::ModuleUuid).uuid().not_null())
                    .col(ColumnDef::new(ImportedCustomTableFields::OriginalFieldUuid).uuid().not_null())
                    .col(ColumnDef::new(ImportedCustomTableFields::CreatedFieldUuid).uuid().not_null())
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_imported_custom_tables_module_uuid")
                    .table(ImportedCustomTables::Table)
                    .col(ImportedCustomTables::ModuleUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("uq_imported_custom_tables_module_original")
                    .table(ImportedCustomTables::Table)
                    .col(ImportedCustomTables::ModuleUuid)
                    .col(ImportedCustomTables::OriginalTableUuid)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_imported_custom_table_fields_module_uuid")
                    .table(ImportedCustomTableFields::Table)
                    .col(ImportedCustomTableFields::ModuleUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("uq_imported_custom_table_fields_module_original")
                    .table(ImportedCustomTableFields::Table)
                    .col(ImportedCustomTableFields::ModuleUuid)
                    .col(ImportedCustomTableFields::OriginalFieldUuid)
                    .unique()
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(ImportedCustomTableFields::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await?;

        manager
            .drop_table(
                Table::drop()
                    .table(ImportedCustomTables::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum ImportedCustomTables {
    Table,
    Uuid,
    ModuleUuid,
    OriginalTableUuid,
    CreatedTableUuid,
}

#[derive(DeriveIden)]
enum ImportedCustomTableFields {
    Table,
    Uuid,
    ModuleUuid,
    OriginalFieldUuid,
    CreatedFieldUuid,
}
