use std::{collections::HashSet, time::Instant};

use sea_orm::{ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, Statement};
use serde::Serialize;
use uuid::Uuid;

/// Agrégat d'une écriture sur un champ de table personnalisée.
#[derive(Clone, Debug, Hash, PartialEq, Eq, Serialize)]
struct WriteFieldUsage {
    table_uuid: Uuid,
    field_uuid: Uuid,
    operation: String,
    usage_type: String,
}

pub struct WriteMeasurement {
    started_at: Instant,
    fields: HashSet<WriteFieldUsage>,
}

impl WriteMeasurement {
    fn new() -> Self {
        Self { started_at: Instant::now(), fields: HashSet::new() }
    }

    /// usage_type vaut "written" pour un champ écrit et "predicate" pour un champ
    /// utilisé pour cibler les lignes modifiées/supprimées.
    pub fn add_field(
        &mut self,
        table_uuid: Uuid,
        field_uuid: Uuid,
        operation: impl Into<String>,
        usage_type: impl Into<String>,
    ) {
        self.fields.insert(WriteFieldUsage {
            table_uuid,
            field_uuid,
            operation: operation.into(),
            usage_type: usage_type.into(),
        });
    }
}

#[derive(Clone, Debug, Default)]
pub struct WriteStatisticsService {
    db: DatabaseConnection,
}

impl WriteStatisticsService {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    pub fn start(&self) -> WriteMeasurement {
        WriteMeasurement::new()
    }

    /// Persiste un agrégat par champ touché. Le tri impose un ordre de verrouillage
    /// stable entre les upserts concurrents, comme pour les statistiques de lecture.
    pub async fn end(
        &self,
        measurement: WriteMeasurement,
        affected_rows: u64,
    ) -> Result<(), DbErr> {
        if measurement.fields.is_empty() {
            return Ok(());
        }

        let duration_us = measurement.started_at.elapsed().as_micros().min(i64::MAX as u128) as i64;
        let affected_rows = affected_rows.min(i64::MAX as u64) as i64;
        let mut usages = measurement.fields.into_iter().collect::<Vec<_>>();
        usages.sort_by(|a, b| {
            (&a.table_uuid, &a.field_uuid, &a.operation, &a.usage_type)
                .cmp(&(&b.table_uuid, &b.field_uuid, &b.operation, &b.usage_type))
        });

        let payload = serde_json::to_value(usages)
            .map_err(|error| DbErr::Custom(format!("failed to serialize write statistics: {error}")))?;

        let statement = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            r#"
            INSERT INTO write_field_statistics (
                table_uuid, field_uuid, operation, usage_type,
                execution_count, total_duration_us, average_duration_us,
                max_duration_us, total_rows, last_executed_at
            )
            SELECT
                usage.table_uuid, usage.field_uuid, usage.operation, usage.usage_type,
                1, $2, $2, $2, $3, CURRENT_TIMESTAMP
            FROM jsonb_to_recordset($1::jsonb) AS usage(
                table_uuid UUID,
                field_uuid UUID,
                operation TEXT,
                usage_type TEXT
            )
            ORDER BY usage.table_uuid, usage.field_uuid, usage.operation, usage.usage_type
            ON CONFLICT (table_uuid, field_uuid, operation, usage_type)
            DO UPDATE SET
                execution_count = write_field_statistics.execution_count + 1,
                total_duration_us = write_field_statistics.total_duration_us + EXCLUDED.total_duration_us,
                average_duration_us = (
                    (write_field_statistics.average_duration_us * write_field_statistics.execution_count)
                    + EXCLUDED.total_duration_us
                ) / (write_field_statistics.execution_count + 1),
                max_duration_us = GREATEST(
                    write_field_statistics.max_duration_us,
                    EXCLUDED.max_duration_us
                ),
                total_rows = write_field_statistics.total_rows + EXCLUDED.total_rows,
                last_executed_at = CURRENT_TIMESTAMP
            "#,
            [payload.into(), duration_us.into(), affected_rows.into()],
        );

        self.db.execute(statement).await?;
        Ok(())
    }
}


#[derive(Clone, Debug, Serialize)]
pub struct WriteFieldStatisticsResponse {
    pub table_uuid: Uuid,
    pub field_uuid: Uuid,
    pub field_name: Option<String>,
    pub operation: String,
    pub usage_type: String,
    pub execution_count: i64,
    pub total_duration_us: i64,
    pub average_duration_us: f64,
    pub max_duration_us: i64,
    pub total_rows: i64,
    pub last_executed_at: String,
}

impl WriteStatisticsService {
    pub async fn list_by_table(
        &self,
        table_uuid: Uuid,
    ) -> Result<Vec<WriteFieldStatisticsResponse>, DbErr> {
        let statement = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            r#"
            SELECT
                statistics.table_uuid,
                statistics.field_uuid,
                fields.name AS field_name,
                statistics.operation,
                statistics.usage_type,
                statistics.execution_count,
                statistics.total_duration_us,
                statistics.average_duration_us,
                statistics.max_duration_us,
                statistics.total_rows,
                TO_CHAR(
                    statistics.last_executed_at AT TIME ZONE 'UTC',
                    'YYYY-MM-DD"T"HH24:MI:SS.US"Z"'
                ) AS last_executed_at
            FROM write_field_statistics AS statistics
            LEFT JOIN custom_table_fields AS fields
                ON fields.uuid = statistics.field_uuid
            WHERE statistics.table_uuid = $1
              AND NOT (
                  fields.normalized_name = 'id'
                  AND statistics.usage_type = 'written'
              )
            ORDER BY statistics.execution_count DESC, statistics.total_duration_us DESC
            "#,
            [table_uuid.into()],
        );

        self.db.query_all(statement).await?.into_iter().map(|row| {
            Ok(WriteFieldStatisticsResponse {
                table_uuid: row.try_get("", "table_uuid")?,
                field_uuid: row.try_get("", "field_uuid")?,
                field_name: row.try_get("", "field_name")?,
                operation: row.try_get("", "operation")?,
                usage_type: row.try_get("", "usage_type")?,
                execution_count: row.try_get("", "execution_count")?,
                total_duration_us: row.try_get("", "total_duration_us")?,
                average_duration_us: row.try_get("", "average_duration_us")?,
                max_duration_us: row.try_get("", "max_duration_us")?,
                total_rows: row.try_get("", "total_rows")?,
                last_executed_at: row.try_get("", "last_executed_at")?,
            })
        }).collect()
    }
}
