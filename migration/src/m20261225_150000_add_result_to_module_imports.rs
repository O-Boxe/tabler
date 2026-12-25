use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(ModuleImports::Table)
                    .add_column(
                        ColumnDef::new(ModuleImports::Result)
                            .json_binary()
                            .not_null()
                            .default(Expr::cust(" '{}'::jsonb ")),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(ModuleImports::Table)
                    .drop_column(ModuleImports::Result)
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum ModuleImports {
    Table,
    Result,
}
