use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum CustomTables {
    Table,
    RelationDisplayFields,
    RelationFilterFields,
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(CustomTables::Table)
                    .add_column(
                        ColumnDef::new(CustomTables::RelationDisplayFields)
                            .json_binary()
                            .null(),
                    )
                    .add_column(
                        ColumnDef::new(CustomTables::RelationFilterFields)
                            .json_binary()
                            .null(),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(CustomTables::Table)
                    .drop_column(CustomTables::RelationFilterFields)
                    .drop_column(CustomTables::RelationDisplayFields)
                    .to_owned(),
            )
            .await
    }
}
