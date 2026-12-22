use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(DashboardSheets::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(DashboardSheets::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(DashboardSheets::Name).string().not_null())
                    .col(
                        ColumnDef::new(DashboardSheets::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .col(
                        ColumnDef::new(DashboardSheets::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(DashboardRows::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(DashboardRows::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(DashboardRows::SheetUuid).uuid().not_null())
                    .col(ColumnDef::new(DashboardRows::Position).integer().not_null())
                    .col(ColumnDef::new(DashboardRows::ColumnsCount).small_integer().not_null())
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_dashboard_rows_sheet_uuid")
                            .from(DashboardRows::Table, DashboardRows::SheetUuid)
                            .to(DashboardSheets::Table, DashboardSheets::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(DashboardWidgets::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(DashboardWidgets::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(DashboardWidgets::RowUuid).uuid().not_null())
                    .col(ColumnDef::new(DashboardWidgets::Position).small_integer().not_null())
                    .col(ColumnDef::new(DashboardWidgets::Name).string().not_null())
                    .col(ColumnDef::new(DashboardWidgets::WidgetType).string().not_null())
                    .col(ColumnDef::new(DashboardWidgets::Frequency).string().not_null())
                    .col(ColumnDef::new(DashboardWidgets::CalculationScope).string().not_null())
                    .col(
                        ColumnDef::new(DashboardWidgets::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .col(
                        ColumnDef::new(DashboardWidgets::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_dashboard_widgets_row_uuid")
                            .from(DashboardWidgets::Table, DashboardWidgets::RowUuid)
                            .to(DashboardRows::Table, DashboardRows::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(DashboardSearches::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(DashboardSearches::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(DashboardSearches::WidgetUuid).uuid().not_null())
                    .col(ColumnDef::new(DashboardSearches::Name).string().not_null())
                    .col(ColumnDef::new(DashboardSearches::TableUuid).uuid().not_null())
                    .col(ColumnDef::new(DashboardSearches::Filter).json_binary().not_null())
                    .col(ColumnDef::new(DashboardSearches::DateFieldUuid).uuid().not_null())
                    .col(ColumnDef::new(DashboardSearches::Position).integer().not_null())
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_dashboard_searches_widget_uuid")
                            .from(DashboardSearches::Table, DashboardSearches::WidgetUuid)
                            .to(DashboardWidgets::Table, DashboardWidgets::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_dashboard_searches_table_uuid")
                            .from(DashboardSearches::Table, DashboardSearches::TableUuid)
                            .to(CustomTables::Table, CustomTables::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_dashboard_searches_date_field_uuid")
                            .from(DashboardSearches::Table, DashboardSearches::DateFieldUuid)
                            .to(CustomTableFields::Table, CustomTableFields::Uuid)
                            .on_delete(ForeignKeyAction::Restrict)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(DashboardCalculations::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(DashboardCalculations::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(DashboardCalculations::WidgetUuid).uuid().not_null())
                    .col(ColumnDef::new(DashboardCalculations::SearchUuid).uuid().null())
                    .col(ColumnDef::new(DashboardCalculations::FieldUuid).uuid().null())
                    .col(ColumnDef::new(DashboardCalculations::Name).string().not_null())
                    .col(ColumnDef::new(DashboardCalculations::Operation).string().not_null())
                    .col(
                        ColumnDef::new(DashboardCalculations::LeftCalculationUuid)
                            .uuid()
                            .null(),
                    )
                    .col(
                        ColumnDef::new(DashboardCalculations::RightCalculationUuid)
                            .uuid()
                            .null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_dashboard_calculations_widget_uuid")
                            .from(DashboardCalculations::Table, DashboardCalculations::WidgetUuid)
                            .to(DashboardWidgets::Table, DashboardWidgets::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_dashboard_calculations_search_uuid")
                            .from(DashboardCalculations::Table, DashboardCalculations::SearchUuid)
                            .to(DashboardSearches::Table, DashboardSearches::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_dashboard_calculations_field_uuid")
                            .from(DashboardCalculations::Table, DashboardCalculations::FieldUuid)
                            .to(CustomTableFields::Table, CustomTableFields::Uuid)
                            .on_delete(ForeignKeyAction::Restrict)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_dashboard_calculations_left_uuid")
                            .from(
                                DashboardCalculations::Table,
                                DashboardCalculations::LeftCalculationUuid,
                            )
                            .to(DashboardCalculations::Table, DashboardCalculations::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_dashboard_calculations_right_uuid")
                            .from(
                                DashboardCalculations::Table,
                                DashboardCalculations::RightCalculationUuid,
                            )
                            .to(DashboardCalculations::Table, DashboardCalculations::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_dashboard_rows_sheet_uuid")
                    .table(DashboardRows::Table)
                    .col(DashboardRows::SheetUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_dashboard_widgets_row_uuid")
                    .table(DashboardWidgets::Table)
                    .col(DashboardWidgets::RowUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_dashboard_searches_widget_uuid")
                    .table(DashboardSearches::Table)
                    .col(DashboardSearches::WidgetUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_dashboard_calculations_widget_uuid")
                    .table(DashboardCalculations::Table)
                    .col(DashboardCalculations::WidgetUuid)
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(DashboardCalculations::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await?;

        manager
            .drop_table(
                Table::drop()
                    .table(DashboardSearches::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await?;

        manager
            .drop_table(
                Table::drop()
                    .table(DashboardWidgets::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await?;

        manager
            .drop_table(
                Table::drop()
                    .table(DashboardRows::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await?;

        manager
            .drop_table(
                Table::drop()
                    .table(DashboardSheets::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum DashboardSheets {
    Table,
    Uuid,
    Name,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum DashboardRows {
    Table,
    Uuid,
    SheetUuid,
    Position,
    ColumnsCount,
}

#[derive(DeriveIden)]
enum DashboardWidgets {
    Table,
    Uuid,
    RowUuid,
    Position,
    Name,
    WidgetType,
    Frequency,
    CalculationScope,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum DashboardSearches {
    Table,
    Uuid,
    WidgetUuid,
    Name,
    TableUuid,
    Filter,
    DateFieldUuid,
    Position,
}

#[derive(DeriveIden)]
enum DashboardCalculations {
    Table,
    Uuid,
    WidgetUuid,
    SearchUuid,
    FieldUuid,
    Name,
    Operation,
    LeftCalculationUuid,
    RightCalculationUuid,
}

#[derive(DeriveIden)]
enum CustomTables {
    Table,
    Uuid,
}

#[derive(DeriveIden)]
enum CustomTableFields {
    Table,
    Uuid,
}
