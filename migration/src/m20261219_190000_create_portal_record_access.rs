use sea_orm_migration::prelude::*;

pub struct Migration;

#[derive(DeriveIden)]
enum PortalRecordAccess {
    Table,
    Uuid,
    PortalAccessUuid,
    RecordId,
    PasswordHash,
    CreationCodeHash,
    CreationCodeExpiresAt,
    CreationCodeUsedAt,
    RevokedAt,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum PortalAccess {
    Table,
    Uuid,
}

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261219_190000_create_portal_record_access"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(PortalRecordAccess::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(PortalRecordAccess::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(PortalRecordAccess::PortalAccessUuid).uuid().not_null())
                    .col(ColumnDef::new(PortalRecordAccess::RecordId).big_integer().not_null())
                    .col(ColumnDef::new(PortalRecordAccess::PasswordHash).string())
                    .col(ColumnDef::new(PortalRecordAccess::CreationCodeHash).string().not_null())
                    .col(
                        ColumnDef::new(PortalRecordAccess::CreationCodeExpiresAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(ColumnDef::new(PortalRecordAccess::CreationCodeUsedAt).timestamp_with_time_zone())
                    .col(ColumnDef::new(PortalRecordAccess::RevokedAt).timestamp_with_time_zone())
                    .col(
                        ColumnDef::new(PortalRecordAccess::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .col(
                        ColumnDef::new(PortalRecordAccess::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_portal_record_access_portal_access")
                            .from(PortalRecordAccess::Table, PortalRecordAccess::PortalAccessUuid)
                            .to(PortalAccess::Table, PortalAccess::Uuid)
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
                    .name("uq_portal_record_access_portal_record")
                    .table(PortalRecordAccess::Table)
                    .col(PortalRecordAccess::PortalAccessUuid)
                    .col(PortalRecordAccess::RecordId)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_portal_record_access_creation_code_hash")
                    .table(PortalRecordAccess::Table)
                    .col(PortalRecordAccess::CreationCodeHash)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(PortalRecordAccess::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}
