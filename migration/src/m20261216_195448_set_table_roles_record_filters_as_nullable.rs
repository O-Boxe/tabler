
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(TableRoles::Table)
                    .modify_column(
                        ColumnDef::new(TableRoles::RecordFilters)
                            .json_binary()
                            .null()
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
                    .table(TableRoles::Table)
                    .modify_column(
                        ColumnDef::new(TableRoles::RecordFilters)
                            .json_binary()
                            .not_null()
                            .default(Expr::cust("'{}'::jsonb"))
                    )
                    .to_owned(),
            )
            .await?;

        Ok(())
    }
}

#[derive(DeriveIden)]
enum TableRoles {
    Table,
    RecordFilters,
}
