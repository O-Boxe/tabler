use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            r#"
            CREATE TABLE write_field_statistics (
                table_uuid UUID NOT NULL,
                field_uuid UUID NOT NULL,
                operation TEXT NOT NULL,
                usage_type TEXT NOT NULL,
                execution_count BIGINT NOT NULL DEFAULT 0,
                total_duration_us BIGINT NOT NULL DEFAULT 0,
                average_duration_us DOUBLE PRECISION NOT NULL DEFAULT 0,
                max_duration_us BIGINT NOT NULL DEFAULT 0,
                total_rows BIGINT NOT NULL DEFAULT 0,
                last_executed_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
                CONSTRAINT pk_write_field_statistics
                    PRIMARY KEY (table_uuid, field_uuid, operation, usage_type),
                CONSTRAINT chk_write_field_statistics_operation
                    CHECK (operation IN ('insert', 'update', 'delete')),
                CONSTRAINT chk_write_field_statistics_usage
                    CHECK (usage_type IN ('written', 'predicate')),
                CONSTRAINT chk_write_field_statistics_counts
                    CHECK (
                        execution_count >= 0
                        AND total_duration_us >= 0
                        AND average_duration_us >= 0
                        AND max_duration_us >= 0
                        AND total_rows >= 0
                    ),
                CONSTRAINT fk_write_field_statistics_table
                    FOREIGN KEY (table_uuid) REFERENCES custom_tables(uuid) ON DELETE CASCADE,
                CONSTRAINT fk_write_field_statistics_field
                    FOREIGN KEY (field_uuid) REFERENCES custom_table_fields(uuid) ON DELETE CASCADE
            );

            CREATE INDEX idx_write_field_statistics_field
                ON write_field_statistics (field_uuid);
            "#,
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection()
            .execute_unprepared("DROP TABLE IF EXISTS write_field_statistics;")
            .await?;
        Ok(())
    }
}
