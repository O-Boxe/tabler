use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // One import record is created for each module already represented by
        // the legacy mappings, preserving their existing associations.
        manager
            .create_table(
                Table::create()
                    .table(ModuleImports::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(ModuleImports::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(ModuleImports::ModuleUuid).uuid().not_null())
                    .to_owned(),
            )
            .await?;

        manager
            .get_connection()
            .execute_unprepared(
                r#"
                INSERT INTO module_imports (uuid, module_uuid)
                SELECT gen_random_uuid(), legacy.module_uuid
                FROM (
                    SELECT module_uuid FROM imported_custom_tables
                    UNION
                    SELECT module_uuid FROM imported_custom_table_fields
                ) AS legacy
                "#,
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(ImportedCustomTables::Table)
                    .add_column(ColumnDef::new(ImportedCustomTables::ModuleImportUuid).uuid())
                    .to_owned(),
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(ImportedCustomTableFields::Table)
                    .add_column(ColumnDef::new(ImportedCustomTableFields::ModuleImportUuid).uuid())
                    .to_owned(),
            )
            .await?;

        manager
            .get_connection()
            .execute_unprepared(
                r#"
                UPDATE imported_custom_tables AS mappings
                SET module_import_uuid = imports.uuid
                FROM module_imports AS imports
                WHERE imports.module_uuid = mappings.module_uuid;

                UPDATE imported_custom_table_fields AS mappings
                SET module_import_uuid = imports.uuid
                FROM module_imports AS imports
                WHERE imports.module_uuid = mappings.module_uuid;
                "#,
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(ImportedCustomTables::Table)
                    .modify_column(
                        ColumnDef::new(ImportedCustomTables::ModuleImportUuid)
                            .uuid()
                            .not_null(),
                    )
                    .drop_column(ImportedCustomTables::ModuleUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(ImportedCustomTableFields::Table)
                    .modify_column(
                        ColumnDef::new(ImportedCustomTableFields::ModuleImportUuid)
                            .uuid()
                            .not_null(),
                    )
                    .drop_column(ImportedCustomTableFields::ModuleUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .rename_table(
                Table::rename()
                    .table(ImportedCustomTables::Table, ModuleImportedTables::Table)
                    .to_owned(),
            )
            .await?;

        manager
            .rename_table(
                Table::rename()
                    .table(
                        ImportedCustomTableFields::Table,
                        ModuleImportedFields::Table,
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .get_connection()
            .execute_unprepared(
                r#"
                ALTER TABLE module_imported_tables
                    ADD CONSTRAINT fk_module_imported_tables_import
                    FOREIGN KEY (module_import_uuid)
                    REFERENCES module_imports(uuid)
                    ON DELETE CASCADE;

                ALTER TABLE module_imported_fields
                    ADD CONSTRAINT fk_module_imported_fields_import
                    FOREIGN KEY (module_import_uuid)
                    REFERENCES module_imports(uuid)
                    ON DELETE CASCADE;

                CREATE INDEX idx_module_imports_module_uuid
                    ON module_imports(module_uuid);

                CREATE INDEX idx_module_imported_tables_import_uuid
                    ON module_imported_tables(module_import_uuid);

                CREATE UNIQUE INDEX uq_module_imported_tables_import_original
                    ON module_imported_tables(module_import_uuid, original_table_uuid);

                CREATE INDEX idx_module_imported_fields_import_uuid
                    ON module_imported_fields(module_import_uuid);

                CREATE UNIQUE INDEX uq_module_imported_fields_import_original
                    ON module_imported_fields(module_import_uuid, original_field_uuid);
                "#,
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                r#"
                DROP INDEX IF EXISTS uq_module_imported_fields_import_original;
                DROP INDEX IF EXISTS idx_module_imported_fields_import_uuid;
                DROP INDEX IF EXISTS uq_module_imported_tables_import_original;
                DROP INDEX IF EXISTS idx_module_imported_tables_import_uuid;
                DROP INDEX IF EXISTS idx_module_imports_module_uuid;

                ALTER TABLE module_imported_fields
                    DROP CONSTRAINT IF EXISTS fk_module_imported_fields_import;
                ALTER TABLE module_imported_tables
                    DROP CONSTRAINT IF EXISTS fk_module_imported_tables_import;
                "#,
            )
            .await?;

        manager
            .rename_table(
                Table::rename()
                    .table(ModuleImportedTables::Table, ImportedCustomTables::Table)
                    .to_owned(),
            )
            .await?;

        manager
            .rename_table(
                Table::rename()
                    .table(ModuleImportedFields::Table, ImportedCustomTableFields::Table)
                    .to_owned(),
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(ImportedCustomTables::Table)
                    .add_column(ColumnDef::new(ImportedCustomTables::ModuleUuid).uuid())
                    .to_owned(),
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(ImportedCustomTableFields::Table)
                    .add_column(ColumnDef::new(ImportedCustomTableFields::ModuleUuid).uuid())
                    .to_owned(),
            )
            .await?;

        manager
            .get_connection()
            .execute_unprepared(
                r#"
                UPDATE imported_custom_tables AS mappings
                SET module_uuid = imports.module_uuid
                FROM module_imports AS imports
                WHERE imports.uuid = mappings.module_import_uuid;

                UPDATE imported_custom_table_fields AS mappings
                SET module_uuid = imports.module_uuid
                FROM module_imports AS imports
                WHERE imports.uuid = mappings.module_import_uuid;
                "#,
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(ImportedCustomTables::Table)
                    .modify_column(
                        ColumnDef::new(ImportedCustomTables::ModuleUuid)
                            .uuid()
                            .not_null(),
                    )
                    .drop_column(ImportedCustomTables::ModuleImportUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(ImportedCustomTableFields::Table)
                    .modify_column(
                        ColumnDef::new(ImportedCustomTableFields::ModuleUuid)
                            .uuid()
                            .not_null(),
                    )
                    .drop_column(ImportedCustomTableFields::ModuleImportUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .get_connection()
            .execute_unprepared(
                r#"
                CREATE INDEX idx_imported_custom_tables_module_uuid
                    ON imported_custom_tables(module_uuid);
                CREATE UNIQUE INDEX uq_imported_custom_tables_module_original
                    ON imported_custom_tables(module_uuid, original_table_uuid);
                CREATE INDEX idx_imported_custom_table_fields_module_uuid
                    ON imported_custom_table_fields(module_uuid);
                CREATE UNIQUE INDEX uq_imported_custom_table_fields_module_original
                    ON imported_custom_table_fields(module_uuid, original_field_uuid);
                "#,
            )
            .await?;

        manager
            .drop_table(
                Table::drop()
                    .table(ModuleImports::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await?;

        Ok(())
    }
}

#[derive(DeriveIden)]
enum ModuleImports {
    Table,
    Uuid,
    ModuleUuid,
}

#[derive(DeriveIden)]
enum ImportedCustomTables {
    Table,
    ModuleUuid,
    ModuleImportUuid,
}

#[derive(DeriveIden)]
enum ImportedCustomTableFields {
    Table,
    ModuleUuid,
    ModuleImportUuid,
}

#[derive(DeriveIden)]
enum ModuleImportedTables {
    #[sea_orm(iden = "module_imported_tables")]
    Table,
}

#[derive(DeriveIden)]
enum ModuleImportedFields {
    #[sea_orm(iden = "module_imported_fields")]
    Table,
}
