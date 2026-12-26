use async_trait::async_trait;
use uuid::Uuid;
use std::collections::HashMap;
use serde_json::Value;
use crate::custom_tables::records::CustomTableRecordResponse;

use crate::{dashboard::WidgetTestResult, error::AppError};
use super::super::contract::DashboardWidget;
use super::base::PeriodicWidgetBase;

#[derive(Clone)]
pub struct AreaChartWidget { base: PeriodicWidgetBase }

impl AreaChartWidget {
    pub fn new(base: PeriodicWidgetBase) -> Self { Self { base } }
}

#[async_trait]
impl DashboardWidget for AreaChartWidget {
    fn validate_config(&self, widget_type: &str, frequency: &str, name: &str) -> Result<(), AppError> {
        self.base.validate_config(widget_type, frequency, name)
    }
    async fn delete(&self, id: Uuid) -> Result<(), AppError> { self.base.delete(id).await }
    async fn get_data(&self, id: Uuid, role_filters: HashMap<Uuid, Value>, portal_record: Option<&CustomTableRecordResponse>, is_portal: bool) -> Result<WidgetTestResult, AppError> {
        self.base.get_data(id, "area_chart", role_filters, portal_record, is_portal).await
    }
}
