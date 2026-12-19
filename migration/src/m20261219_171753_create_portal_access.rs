
use sea_orm_migration::prelude::*;

pub struct Migration;

#[derive(DeriveIden)]
enum PortalAccess {
    Table,
    Uuid,
    TableUuid,
    LoginFieldUuid,
    RoleFieldUuid,
    AccessFieldUuid,
    CreatedAt,
    UpdatedAt,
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

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261219_001_create_portal_access"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(PortalAccess::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(PortalAccess::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(PortalAccess::TableUuid)
                            .uuid()
                            .not_null()
                            .unique_key(),
                    )
                    .col(
                        ColumnDef::new(PortalAccess::LoginFieldUuid)
                            .uuid()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(PortalAccess::RoleFieldUuid)
                            .uuid()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(PortalAccess::AccessFieldUuid)
                            .uuid()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(PortalAccess::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .col(
                        ColumnDef::new(PortalAccess::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_portal_access_table")
                            .from(PortalAccess::Table, PortalAccess::TableUuid)
                            .to(CustomTables::Table, CustomTables::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_portal_access_login_field")
                            .from(
                                PortalAccess::Table,
                                PortalAccess::LoginFieldUuid,
                            )
                            .to(CustomTableFields::Table, CustomTableFields::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_portal_access_role_field")
                            .from(
                                PortalAccess::Table,
                                PortalAccess::RoleFieldUuid,
                            )
                            .to(CustomTableFields::Table, CustomTableFields::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_portal_access_access_field")
                            .from(
                                PortalAccess::Table,
                                PortalAccess::AccessFieldUuid,
                            )
                            .to(CustomTableFields::Table, CustomTableFields::Uuid)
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
                    .name("idx_portal_access_table_uuid")
                    .table(PortalAccess::Table)
                    .col(PortalAccess::TableUuid)
                    .unique()
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(PortalAccess::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}
