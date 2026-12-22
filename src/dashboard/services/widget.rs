use super::super::repository::DashboardRepository;
use super::{calculation::DashboardCalculationService, search::DashboardSearchService};
use crate::{
    dashboard::{CreateWidget, UpdateWidget},
    error::AppError,
};
use uuid::Uuid;

#[derive(Clone)]
pub struct DashboardWidgetService {
    repository: DashboardRepository,
    search_service: DashboardSearchService,
    calculation_service: DashboardCalculationService,
}
impl DashboardWidgetService {
    pub fn new(
        repository: DashboardRepository,
        search_service: DashboardSearchService,
        calculation_service: DashboardCalculationService,
    ) -> Self {
        Self {
            repository,
            search_service,
            calculation_service,
        }
    }
    pub async fn list(
        &self,
        row_id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_widgets::Model>, AppError> {
        Ok(self.repository.list_widgets(row_id).await?)
    }
    pub async fn get(
        &self,
        id: Uuid,
    ) -> Result<crate::entities::dashboard_widgets::Model, AppError> {
        self.repository
            .find_widget(id)
            .await?
            .ok_or_else(|| AppError::Validation(format!("dashboard widget {id} not found")))
    }
    pub async fn create(
        &self,
        row_id: Uuid,
        p: CreateWidget,
    ) -> Result<crate::entities::dashboard_widgets::Model, AppError> {
        let row = self
            .repository
            .find_row(row_id)
            .await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {row_id} not found")))?;
        let widgets = self.repository.list_widgets(row_id).await?;
        if widgets.len() >= row.columns_count as usize {
            return Err(AppError::Validation(
                "this row has no available widget cell".into(),
            ));
        }
        validate_widget(&p.widget_type, &p.frequency, &p.calculation_scope, &p.name)?;
        Ok(self.repository.create_widget(row_id, p).await?)
    }
    pub async fn update(
        &self,
        id: Uuid,
        p: UpdateWidget,
    ) -> Result<crate::entities::dashboard_widgets::Model, AppError> {
        let model = self.get(id).await?;
        validate_widget(
            p.widget_type.as_deref().unwrap_or(&model.widget_type),
            p.frequency.as_deref().unwrap_or(&model.frequency),
            p.calculation_scope
                .as_deref()
                .unwrap_or(&model.calculation_scope),
            p.name.as_deref().unwrap_or(&model.name),
        )?;
        Ok(self.repository.save_widget(model, p).await?)
    }
    pub async fn delete(&self, id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        self.repository.delete_widget(id).await?;
        Ok(())
    }
    pub async fn create_search(
        &self,
        id: Uuid,
        p: crate::dashboard::CreateSearch,
    ) -> Result<crate::entities::dashboard_searches::Model, AppError> {
        self.get(id).await?;
        self.search_service.create(id, p).await
    }
    pub async fn update_search(
        &self,
        id: Uuid,
        search_id: Uuid,
        p: crate::dashboard::UpdateSearch,
    ) -> Result<crate::entities::dashboard_searches::Model, AppError> {
        self.get(id).await?;
        let search = self.search_service.get(search_id).await?;
        if search.widget_uuid != id {
            return Err(AppError::Validation(
                "search does not belong to this widget".into(),
            ));
        }
        self.search_service.update(search_id, p).await
    }
    pub async fn delete_search(&self, id: Uuid, search_id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        let search = self.search_service.get(search_id).await?;
        if search.widget_uuid != id {
            return Err(AppError::Validation(
                "search does not belong to this widget".into(),
            ));
        }
        self.search_service.delete(search_id).await
    }
    pub async fn create_calculation(
        &self,
        id: Uuid,
        p: crate::dashboard::CreateCalculation,
    ) -> Result<crate::entities::dashboard_calculations::Model, AppError> {
        self.get(id).await?;
        self.calculation_service.create(id, p).await
    }
    pub async fn update_calculation(
        &self,
        id: Uuid,
        calculation_id: Uuid,
        p: crate::dashboard::UpdateCalculation,
    ) -> Result<crate::entities::dashboard_calculations::Model, AppError> {
        self.get(id).await?;
        let calculation = self.calculation_service.get(calculation_id).await?;
        if calculation.widget_uuid != id {
            return Err(AppError::Validation(
                "calculation does not belong to this widget".into(),
            ));
        }
        self.calculation_service.update(calculation_id, p).await
    }
    pub async fn delete_calculation(&self, id: Uuid, calculation_id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        let calculation = self.calculation_service.get(calculation_id).await?;
        if calculation.widget_uuid != id {
            return Err(AppError::Validation(
                "calculation does not belong to this widget".into(),
            ));
        }
        self.calculation_service.delete(calculation_id).await
    }
    pub async fn searches(
        &self,
        id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_searches::Model>, AppError> {
        self.get(id).await?;
        self.search_service.list(id).await
    }
    pub async fn calculations(
        &self,
        id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_calculations::Model>, AppError> {
        self.get(id).await?;
        self.calculation_service.list(id).await
    }
}
fn validate_widget(kind: &str, frequency: &str, scope: &str, name: &str) -> Result<(), AppError> {
    if name.trim().is_empty() {
        return Err(AppError::Validation("widget name is required".into()));
    }
    if !matches!(kind, "kpi" | "chart") {
        return Err(AppError::Validation(
            "widget_type must be 'kpi' or 'chart'".into(),
        ));
    }
    if !matches!(frequency, "day" | "month" | "year") {
        return Err(AppError::Validation(
            "frequency must be 'day', 'month' or 'year'".into(),
        ));
    }
    if !matches!(scope, "period" | "global") {
        return Err(AppError::Validation(
            "calculation_scope must be 'period' or 'global'".into(),
        ));
    }
    Ok(())
}
