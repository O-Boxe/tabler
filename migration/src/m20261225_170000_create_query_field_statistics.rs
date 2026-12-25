use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            r#"
            CREATE TABLE query_field_statistics (
                table_uuid UUID NOT NULL,
                field_uuid UUID NOT NULL,
                field_type TEXT NOT NULL,
                filter_type TEXT NOT NULL,
                execution_count BIGINT NOT NULL DEFAULT 0,
                total_duration_us BIGINT NOT NULL DEFAULT 0,
                average_duration_us DOUBLE PRECISION NOT NULL DEFAULT 0,
                max_duration_us BIGINT NOT NULL DEFAULT 0,
                total_rows BIGINT NOT NULL DEFAULT 0,
                last_executed_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
                CONSTRAINT pk_query_field_statistics
                    PRIMARY KEY (table_uuid, field_uuid, filter_type),
                CONSTRAINT chk_query_field_statistics_counts
                    CHECK (
                        execution_count >= 0
                        AND total_duration_us >= 0
                        AND average_duration_us >= 0
                        AND max_duration_us >= 0
                        AND total_rows >= 0
                    )
            );

            CREATE INDEX idx_query_field_statistics_field
                ON query_field_statistics (field_uuid);
            "#,
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            "DROP TABLE IF EXISTS query_field_statistics;",
        ).await?;
        Ok(())
    }
}
