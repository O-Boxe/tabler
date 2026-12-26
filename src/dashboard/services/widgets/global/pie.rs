use async_trait::async_trait;
use uuid::Uuid;
use std::collections::HashMap;
use serde_json::Value;
use crate::custom_tables::records::CustomTableRecordResponse;
use std::collections::HashMap;
use serde_json::Value;
use crate::custom_tables::records::CustomTableRecordResponse;

use crate::{dashboard::WidgetTestResult, error::AppError};
use super::super::contract::DashboardWidget;
use super::base::GlobalWidgetBase;

#[derive(Clone)]
pub struct PieChartWidget {
    base: GlobalWidgetBase,
}

impl PieChartWidget {
    pub fn new(base: GlobalWidgetBase) -> Self { Self { base } }
}

#[async_trait]
impl DashboardWidget for PieChartWidget {
    fn validate_config(&self, widget_type: &str, frequency: &str, name: &str) -> Result<(), AppError> {
        self.base.validate_config(widget_type, frequency, name)
    }

    async fn delete(&self, id: Uuid) -> Result<(), AppError> { self.base.delete(id).await }

    async fn get_data(&self, id: Uuid, role_filters: HashMap<Uuid, Value>, portal_record: Option<&CustomTableRecordResponse>, is_portal: bool) -> Result<WidgetTestResult, AppError> {
        self.base.get_data(id, "pie_chart", role_filters, portal_record, is_portal).await
    }
}
