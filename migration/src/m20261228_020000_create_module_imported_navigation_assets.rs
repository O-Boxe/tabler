use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(
            Table::create()
                .table(ModuleImportedNavigationAssets::Table)
                .if_not_exists()
                .col(ColumnDef::new(ModuleImportedNavigationAssets::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(ModuleImportedNavigationAssets::ModuleImportUuid).uuid().not_null())
                .col(ColumnDef::new(ModuleImportedNavigationAssets::AssetType).string().not_null())
                .col(ColumnDef::new(ModuleImportedNavigationAssets::OriginalUuid).uuid().not_null())
                .col(ColumnDef::new(ModuleImportedNavigationAssets::CreatedUuid).uuid().not_null())
                .foreign_key(
                    ForeignKey::create()
                        .name("fk_module_imported_navigation_assets_import")
                        .from(ModuleImportedNavigationAssets::Table, ModuleImportedNavigationAssets::ModuleImportUuid)
                        .to(ModuleImports::Table, ModuleImports::Uuid)
                        .on_delete(ForeignKeyAction::Cascade),
                )
                .to_owned(),
        ).await?;

        manager.get_connection().execute_unprepared(
            "CREATE INDEX idx_module_imported_navigation_assets_import ON module_imported_navigation_assets(module_import_uuid);
             CREATE UNIQUE INDEX uq_module_imported_navigation_assets_import_type_original
             ON module_imported_navigation_assets(module_import_uuid, asset_type, original_uuid);"
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(
            Table::drop().table(ModuleImportedNavigationAssets::Table).if_exists().to_owned()
        ).await
    }
}

#[derive(DeriveIden)]
enum ModuleImports { #[sea_orm(iden = "module_imports")] Table, Uuid }

#[derive(DeriveIden)]
enum ModuleImportedNavigationAssets {
    #[sea_orm(iden = "module_imported_navigation_assets")]
    Table, Uuid, ModuleImportUuid, AssetType, OriginalUuid, CreatedUuid
}
