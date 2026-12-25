use crate::{dashboard::WidgetTestResult, error::AppError};
use uuid::Uuid;

use super::super::{base::DashboardWidgetBase, contract::DashboardWidget};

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

#[derive(Clone)]
pub struct LineChartWidget { pub(crate) base: PeriodicWidgetBase }
#[derive(Clone)]
pub struct BarChartWidget { pub(crate) base: PeriodicWidgetBase }
#[derive(Clone)]
pub struct AreaChartWidget { pub(crate) base: PeriodicWidgetBase }

impl LineChartWidget { pub fn new(base: PeriodicWidgetBase) -> Self { Self { base } } }
impl BarChartWidget { pub fn new(base: PeriodicWidgetBase) -> Self { Self { base } } }
impl AreaChartWidget { pub fn new(base: PeriodicWidgetBase) -> Self { Self { base } } }

macro_rules! impl_periodic_widget {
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

impl_periodic_widget!(LineChartWidget, "chart");
impl_periodic_widget!(BarChartWidget, "bar_chart");
impl_periodic_widget!(AreaChartWidget, "area_chart");
