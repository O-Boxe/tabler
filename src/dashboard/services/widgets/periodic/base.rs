use crate::{dashboard::WidgetTestResult, error::AppError};
use uuid::Uuid;

use super::super::base::DashboardWidgetBase;

#[derive(Clone)]
pub struct PeriodicWidgetBase {
    pub(crate) common: DashboardWidgetBase,
}

impl PeriodicWidgetBase {
    pub fn new(common: DashboardWidgetBase) -> Self { Self { common } }

    pub fn validate_config(&self, widget_type: &str, frequency: &str, name: &str) -> Result<(), AppError> {
        if !matches!(widget_type, "chart" | "bar_chart" | "area_chart") {
            return Err(AppError::Validation("periodic widget type is not supported".into()));
        }
        self.common.validate_config(widget_type, frequency, name)
    }

    pub async fn delete(&self, id: Uuid) -> Result<(), AppError> { self.common.delete(id).await }

    pub async fn get_data(&self, id: Uuid, widget_type: &str) -> Result<WidgetTestResult, AppError> {
        self.common.get_data(id, widget_type).await
    }
}
