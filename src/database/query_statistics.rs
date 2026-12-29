use std::{collections::HashSet, time::Instant};

use sea_orm::{ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, Statement};
use serde::Serialize;
use uuid::Uuid;

/// One query measurement. Fields are deduplicated by table, field, filter type and relation depth.
pub struct QueryMeasurement {
    started_at: Instant,
    fields: HashSet<QueryFieldUsage>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, Serialize)]
struct QueryFieldUsage {
    table_uuid: Uuid,
    query_table_uuid: Uuid,
    field_uuid: Uuid,
    field_type: String,
    filter_type: String,
    depth: i32,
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
        query_table_uuid: Uuid,
        field_uuid: Uuid,
        field_type: impl Into<String>,
        filter_type: impl Into<String>,
        depth: usize,
    ) {
        self.fields.insert(QueryFieldUsage {
            table_uuid,
            query_table_uuid,
            field_uuid,
            field_type: field_type.into(),
            filter_type: filter_type.into(),
            depth: i32::try_from(depth).unwrap_or(i32::MAX),
        });
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct QueryFieldStatisticsResponse {
    pub table_uuid: Uuid,
    pub field_uuid: Uuid,
    pub field_name: Option<String>,
    pub field_type: String,
    pub filter_type: String,
    pub depth: i32,
    pub execution_count: i64,
    pub total_duration_us: i64,
    pub average_duration_us: f64,
    pub max_duration_us: i64,
    pub total_rows: i64,
    pub last_executed_at: String,
}

#[derive(Clone, Debug, Default)]
pub struct QueryStatisticsService {
    db: DatabaseConnection,
}

impl QueryStatisticsService {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// Return aggregated filter statistics for one custom table.
    pub async fn list_by_table(
        &self,
        table_uuid: Uuid,
    ) -> Result<Vec<QueryFieldStatisticsResponse>, DbErr> {
        let statement = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            r#"
            SELECT
                statistics.table_uuid,
                statistics.field_uuid,
                fields.name AS field_name,
                statistics.field_type,
                statistics.filter_type,
                statistics.depth,
                statistics.execution_count,
                statistics.total_duration_us,
                statistics.average_duration_us,
                statistics.max_duration_us,
                statistics.total_rows,
                TO_CHAR(
                    statistics.last_executed_at AT TIME ZONE 'UTC',
                    'YYYY-MM-DD"T"HH24:MI:SS.US"Z"'
                ) AS last_executed_at
            FROM query_field_statistics AS statistics
            LEFT JOIN custom_table_fields AS fields
                ON fields.uuid = statistics.field_uuid
            WHERE statistics.query_table_uuid = $1
            ORDER BY statistics.execution_count DESC, statistics.average_duration_us DESC
            "#,
            [table_uuid.into()],
        );

        self.db
            .query_all(statement)
            .await?
            .into_iter()
            .map(|row| {
                Ok(QueryFieldStatisticsResponse {
                    table_uuid: row.try_get("", "table_uuid")?,
                    field_uuid: row.try_get("", "field_uuid")?,
                    field_name: row.try_get("", "field_name")?,
                    field_type: row.try_get("", "field_type")?,
                    filter_type: row.try_get("", "filter_type")?,
                    depth: row.try_get("", "depth")?,
                    execution_count: row.try_get("", "execution_count")?,
                    total_duration_us: row.try_get("", "total_duration_us")?,
                    average_duration_us: row.try_get("", "average_duration_us")?,
                    max_duration_us: row.try_get("", "max_duration_us")?,
                    total_rows: row.try_get("", "total_rows")?,
                    last_executed_at: row.try_get("", "last_executed_at")?,
                })
            })
            .collect()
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
        // Always acquire conflicting row locks in the same order across concurrent
        // measurements. HashSet iteration order is intentionally unspecified.
        let mut usages = measurement.fields.into_iter().collect::<Vec<_>>();
        usages.sort_by(|a, b| {
            (
                a.query_table_uuid,
                a.field_uuid,
                &a.filter_type,
                a.depth,
            )
                .cmp(&(
                    b.query_table_uuid,
                    b.field_uuid,
                    &b.filter_type,
                    b.depth,
                ))
        });

        let fields = serde_json::to_value(usages)
            .map_err(|error| DbErr::Custom(format!("failed to serialize query statistics: {error}")))?;

        let statement = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            r#"
            INSERT INTO query_field_statistics (
                table_uuid,
                query_table_uuid,
                field_uuid,
                field_type,
                filter_type,
                depth,
                execution_count,
                total_duration_us,
                average_duration_us,
                max_duration_us,
                total_rows,
                last_executed_at
            )
            SELECT
                usage.table_uuid,
                usage.query_table_uuid,
                usage.field_uuid,
                usage.field_type,
                usage.filter_type,
                usage.depth,
                1,
                $2,
                $2,
                $2,
                $3,
                CURRENT_TIMESTAMP
            FROM jsonb_to_recordset($1::jsonb) AS usage(
                table_uuid UUID,
                query_table_uuid UUID,
                field_uuid UUID,
                field_type TEXT,
                filter_type TEXT,
                depth INTEGER
            )
            ORDER BY
                usage.query_table_uuid,
                usage.field_uuid,
                usage.filter_type,
                usage.depth
            ON CONFLICT (query_table_uuid, field_uuid, filter_type, depth)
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
