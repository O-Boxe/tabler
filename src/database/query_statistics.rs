use std::{collections::HashSet, time::Instant};

use sea_orm::{ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, Statement};
use serde::Serialize;
use uuid::Uuid;

/// One query measurement. Fields are deduplicated by table, field and filter type.
pub struct QueryMeasurement {
    started_at: Instant,
    fields: HashSet<QueryFieldUsage>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, Serialize)]
struct QueryFieldUsage {
    table_uuid: Uuid,
    field_uuid: Uuid,
    field_type: String,
    filter_type: String,
}

impl QueryMeasurement {
    fn new() -> Self {
        Self {
            started_at: Instant::now(),
            fields: HashSet::new(),
        }
    }

    /// Register a field used by this query and the kind of filter applied to it.
    pub fn add_field(
        &mut self,
        table_uuid: Uuid,
        field_uuid: Uuid,
        field_type: impl Into<String>,
        filter_type: impl Into<String>,
    ) {
        self.fields.insert(QueryFieldUsage {
            table_uuid,
            field_uuid,
            field_type: field_type.into(),
            filter_type: filter_type.into(),
        });
    }
}

#[derive(Clone, Debug, Default)]
pub struct QueryStatisticsService {
    db: DatabaseConnection,
}

impl QueryStatisticsService {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// Start measuring a query. Call add_field for every field used, then end.
    pub fn start(&self) -> QueryMeasurement {
        QueryMeasurement::new()
    }

    /// Persist one aggregated update per distinct field usage in a single PostgreSQL
    /// statement. PostgreSQL's ON CONFLICT handles concurrent updates atomically.
    pub async fn end(
        &self,
        measurement: QueryMeasurement,
        returned_rows: u64,
    ) -> Result<(), DbErr> {
        if measurement.fields.is_empty() {
            return Ok(());
        }

        let duration_us = measurement.started_at.elapsed().as_micros().min(i64::MAX as u128) as i64;
        let returned_rows = returned_rows.min(i64::MAX as u64) as i64;
        let fields = serde_json::to_value(measurement.fields.into_iter().collect::<Vec<_>>())
            .map_err(|error| DbErr::Custom(format!("failed to serialize query statistics: {error}")))?;

        let statement = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            r#"
            INSERT INTO query_field_statistics (
                table_uuid,
                field_uuid,
                field_type,
                filter_type,
                execution_count,
                total_duration_us,
                average_duration_us,
                max_duration_us,
                total_rows,
                last_executed_at
            )
            SELECT
                usage.table_uuid,
                usage.field_uuid,
                usage.field_type,
                usage.filter_type,
                1,
                $2,
                $2,
                $2,
                $3,
                CURRENT_TIMESTAMP
            FROM jsonb_to_recordset($1::jsonb) AS usage(
                table_uuid UUID,
                field_uuid UUID,
                field_type TEXT,
                filter_type TEXT
            )
            ON CONFLICT (table_uuid, field_uuid, filter_type)
            DO UPDATE SET
                execution_count = query_field_statistics.execution_count + 1,
                average_duration_us = (
                    (query_field_statistics.average_duration_us * query_field_statistics.execution_count)
                    + EXCLUDED.total_duration_us
                ) / (query_field_statistics.execution_count + 1),
                total_duration_us = query_field_statistics.total_duration_us + EXCLUDED.total_duration_us,
                max_duration_us = GREATEST(
                    query_field_statistics.max_duration_us,
                    EXCLUDED.max_duration_us
                ),
                total_rows = query_field_statistics.total_rows + EXCLUDED.total_rows,
                last_executed_at = CURRENT_TIMESTAMP
            "#,
            [fields.into(), duration_us.into(), returned_rows.into()],
        );

        self.db.execute(statement).await?;
        Ok(())
    }
}
