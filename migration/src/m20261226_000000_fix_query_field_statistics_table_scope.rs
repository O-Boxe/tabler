use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            r#"
            ALTER TABLE query_field_statistics
                ADD COLUMN query_table_uuid UUID;

            UPDATE query_field_statistics AS statistics
            SET
                query_table_uuid = statistics.table_uuid,
                table_uuid = fields.table_uuid
            FROM custom_table_fields AS fields
            WHERE fields.uuid = statistics.field_uuid;

            UPDATE query_field_statistics
            SET query_table_uuid = table_uuid
            WHERE query_table_uuid IS NULL;

            ALTER TABLE query_field_statistics
                ALTER COLUMN query_table_uuid SET NOT NULL,
                DROP CONSTRAINT pk_query_field_statistics,
                ADD CONSTRAINT pk_query_field_statistics
                    PRIMARY KEY (query_table_uuid, field_uuid, filter_type);
            "#,
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            r#"
            UPDATE query_field_statistics
            SET table_uuid = query_table_uuid;

            ALTER TABLE query_field_statistics
                DROP CONSTRAINT pk_query_field_statistics,
                DROP COLUMN query_table_uuid;

            ALTER TABLE query_field_statistics
                ADD CONSTRAINT pk_query_field_statistics
                    PRIMARY KEY (table_uuid, field_uuid, filter_type);
            "#,
        ).await?;
        Ok(())
    }
}
