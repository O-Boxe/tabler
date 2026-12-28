use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(
            Table::create()
                .table(ModuleImportedPortalAccesses::Table)
                .if_not_exists()
                .col(ColumnDef::new(ModuleImportedPortalAccesses::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(ModuleImportedPortalAccesses::ModuleImportUuid).uuid().not_null())
                .col(ColumnDef::new(ModuleImportedPortalAccesses::OriginalPortalAccessUuid).uuid().not_null())
                .col(ColumnDef::new(ModuleImportedPortalAccesses::CreatedPortalAccessUuid).uuid().not_null())
                .foreign_key(
                    ForeignKey::create()
                        .name("fk_module_imported_portal_accesses_import")
                        .from(ModuleImportedPortalAccesses::Table, ModuleImportedPortalAccesses::ModuleImportUuid)
                        .to(ModuleImports::Table, ModuleImports::Uuid)
                        .on_delete(ForeignKeyAction::Cascade),
                )
                .to_owned(),
        ).await?;

        manager.get_connection().execute_unprepared(
            "CREATE INDEX idx_module_imported_portal_accesses_import ON module_imported_portal_accesses(module_import_uuid);
             CREATE UNIQUE INDEX uq_module_imported_portal_accesses_import_original
             ON module_imported_portal_accesses(module_import_uuid, original_portal_access_uuid);"
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(
            Table::drop().table(ModuleImportedPortalAccesses::Table).if_exists().to_owned()
        ).await
    }
}

#[derive(DeriveIden)]
enum ModuleImports { #[sea_orm(iden = "module_imports")] Table, Uuid }

#[derive(DeriveIden)]
enum ModuleImportedPortalAccesses {
    #[sea_orm(iden = "module_imported_portal_accesses")]
    Table, Uuid, ModuleImportUuid, OriginalPortalAccessUuid, CreatedPortalAccessUuid
}
