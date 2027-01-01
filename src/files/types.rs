use chrono::{DateTime, FixedOffset};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;
use crate::entities::files;

#[derive(Debug, Clone, Serialize)]
pub struct FileResponse {
    pub uuid: Uuid,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub metadata: Value,
    pub created_at: DateTime<FixedOffset>,
}
impl From<files::Model> for FileResponse {
    fn from(file: files::Model) -> Self {
        Self { uuid: file.uuid, filename: file.filename, mime_type: file.mime_type, size_bytes: file.size_bytes, metadata: file.metadata, created_at: file.created_at }
    }
}
