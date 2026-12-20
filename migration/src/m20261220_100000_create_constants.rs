use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum ConstantGroups {
    Table,
    Uuid,
    Name,
    NormalizedName,
    Slug,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum Constants {
    Table,
    Uuid,
    GroupUuid,
    Name,
    NormalizedName,
    FieldType,
    Props,
    Value,
    CreatedAt,
    UpdatedAt,
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(
            Table::create()
                .table(ConstantGroups::Table)
                .if_not_exists()
                .col(ColumnDef::new(ConstantGroups::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(ConstantGroups::Name).string().not_null())
                .col(ColumnDef::new(ConstantGroups::NormalizedName).string().not_null())
                .col(ColumnDef::new(ConstantGroups::Slug).string().not_null())
                .col(ColumnDef::new(ConstantGroups::CreatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .col(ColumnDef::new(ConstantGroups::UpdatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .to_owned(),
        ).await?;

        manager.create_table(
            Table::create()
                .table(Constants::Table)
                .if_not_exists()
                .col(ColumnDef::new(Constants::Uuid).uuid().not_null().primary_key())
                .col(ColumnDef::new(Constants::GroupUuid).uuid().null())
                .col(ColumnDef::new(Constants::Name).string().not_null())
                .col(ColumnDef::new(Constants::NormalizedName).string().not_null())
                .col(ColumnDef::new(Constants::FieldType).string().not_null())
                .col(ColumnDef::new(Constants::Props).json_binary().not_null().default("{}"))
                .col(ColumnDef::new(Constants::Value).json_binary().null())
                .col(ColumnDef::new(Constants::CreatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .col(ColumnDef::new(Constants::UpdatedAt).timestamp_with_time_zone().not_null().default(Expr::current_timestamp()))
                .foreign_key(ForeignKey::create().name("fk_constants_group_uuid").from(Constants::Table, Constants::GroupUuid).to(ConstantGroups::Table, ConstantGroups::Uuid).on_delete(ForeignKeyAction::SetNull).on_update(ForeignKeyAction::Cascade))
                .to_owned(),
        ).await?;

        manager.create_index(Index::create().if_not_exists().name("idx_constant_groups_normalized_name").table(ConstantGroups::Table).col(ConstantGroups::NormalizedName).unique().to_owned()).await?;
        manager.create_index(Index::create().if_not_exists().name("idx_constant_groups_slug").table(ConstantGroups::Table).col(ConstantGroups::Slug).unique().to_owned()).await?;
        manager.create_index(Index::create().if_not_exists().name("idx_constants_normalized_name").table(Constants::Table).col(Constants::NormalizedName).to_owned()).await?;
        manager.create_index(Index::create().if_not_exists().name("idx_constants_group_uuid").table(Constants::Table).col(Constants::GroupUuid).to_owned()).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(Constants::Table).if_exists().to_owned()).await?;
        manager.drop_table(Table::drop().table(ConstantGroups::Table).if_exists().to_owned()).await
    }
}
