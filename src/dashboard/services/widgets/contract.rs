use async_trait::async_trait;
use uuid::Uuid;

use crate::{dashboard::WidgetTestResult, error::AppError};

#[async_trait]
pub trait DashboardWidget: Send + Sync {
    fn validate_config(&self, widget_type: &str, frequency: &str, name: &str) -> Result<(), AppError>;
    async fn delete(&self, widget_id: Uuid) -> Result<(), AppError>;
    async fn get_data(&self, widget_id: Uuid) -> Result<WidgetTestResult, AppError>;
}
