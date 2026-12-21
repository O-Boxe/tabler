use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Roles::Table)
                    .add_column(ColumnDef::new(Roles::TableUuid).uuid().null())
                    .add_foreign_key(
                        TableForeignKey::new()
                            .name("fk_roles_table_uuid")
                            .from_tbl(Roles::Table)
                            .from_col(Roles::TableUuid)
                            .to_tbl(CustomTables::Table)
                            .to_col(CustomTables::Uuid)
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Roles::Table)
                    .drop_column(Roles::TableUuid)
                    .to_owned(),
            )
            .await?;

        Ok(())
    }
}

#[derive(DeriveIden)]
enum Roles {
    #[sea_orm(iden = "roles")]
    Table,
    TableUuid,
}

#[derive(DeriveIden)]
enum CustomTables {
    Table,
    Uuid,
}
