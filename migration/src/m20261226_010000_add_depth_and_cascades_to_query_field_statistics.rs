use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            r#"
            -- Remove legacy orphaned rows before enforcing referential integrity.
            DELETE FROM query_field_statistics AS statistics
            WHERE NOT EXISTS (
                SELECT 1 FROM custom_tables AS queried
                WHERE queried.uuid = statistics.query_table_uuid
            )
            OR NOT EXISTS (
                SELECT 1 FROM custom_tables AS owner
                WHERE owner.uuid = statistics.table_uuid
            )
            OR NOT EXISTS (
                SELECT 1 FROM custom_table_fields AS fields
                WHERE fields.uuid = statistics.field_uuid
            );

            ALTER TABLE query_field_statistics
                ADD COLUMN depth INTEGER NOT NULL DEFAULT 0,
                ADD CONSTRAINT chk_query_field_statistics_depth CHECK (depth >= 0),
                DROP CONSTRAINT pk_query_field_statistics,
                ADD CONSTRAINT pk_query_field_statistics
                    PRIMARY KEY (query_table_uuid, field_uuid, filter_type, depth),
                ADD CONSTRAINT fk_query_field_statistics_owner_table
                    FOREIGN KEY (table_uuid) REFERENCES custom_tables(uuid) ON DELETE CASCADE,
                ADD CONSTRAINT fk_query_field_statistics_query_table
                    FOREIGN KEY (query_table_uuid) REFERENCES custom_tables(uuid) ON DELETE CASCADE,
                ADD CONSTRAINT fk_query_field_statistics_field
                    FOREIGN KEY (field_uuid) REFERENCES custom_table_fields(uuid) ON DELETE CASCADE;
            "#,
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            r#"
            ALTER TABLE query_field_statistics
                DROP CONSTRAINT fk_query_field_statistics_owner_table,
                DROP CONSTRAINT fk_query_field_statistics_query_table,
                DROP CONSTRAINT fk_query_field_statistics_field,
                DROP CONSTRAINT chk_query_field_statistics_depth,
                DROP CONSTRAINT pk_query_field_statistics,
                DROP COLUMN depth,
                ADD CONSTRAINT pk_query_field_statistics
                    PRIMARY KEY (query_table_uuid, field_uuid, filter_type);
            "#,
        ).await?;
        Ok(())
    }
}
