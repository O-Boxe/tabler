use crate::{dashboard::WidgetTestResult, error::AppError};
use uuid::Uuid;
use std::collections::HashMap;
use serde_json::Value;
use crate::custom_tables::records::CustomTableRecordResponse;
use std::collections::HashMap;
use serde_json::Value;
use crate::custom_tables::records::CustomTableRecordResponse;

use super::super::base::DashboardWidgetBase;

#[derive(Clone)]
pub struct GlobalWidgetBase {
    pub(crate) common: DashboardWidgetBase,
}

impl GlobalWidgetBase {
    pub fn new(common: DashboardWidgetBase) -> Self { Self { common } }

    pub fn validate_config(&self, widget_type: &str, frequency: &str, name: &str) -> Result<(), AppError> {
        if !matches!(widget_type, "kpi" | "pie_chart") {
            return Err(AppError::Validation("global widget type is not supported".into()));
        }
        self.common.validate_config(widget_type, frequency, name)
    }

    pub async fn delete(&self, id: Uuid) -> Result<(), AppError> { self.common.delete(id).await }

    pub async fn get_data(&self, id: Uuid, widget_type: &str, role_filters: HashMap<Uuid, Value>, portal_record: Option<&CustomTableRecordResponse>, is_portal: bool) -> Result<WidgetTestResult, AppError> {
        self.common.get_data(id, widget_type, role_filters, portal_record, is_portal).await
    }
}
