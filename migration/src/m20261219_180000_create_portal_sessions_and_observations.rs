use sea_orm_migration::prelude::*;

pub struct Migration;

#[derive(DeriveIden)]
enum PortalAccessSessions {
    Table,
    Uuid,
    PortalAccessUuid,
    SubjectRecordUuid,
    AccessTokenHash,
    PreviousAccessTokenHash,
    AccessTokenExpiresAt,
    RefreshTokenHash,
    PreviousRefreshTokenHash,
    RefreshTokenExpiresAt,
    UserAgent,
    Os,
    Browser,
    Device,
    DeviceType,
    Ip,
    InitialSignature,
    LastSeenAt,
    RevokedAt,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum PortalSessionObservations {
    Table,
    Uuid,
    SessionUuid,
    ObservedSignature,
    UserAgent,
    Os,
    Browser,
    Device,
    DeviceType,
    Ip,
    ChangedFields,
    DifferenceScore,
    RiskScore,
    IsBlocked,
    ObservedAt,
    CreatedAt,
}

#[derive(DeriveIden)]
enum PortalAccess {
    Table,
    Uuid,
}

#[derive(DeriveIden)]
enum CustomTableRecords {
    Table,
    Uuid,
}

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261219_180000_create_portal_sessions_and_observations"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(PortalAccessSessions::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(PortalAccessSessions::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    // Configuration used to authenticate the portal record.
                    .col(ColumnDef::new(PortalAccessSessions::PortalAccessUuid).uuid().not_null())
                    .col(ColumnDef::new(PortalAccessSessions::SubjectRecordUuid).uuid().not_null())
                    // Only hashes are persisted. Both token pairs are rotated together.
                    .col(ColumnDef::new(PortalAccessSessions::AccessTokenHash).string().not_null())
                    .col(ColumnDef::new(PortalAccessSessions::PreviousAccessTokenHash).string())
                    .col(
                        ColumnDef::new(PortalAccessSessions::AccessTokenExpiresAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(ColumnDef::new(PortalAccessSessions::RefreshTokenHash).string().not_null())
                    .col(ColumnDef::new(PortalAccessSessions::PreviousRefreshTokenHash).string())
                    .col(
                        ColumnDef::new(PortalAccessSessions::RefreshTokenExpiresAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    // Fingerprint captured when the session is created.
                    .col(ColumnDef::new(PortalAccessSessions::UserAgent).string())
                    .col(ColumnDef::new(PortalAccessSessions::Os).string())
                    .col(ColumnDef::new(PortalAccessSessions::Browser).string())
                    .col(ColumnDef::new(PortalAccessSessions::Device).string())
                    .col(ColumnDef::new(PortalAccessSessions::DeviceType).string())
                    .col(ColumnDef::new(PortalAccessSessions::Ip).string())
                    .col(ColumnDef::new(PortalAccessSessions::InitialSignature).string().not_null())
                    .col(
                        ColumnDef::new(PortalAccessSessions::LastSeenAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .col(ColumnDef::new(PortalAccessSessions::RevokedAt).timestamp_with_time_zone())
                    .col(
                        ColumnDef::new(PortalAccessSessions::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .col(
                        ColumnDef::new(PortalAccessSessions::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_portal_access_sessions_portal_access")
                            .from(
                                PortalAccessSessions::Table,
                                PortalAccessSessions::PortalAccessUuid,
                            )
                            .to(PortalAccess::Table, PortalAccess::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_portal_access_sessions_subject_record")
                            .from(
                                PortalAccessSessions::Table,
                                PortalAccessSessions::SubjectRecordUuid,
                            )
                            .to(CustomTableRecords::Table, CustomTableRecords::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        for (name, column) in [
            (
                "idx_portal_access_sessions_access_token_hash",
                PortalAccessSessions::AccessTokenHash,
            ),
            (
                "idx_portal_access_sessions_refresh_token_hash",
                PortalAccessSessions::RefreshTokenHash,
            ),
            (
                "idx_portal_access_sessions_previous_access_token_hash",
                PortalAccessSessions::PreviousAccessTokenHash,
            ),
            (
                "idx_portal_access_sessions_previous_refresh_token_hash",
                PortalAccessSessions::PreviousRefreshTokenHash,
            ),
        ] {
            manager
                .create_index(
                    Index::create()
                        .if_not_exists()
                        .name(name)
                        .table(PortalAccessSessions::Table)
                        .col(column)
                        .unique()
                        .to_owned(),
                )
                .await?;
        }

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_portal_access_sessions_subject")
                    .table(PortalAccessSessions::Table)
                    .col(PortalAccessSessions::PortalAccessUuid)
                    .col(PortalAccessSessions::SubjectRecordUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(PortalSessionObservations::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(PortalSessionObservations::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(PortalSessionObservations::SessionUuid).uuid().not_null())
                    .col(ColumnDef::new(PortalSessionObservations::ObservedSignature).string().not_null())
                    .col(ColumnDef::new(PortalSessionObservations::UserAgent).string())
                    .col(ColumnDef::new(PortalSessionObservations::Os).string())
                    .col(ColumnDef::new(PortalSessionObservations::Browser).string())
                    .col(ColumnDef::new(PortalSessionObservations::Device).string())
                    .col(ColumnDef::new(PortalSessionObservations::DeviceType).string())
                    .col(ColumnDef::new(PortalSessionObservations::Ip).string())
                    // JSON object describing which signature components changed.
                    .col(ColumnDef::new(PortalSessionObservations::ChangedFields).json_binary())
                    .col(
                        ColumnDef::new(PortalSessionObservations::DifferenceScore)
                            .integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(PortalSessionObservations::RiskScore)
                            .integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(PortalSessionObservations::IsBlocked)
                            .boolean()
                            .not_null()
                            .default(false),
                    )
                    .col(
                        ColumnDef::new(PortalSessionObservations::ObservedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .col(
                        ColumnDef::new(PortalSessionObservations::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_portal_session_observations_session")
                            .from(
                                PortalSessionObservations::Table,
                                PortalSessionObservations::SessionUuid,
                            )
                            .to(PortalAccessSessions::Table, PortalAccessSessions::Uuid)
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
                    .name("idx_portal_session_observations_session_observed_at")
                    .table(PortalSessionObservations::Table)
                    .col(PortalSessionObservations::SessionUuid)
                    .col(PortalSessionObservations::ObservedAt)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(PortalSessionObservations::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await?;

        manager
            .drop_table(
                Table::drop()
                    .table(PortalAccessSessions::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}
