
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(TableRoles::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(TableRoles::RoleUuid)
                            .uuid()
                            .not_null()
                    )
                    .col(
                        ColumnDef::new(TableRoles::TableUuid)
                            .uuid()
                            .not_null()
                    )
                    .col(
                        ColumnDef::new(TableRoles::Read)
                            .boolean()
                            .not_null()
                            .default(false)
                    )
                    .col(
                        ColumnDef::new(TableRoles::Create)
                            .boolean()
                            .not_null()
                            .default(false)
                    )
                    .col(
                        ColumnDef::new(TableRoles::Update)
                            .boolean()
                            .not_null()
                            .default(false)
                    )
                    .col(
                        ColumnDef::new(TableRoles::Delete)
                            .boolean()
                            .not_null()
                            .default(false)
                    )
                    .col(
                        ColumnDef::new(TableRoles::EditGeneralSettings)
                            .boolean()
                            .not_null()
                            .default(false)
                    )
                    .col(
                        ColumnDef::new(TableRoles::EditRelationSettings)
                            .boolean()
                            .not_null()
                            .default(false)
                    )
                    .col(
                        ColumnDef::new(TableRoles::ClearRecords)
                            .boolean()
                            .not_null()
                            .default(false)
                    )
                    .col(
                        ColumnDef::new(TableRoles::ClearColumn)
                            .boolean()
                            .not_null()
                            .default(false)
                    )
                    .col(
                        ColumnDef::new(TableRoles::DeleteTable)
                            .boolean()
                            .not_null()
                            .default(false)
                    )
                    .col(
                        ColumnDef::new(TableRoles::RecordFilters)
                            .json_binary()
                            .not_null()
                            .default(Expr::cust("'{}'::jsonb"))
                    )
                    .primary_key(
                        Index::create()
                            .col(TableRoles::RoleUuid)
                            .col(TableRoles::TableUuid)
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_table_roles_role")
                            .from(TableRoles::Table, TableRoles::RoleUuid)
                            .to(UserRoles::Table, UserRoles::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                    )
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(TableRoles::Table)
                    .to_owned(),
            )
            .await?;

        Ok(())
    }
}

#[derive(DeriveIden)]
enum TableRoles {
    Table,
    RoleUuid,
    TableUuid,
    Read,
    Create,
    Update,
    Delete,
    EditGeneralSettings,
    EditRelationSettings,
    ClearRecords,
    ClearColumn,
    DeleteTable,
    RecordFilters,
}

#[derive(DeriveIden)]
enum UserRoles {
    Table,
    Uuid,
}
