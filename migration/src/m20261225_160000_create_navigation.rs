use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(
            Table::create()
                .table(HiddenCustomTables::Table)
                .if_not_exists()
                .col(ColumnDef::new(HiddenCustomTables::TableUuid).uuid().not_null().primary_key())
                .foreign_key(
                    ForeignKey::create()
                        .name("fk_hidden_custom_tables_table_uuid")
                        .from(HiddenCustomTables::Table, HiddenCustomTables::TableUuid)
                        .to(CustomTables::Table, CustomTables::Uuid)
                        .on_delete(ForeignKeyAction::Cascade)
                        .on_update(ForeignKeyAction::Cascade),
                )
                .to_owned(),
        ).await?;

        manager.create_table(
            Table::create()
                .table(NavigationGroups::Table)
                .if_not_exists()
                .col(ColumnDef::new(NavigationGroups::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(NavigationGroups::Name).string().not_null())
                .col(ColumnDef::new(NavigationGroups::Position).integer().not_null().default(0))
                .col(ColumnDef::new(NavigationGroups::CreatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .col(ColumnDef::new(NavigationGroups::UpdatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .to_owned(),
        ).await?;

        manager.create_table(
            Table::create()
                .table(NavigationGroupCustomTables::Table)
                .if_not_exists()
                .col(ColumnDef::new(NavigationGroupCustomTables::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(NavigationGroupCustomTables::GroupUuid).uuid().not_null())
                .col(ColumnDef::new(NavigationGroupCustomTables::TableUuid).uuid().not_null())
                .col(ColumnDef::new(NavigationGroupCustomTables::Position).integer().not_null().default(0))
                .foreign_key(
                    ForeignKey::create()
                        .name("fk_navigation_group_custom_tables_group_uuid")
                        .from(NavigationGroupCustomTables::Table, NavigationGroupCustomTables::GroupUuid)
                        .to(NavigationGroups::Table, NavigationGroups::Uuid)
                        .on_delete(ForeignKeyAction::Cascade)
                        .on_update(ForeignKeyAction::Cascade),
                )
                .foreign_key(
                    ForeignKey::create()
                        .name("fk_navigation_group_custom_tables_table_uuid")
                        .from(NavigationGroupCustomTables::Table, NavigationGroupCustomTables::TableUuid)
                        .to(CustomTables::Table, CustomTables::Uuid)
                        .on_delete(ForeignKeyAction::Cascade)
                        .on_update(ForeignKeyAction::Cascade),
                )
                .to_owned(),
        ).await?;

        manager.create_table(
            Table::create()
                .table(NavigationGroupDashboardSheets::Table)
                .if_not_exists()
                .col(ColumnDef::new(NavigationGroupDashboardSheets::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(NavigationGroupDashboardSheets::GroupUuid).uuid().not_null())
                .col(ColumnDef::new(NavigationGroupDashboardSheets::DashboardSheetUuid).uuid().not_null())
                .col(ColumnDef::new(NavigationGroupDashboardSheets::Position).integer().not_null().default(0))
                .foreign_key(
                    ForeignKey::create()
                        .name("fk_navigation_group_dashboard_sheets_group_uuid")
                        .from(NavigationGroupDashboardSheets::Table, NavigationGroupDashboardSheets::GroupUuid)
                        .to(NavigationGroups::Table, NavigationGroups::Uuid)
                        .on_delete(ForeignKeyAction::Cascade)
                        .on_update(ForeignKeyAction::Cascade),
                )
                .foreign_key(
                    ForeignKey::create()
                        .name("fk_navigation_group_dashboard_sheets_dashboard_sheet_uuid")
                        .from(NavigationGroupDashboardSheets::Table, NavigationGroupDashboardSheets::DashboardSheetUuid)
                        .to(DashboardSheets::Table, DashboardSheets::Uuid)
                        .on_delete(ForeignKeyAction::Cascade)
                        .on_update(ForeignKeyAction::Cascade),
                )
                .to_owned(),
        ).await?;

        manager.get_connection().execute_unprepared(
            "CREATE UNIQUE INDEX uq_navigation_group_custom_tables_group_table ON navigation_group_custom_tables(group_uuid, table_uuid);
             CREATE INDEX idx_navigation_group_custom_tables_group_position ON navigation_group_custom_tables(group_uuid, position);
             CREATE UNIQUE INDEX uq_navigation_group_dashboard_sheets_group_sheet ON navigation_group_dashboard_sheets(group_uuid, dashboard_sheet_uuid);
             CREATE INDEX idx_navigation_group_dashboard_sheets_group_position ON navigation_group_dashboard_sheets(group_uuid, position);"
        ).await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(NavigationGroupDashboardSheets::Table).if_exists().to_owned()).await?;
        manager.drop_table(Table::drop().table(NavigationGroupCustomTables::Table).if_exists().to_owned()).await?;
        manager.drop_table(Table::drop().table(NavigationGroups::Table).if_exists().to_owned()).await?;
        manager.drop_table(Table::drop().table(HiddenCustomTables::Table).if_exists().to_owned()).await
    }
}

#[derive(DeriveIden)]
enum HiddenCustomTables { Table, TableUuid }

#[derive(DeriveIden)]
enum NavigationGroups { Table, Uuid, Name, Position, CreatedAt, UpdatedAt }

#[derive(DeriveIden)]
enum NavigationGroupCustomTables { Table, Uuid, GroupUuid, TableUuid, Position }

#[derive(DeriveIden)]
enum NavigationGroupDashboardSheets { Table, Uuid, GroupUuid, DashboardSheetUuid, Position }

#[derive(DeriveIden)]
enum CustomTables { Table, Uuid }

#[derive(DeriveIden)]
enum DashboardSheets { Table, Uuid }
