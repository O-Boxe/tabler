use super::super::repository::DashboardRepository;
use super::{calculation::DashboardCalculationService, search::DashboardSearchService};
use crate::{
    dashboard::{CreateWidget, UpdateWidget, WidgetPayload, WidgetDetails},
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
    pub async fn get_model(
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
        let model = self.get_model(id).await?;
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
        self.repository.delete_widget_full(id).await?;
        Ok(())
    }

    pub async fn get(&self, id: Uuid) -> Result<WidgetDetails, AppError> {
        let widget = self.get_model(id).await?;
        let searches = self.search_service.list(id).await?;
        let calculations = self.calculation_service.list(id).await?;
        Ok(WidgetDetails { widget, searches, calculations })
    }

    pub async fn create_full(&self, row_id: Uuid, payload: WidgetPayload) -> Result<WidgetDetails, AppError> {
        let row = self.repository.find_row(row_id).await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {row_id} not found")))?;
        let widgets = self.repository.list_widgets(row_id).await?;
        if widgets.len() >= row.columns_count as usize {
            return Err(AppError::Validation("this row has no available widget cell".into()));
        }
        validate_widget(
            &payload.widget.widget_type,
            &payload.widget.frequency,
            &payload.widget.calculation_scope,
            &payload.widget.name,
        )?;
        Ok(self.repository.create_widget_full(row_id, payload).await?)
    }

    pub async fn update_full(&self, id: Uuid, payload: WidgetPayload) -> Result<WidgetDetails, AppError> {
        let current = self.get_model(id).await?;
        validate_widget(
            &payload.widget.widget_type,
            &payload.widget.frequency,
            &payload.widget.calculation_scope,
            &payload.widget.name,
        )?;
        // Validate nested payload references before opening the write transaction.
        for search in &payload.searches {
            if search.name.trim().is_empty() {
                return Err(AppError::Validation("search name is required".into()));
            }
            if self.repository.find_table(search.table_uuid).await?.is_none() {
                return Err(AppError::Validation(format!("custom table {} not found", search.table_uuid)));
            }
            let field = self.repository.find_field(search.date_field_uuid).await?
                .ok_or_else(|| AppError::Validation(format!("date field {} not found", search.date_field_uuid)))?;
            if field.table_uuid != search.table_uuid {
                return Err(AppError::Validation("date field must belong to the selected custom table".into()));
            }
            if payload.widget.frequency == "day" && field.r#type != "date_time" {
                return Err(AppError::Validation("daily dashboard searches require a date_time field".into()));
            }
            if payload.widget.frequency != "day" && !matches!(field.r#type.as_str(), "date" | "date_time" | "created_at" | "updated_at") {
                return Err(AppError::Validation("dashboard date field must be a date or datetime field".into()));
            }
        }
        for calculation in &payload.calculations {
            let source = matches!(calculation.operation.as_str(), "sum" | "average");
            let binary = matches!(calculation.operation.as_str(), "add" | "subtract" | "multiply" | "divide");
            if !source && !binary {
                return Err(AppError::Validation(format!("unsupported calculation operation '{}'", calculation.operation)));
            }
            if source && (calculation.search_uuid.is_none() || calculation.field_uuid.is_none() || calculation.left_calculation_uuid.is_some() || calculation.right_calculation_uuid.is_some()) {
                return Err(AppError::Validation("sum/average calculations require search_uuid and field_uuid only".into()));
            }
            if binary && (calculation.search_uuid.is_some() || calculation.field_uuid.is_some() || calculation.left_calculation_uuid.is_none() || calculation.right_calculation_uuid.is_none()) {
                return Err(AppError::Validation("combined calculations require left and right calculation UUIDs only".into()));
            }
        }
        let _ = current;
        self.repository.update_widget_full(id, payload).await.map_err(AppError::from)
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
