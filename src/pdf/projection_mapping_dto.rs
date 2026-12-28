use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct SavePdfProjectionMappingRequest {
    pub table_uuid: Uuid,
    pub pdf_uuid: Uuid,
    pub mapping: Value,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListPdfProjectionMappingsQuery {
    pub table_uuid: Option<Uuid>,
    pub pdf_uuid: Option<Uuid>,
}
