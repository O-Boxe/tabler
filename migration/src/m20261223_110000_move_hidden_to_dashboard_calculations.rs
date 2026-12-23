use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(DashboardSearches::Table)
                    .drop_column(DashboardSearches::Hidden)
                    .to_owned(),
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(DashboardCalculations::Table)
                    .add_column(
                        ColumnDef::new(DashboardCalculations::Hidden)
                            .boolean()
                            .not_null()
                            .default(false),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(DashboardCalculations::Table)
                    .drop_column(DashboardCalculations::Hidden)
                    .to_owned(),
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(DashboardSearches::Table)
                    .add_column(
                        ColumnDef::new(DashboardSearches::Hidden)
                            .boolean()
                            .not_null()
                            .default(false),
                    )
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum DashboardSearches {
    Table,
    Hidden,
}

#[derive(DeriveIden)]
enum DashboardCalculations {
    Table,
    Hidden,
}
