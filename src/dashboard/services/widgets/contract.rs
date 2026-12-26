use async_trait::async_trait;
use uuid::Uuid;
use std::collections::HashMap;
use serde_json::Value;
use crate::custom_tables::records::CustomTableRecordResponse;
use std::collections::HashMap;
use serde_json::Value;
use crate::custom_tables::records::CustomTableRecordResponse;

use crate::{dashboard::WidgetTestResult, error::AppError};

#[async_trait]
pub trait DashboardWidget: Send + Sync {
    fn validate_config(&self, widget_type: &str, frequency: &str, name: &str) -> Result<(), AppError>;
    async fn delete(&self, widget_id: Uuid) -> Result<(), AppError>;
    async fn get_data(&self, widget_id: Uuid, role_filters: HashMap<Uuid, Value>, portal_record: Option<&CustomTableRecordResponse>, is_portal: bool) -> Result<WidgetTestResult, AppError>;
}
