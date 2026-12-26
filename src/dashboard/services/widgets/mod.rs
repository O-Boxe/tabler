pub mod base;
pub mod config;
pub mod contract;
pub mod execution;
pub mod global;
pub mod periodic;

use crate::{
    custom_tables::{records::CustomTableRecordService, repository::SeaOrmCustomTableRepository},
    dashboard::{
        repository::DashboardRepository,
        services::{calculation::DashboardCalculationService, search::DashboardSearchService},
        WidgetTestResult,
    },
    error::AppError,
};
use uuid::Uuid;
use std::collections::HashMap;
use serde_json::Value;
use crate::custom_tables::records::CustomTableRecordResponse;
use std::collections::HashMap;
use serde_json::Value;
use crate::custom_tables::records::CustomTableRecordResponse;

use base::DashboardWidgetBase;
use contract::DashboardWidget;

#[derive(Clone)]
pub struct DashboardWidgets {
    common: DashboardWidgetBase,
}

impl DashboardWidgets {
    pub fn new(
        repository: DashboardRepository,
        search_service: DashboardSearchService,
        calculation_service: DashboardCalculationService,
        record_service: CustomTableRecordService<SeaOrmCustomTableRepository>,
    ) -> Self {
        Self { common: DashboardWidgetBase::new(repository, search_service, calculation_service, record_service) }
    }

    pub fn validate_config(&self, widget_type: &str, frequency: &str, name: &str) -> Result<(), AppError> {
        self.widget_for_type(widget_type)?.validate_config(widget_type, frequency, name)
    }

    pub async fn delete(&self, widget_id: Uuid, widget_type: &str) -> Result<(), AppError> {
        self.widget_for_type(widget_type)?.delete(widget_id).await
    }

    pub async fn get_data(
        &self,
        widget_id: Uuid,
        widget_type: &str,
        role_filters: HashMap<Uuid, Value>,
        portal_record: Option<&CustomTableRecordResponse>,
        is_portal: bool,
    ) -> Result<WidgetTestResult, AppError> {
        self.widget_for_type(widget_type)?.get_data(widget_id, role_filters, portal_record, is_portal).await
    }

    fn widget_for_type(&self, widget_type: &str) -> Result<Box<dyn DashboardWidget>, AppError> {
        let widget: Box<dyn DashboardWidget> = match widget_type {
            "kpi" => Box::new(global::KpiWidget::new(global::GlobalWidgetBase::new(self.common.clone()))),
            "pie_chart" => Box::new(global::PieChartWidget::new(global::GlobalWidgetBase::new(self.common.clone()))),
            "chart" => Box::new(periodic::LineChartWidget::new(periodic::PeriodicWidgetBase::new(self.common.clone()))),
            "bar_chart" => Box::new(periodic::BarChartWidget::new(periodic::PeriodicWidgetBase::new(self.common.clone()))),
            "area_chart" => Box::new(periodic::AreaChartWidget::new(periodic::PeriodicWidgetBase::new(self.common.clone()))),
            _ => return Err(AppError::Validation(format!("unsupported widget type '{widget_type}'"))),
        };
        Ok(widget)
    }
}
