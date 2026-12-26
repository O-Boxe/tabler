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

use super::{config::{scope_for_widget_type, validate_widget}, execution::execute_widget_data};

#[derive(Clone)]
pub struct DashboardWidgetBase {
    pub(crate) repository: DashboardRepository,
    pub(crate) search_service: DashboardSearchService,
    pub(crate) calculation_service: DashboardCalculationService,
    pub(crate) record_service: CustomTableRecordService<SeaOrmCustomTableRepository>,
}

impl DashboardWidgetBase {
    pub fn new(
        repository: DashboardRepository,
        search_service: DashboardSearchService,
        calculation_service: DashboardCalculationService,
        record_service: CustomTableRecordService<SeaOrmCustomTableRepository>,
    ) -> Self {
        Self { repository, search_service, calculation_service, record_service }
    }

    pub fn validate_config(&self, widget_type: &str, frequency: &str, name: &str) -> Result<(), AppError> {
        let scope = scope_for_widget_type(widget_type)?;
        validate_widget(widget_type, frequency, scope, name)
    }

    pub async fn delete(&self, widget_id: Uuid) -> Result<(), AppError> {
        self.repository.find_widget(widget_id).await?
            .ok_or_else(|| AppError::Validation(format!("dashboard widget {widget_id} not found")))?;
        self.repository.delete_widget_full(widget_id).await?;
        Ok(())
    }

    pub async fn get_data(&self, widget_id: Uuid, widget_type: &str, role_filters: HashMap<Uuid, Value>, portal_record: Option<&CustomTableRecordResponse>, is_portal: bool) -> Result<WidgetTestResult, AppError> {
        let scope = scope_for_widget_type(widget_type)?;
        execute_widget_data(
            widget_id,
            &self.repository,
            &self.search_service,
            &self.calculation_service,
            &self.record_service,
            scope,
            role_filters,
            portal_record,
            is_portal,
        ).await
    }
}
