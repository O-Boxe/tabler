use std::str::FromStr;

use csv::WriterBuilder;
use serde_json::Value;
use uuid::Uuid;

use crate::{
    custom_tables::{
        field_type::FieldType,
        records::CustomTableRecordService,
        repository::CustomTableRepository,
    },
    error::AppError,
};

const EXPORT_PAGE_SIZE: u64 = 500;

#[derive(Clone)]
pub struct ExportService<R> {
    repository: R,
    record_service: CustomTableRecordService<R>,
}

impl<R> ExportService<R>
where
    R: CustomTableRepository + Clone,
{
    pub fn new(
        repository: R,
        record_service: CustomTableRecordService<R>,
    ) -> Self {
        Self {
            repository,
            record_service,
        }
    }

    /// Exports every record matching the supplied filters as an import-compatible CSV.
    /// The returned filename is derived from the table slug.
    pub async fn export_csv(
        &self,
        table_uuid: Uuid,
        filters: Option<Value>,
        role_filter: Option<Value>,
    ) -> Result<(String, Vec<u8>), AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| {
                AppError::Validation(format!("table {} not found", table_uuid))
            })?;

        let fields = self
            .repository
            .list_fields_by_table_uuid(table_uuid)
            .await?;

        let export_fields = fields
            .iter()
            .filter_map(|field| {
                let field_type = FieldType::from_str(&field.r#type).ok()?;

                Some((field, field_type))
            })
            .collect::<Vec<_>>();

        let mut writer = WriterBuilder::new()
            .delimiter(b',')
            .from_writer(Vec::new());

        writer
            .write_record(
                export_fields
                    .iter()
                    .map(|(field, _)| field.normalized_name.as_str()),
            )
            .map_err(|error| AppError::Validation(format!("CSV header error: {error}")))?;

        let mut offset = 0_u64;

        loop {
            let page = self
                .record_service
                .list_records_by_table_with_filter(
                    table_uuid,
                    filters.clone(),
                    role_filter.clone(),
                    Some(offset),
                    Some(EXPORT_PAGE_SIZE),
                )
                .await?;

            if page.records.is_empty() {
                break;
            }

            let page_len = page.records.len() as u64;

            for record in page.records {
                let mut row = Vec::with_capacity(export_fields.len());

                for (field, field_type) in &export_fields {
                    let value = record
                        .values
                        .get(&field.normalized_name)
                        .unwrap_or(&Value::Null);

                    let formatted = field_type
                        .format_export_value(value, &field.props)
                        .map_err(|error| {
                            AppError::Validation(format!(
                                "could not export field '{}': {error}",
                                field.name
                            ))
                        })?;

                    row.push(formatted);
                }

                writer.write_record(row).map_err(|error| {
                    AppError::Validation(format!("CSV row export error: {error}"))
                })?;
            }

            offset += page_len;
            if offset >= page.total.max(0) as u64 {
                break;
            }
        }

        let csv = writer
            .into_inner()
            .map_err(|error| AppError::Validation(format!("CSV finalization error: {error}")))?;

        // UTF-8 BOM helps spreadsheet applications recognize the encoding.
        let mut output = Vec::with_capacity(csv.len() + 3);
        output.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        output.extend_from_slice(&csv);

        let safe_slug = table.slug.chars()
            .filter(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
            .collect::<String>();
        let filename = if safe_slug.is_empty() { "export".to_string() } else { safe_slug };

        Ok((format!("{filename}.csv"), output))
    }
}
