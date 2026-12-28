use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(PdfProjectionMappings::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(PdfProjectionMappings::Uuid)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(PdfProjectionMappings::TableUuid).uuid().not_null())
                    .col(ColumnDef::new(PdfProjectionMappings::PdfUuid).uuid().not_null())
                    .col(
                        ColumnDef::new(PdfProjectionMappings::Mapping)
                            .json_binary()
                            .not_null()
                            .default(Expr::cust("'{}'::jsonb")),
                    )
                    .col(
                        ColumnDef::new(PdfProjectionMappings::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .col(
                        ColumnDef::new(PdfProjectionMappings::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_pdf_projection_mappings_table_uuid")
                            .from(PdfProjectionMappings::Table, PdfProjectionMappings::TableUuid)
                            .to(CustomTables::Table, CustomTables::Uuid)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_pdf_projection_mappings_pdf_uuid")
                            .from(PdfProjectionMappings::Table, PdfProjectionMappings::PdfUuid)
                            .to(PdfDocuments::Table, PdfDocuments::Uuid)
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
                    .name("idx_pdf_projection_mappings_table_uuid")
                    .table(PdfProjectionMappings::Table)
                    .col(PdfProjectionMappings::TableUuid)
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_pdf_projection_mappings_pdf_uuid")
                    .table(PdfProjectionMappings::Table)
                    .col(PdfProjectionMappings::PdfUuid)
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(PdfProjectionMappings::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum PdfProjectionMappings {
    Table,
    Uuid,
    TableUuid,
    PdfUuid,
    Mapping,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum CustomTables {
    Table,
    Uuid,
}

#[derive(DeriveIden)]
enum PdfDocuments {
    Table,
    Uuid,
}
