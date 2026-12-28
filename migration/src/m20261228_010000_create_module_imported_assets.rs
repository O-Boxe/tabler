use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(
            Table::create()
                .table(ModuleImportedRoles::Table)
                .if_not_exists()
                .col(ColumnDef::new(ModuleImportedRoles::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(ModuleImportedRoles::ModuleImportUuid).uuid().not_null())
                .col(ColumnDef::new(ModuleImportedRoles::OriginalRoleUuid).uuid().not_null())
                .col(ColumnDef::new(ModuleImportedRoles::CreatedRoleUuid).uuid().not_null())
                .foreign_key(
                    ForeignKey::create()
                        .name("fk_module_imported_roles_import")
                        .from(ModuleImportedRoles::Table, ModuleImportedRoles::ModuleImportUuid)
                        .to(ModuleImports::Table, ModuleImports::Uuid)
                        .on_delete(ForeignKeyAction::Cascade),
                )
                .to_owned(),
        ).await?;

        manager.create_table(
            Table::create()
                .table(ModuleImportedPdfs::Table)
                .if_not_exists()
                .col(ColumnDef::new(ModuleImportedPdfs::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(ModuleImportedPdfs::ModuleImportUuid).uuid().not_null())
                .col(ColumnDef::new(ModuleImportedPdfs::OriginalPdfUuid).uuid().not_null())
                .col(ColumnDef::new(ModuleImportedPdfs::CreatedPdfUuid).uuid().not_null())
                .foreign_key(
                    ForeignKey::create()
                        .name("fk_module_imported_pdfs_import")
                        .from(ModuleImportedPdfs::Table, ModuleImportedPdfs::ModuleImportUuid)
                        .to(ModuleImports::Table, ModuleImports::Uuid)
                        .on_delete(ForeignKeyAction::Cascade),
                )
                .to_owned(),
        ).await?;

        manager.create_table(
            Table::create()
                .table(ModuleImportedPdfProjectionMappings::Table)
                .if_not_exists()
                .col(ColumnDef::new(ModuleImportedPdfProjectionMappings::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(ModuleImportedPdfProjectionMappings::ModuleImportUuid).uuid().not_null())
                .col(ColumnDef::new(ModuleImportedPdfProjectionMappings::OriginalMappingUuid).uuid().not_null())
                .col(ColumnDef::new(ModuleImportedPdfProjectionMappings::CreatedMappingUuid).uuid().not_null())
                .foreign_key(
                    ForeignKey::create()
                        .name("fk_module_imported_pdf_projection_mappings_import")
                        .from(ModuleImportedPdfProjectionMappings::Table, ModuleImportedPdfProjectionMappings::ModuleImportUuid)
                        .to(ModuleImports::Table, ModuleImports::Uuid)
                        .on_delete(ForeignKeyAction::Cascade),
                )
                .to_owned(),
        ).await?;

        for (name, table, column) in [
            ("idx_module_imported_roles_import_uuid", ModuleImportedRoles::Table, ModuleImportedRoles::ModuleImportUuid),
            ("idx_module_imported_pdfs_import_uuid", ModuleImportedPdfs::Table, ModuleImportedPdfs::ModuleImportUuid),
            ("idx_module_imported_pdf_projection_mappings_import_uuid", ModuleImportedPdfProjectionMappings::Table, ModuleImportedPdfProjectionMappings::ModuleImportUuid),
        ] {
            manager.create_index(
                Index::create().if_not_exists().name(name).table(table).col(column).to_owned()
            ).await?;
        }

        for (name, table, original_column) in [
            ("uq_module_imported_roles_import_original", ModuleImportedRoles::Table, ModuleImportedRoles::OriginalRoleUuid),
            ("uq_module_imported_pdfs_import_original", ModuleImportedPdfs::Table, ModuleImportedPdfs::OriginalPdfUuid),
            ("uq_module_imported_pdf_projection_mappings_import_original", ModuleImportedPdfProjectionMappings::Table, ModuleImportedPdfProjectionMappings::OriginalMappingUuid),
        ] {
            manager.create_index(
                Index::create().if_not_exists().name(name).table(table)
                    .col(ModuleImportCommon::ModuleImportUuid)
                    .col(original_column).unique().to_owned()
            ).await?;
        }

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(ModuleImportedPdfProjectionMappings::Table).if_exists().to_owned()).await?;
        manager.drop_table(Table::drop().table(ModuleImportedPdfs::Table).if_exists().to_owned()).await?;
        manager.drop_table(Table::drop().table(ModuleImportedRoles::Table).if_exists().to_owned()).await?;
        Ok(())
    }
}

#[derive(DeriveIden)]
enum ModuleImports { #[sea_orm(iden = "module_imports")] Table, Uuid }
#[derive(DeriveIden)]
enum ModuleImportCommon { ModuleImportUuid }
#[derive(DeriveIden)]
enum ModuleImportedRoles { #[sea_orm(iden = "module_imported_roles")] Table, Uuid, ModuleImportUuid, OriginalRoleUuid, CreatedRoleUuid }
#[derive(DeriveIden)]
enum ModuleImportedPdfs { #[sea_orm(iden = "module_imported_pdfs")] Table, Uuid, ModuleImportUuid, OriginalPdfUuid, CreatedPdfUuid }
#[derive(DeriveIden)]
enum ModuleImportedPdfProjectionMappings {
    #[sea_orm(iden = "module_imported_pdf_projection_mappings")]
    Table, Uuid, ModuleImportUuid, OriginalMappingUuid, CreatedMappingUuid
}
