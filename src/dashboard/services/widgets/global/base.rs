use crate::{dashboard::WidgetTestResult, error::AppError};
use uuid::Uuid;

use super::super::{base::DashboardWidgetBase, contract::DashboardWidget};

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

    pub async fn get_data(&self, id: Uuid, widget_type: &str) -> Result<WidgetTestResult, AppError> {
        self.common.get_data(id, widget_type).await
    }
}

#[derive(Clone)]
pub struct KpiWidget { pub(crate) base: GlobalWidgetBase }
#[derive(Clone)]
pub struct PieChartWidget { pub(crate) base: GlobalWidgetBase }

impl KpiWidget { pub fn new(base: GlobalWidgetBase) -> Self { Self { base } } }
impl PieChartWidget { pub fn new(base: GlobalWidgetBase) -> Self { Self { base } } }

macro_rules! impl_global_widget {
    ($widget:ty, $kind:literal) => {
        #[async_trait::async_trait]
        impl DashboardWidget for $widget {
            fn validate_config(&self, widget_type: &str, frequency: &str, name: &str) -> Result<(), AppError> {
                self.base.validate_config(widget_type, frequency, name)
            }
            async fn delete(&self, id: Uuid) -> Result<(), AppError> { self.base.delete(id).await }
            async fn get_data(&self, id: Uuid) -> Result<WidgetTestResult, AppError> {
                self.base.get_data(id, $kind).await
            }
        }
    };
}

impl_global_widget!(KpiWidget, "kpi");
impl_global_widget!(PieChartWidget, "pie_chart");
