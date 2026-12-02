use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum RelationMultipleValues {
    Table,
    FieldUuid,
    SourceRecordId,
    RelatedRecordId,
    Position,
}

#[derive(DeriveIden)]
enum CustomTableFields {
    Table,
    Uuid,
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(RelationMultipleValues::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(RelationMultipleValues::FieldUuid)
                            .uuid()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(RelationMultipleValues::SourceRecordId)
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(RelationMultipleValues::RelatedRecordId)
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(RelationMultipleValues::Position)
                            .integer()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_relation_multiple_values_field")
                            .from(
                                RelationMultipleValues::Table,
                                RelationMultipleValues::FieldUuid,
                            )
                            .to(CustomTableFields::Table, CustomTableFields::Uuid)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_relation_multiple_values_source")
                    .table(RelationMultipleValues::Table)
                    .col(RelationMultipleValues::FieldUuid)
                    .col(RelationMultipleValues::SourceRecordId)
                    .col(RelationMultipleValues::RelatedRecordId)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_relation_multiple_values_position")
                    .table(RelationMultipleValues::Table)
                    .col(RelationMultipleValues::FieldUuid)
                    .col(RelationMultipleValues::SourceRecordId)
                    .col(RelationMultipleValues::Position)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_relation_multiple_values_related")
                    .table(RelationMultipleValues::Table)
                    .col(RelationMultipleValues::FieldUuid)
                    .col(RelationMultipleValues::RelatedRecordId)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(RelationMultipleValues::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}
