use uuid::Uuid;
use crate::{dashboard::{CreateWidget, UpdateWidget}, error::AppError};
use super::super::repository::DashboardRepository;
use super::{calculation::DashboardCalculationService, search::DashboardSearchService};

#[derive(Clone)]
pub struct DashboardWidgetService { repository: DashboardRepository, search_service: DashboardSearchService, calculation_service: DashboardCalculationService }
impl DashboardWidgetService {
    pub fn new(repository: DashboardRepository, search_service: DashboardSearchService, calculation_service: DashboardCalculationService) -> Self { Self { repository, search_service, calculation_service } }
    pub async fn list(&self, row_id: Uuid) -> Result<Vec<crate::entities::dashboard_widgets::Model>, AppError> { Ok(self.repository.list_widgets(row_id).await?) }
    pub async fn get(&self, id: Uuid) -> Result<crate::entities::dashboard_widgets::Model, AppError> { self.repository.find_widget(id).await?.ok_or_else(||AppError::Validation(format!("dashboard widget {id} not found"))) }
    pub async fn create(&self, row_id: Uuid, p: CreateWidget) -> Result<crate::entities::dashboard_widgets::Model, AppError> { if self.repository.find_row(row_id).await?.is_none(){return Err(AppError::Validation(format!("dashboard row {row_id} not found")));} validate_widget(&p.widget_type,&p.frequency,&p.calculation_scope,&p.name)?; Ok(self.repository.create_widget(row_id,p).await?) }
    pub async fn update(&self, id: Uuid, p: UpdateWidget) -> Result<crate::entities::dashboard_widgets::Model, AppError> { let model=self.get(id).await?; validate_widget(p.widget_type.as_deref().unwrap_or(&model.widget_type),p.frequency.as_deref().unwrap_or(&model.frequency),p.calculation_scope.as_deref().unwrap_or(&model.calculation_scope),p.name.as_deref().unwrap_or(&model.name))?; Ok(self.repository.save_widget(model,p).await?) }
    pub async fn delete(&self, id: Uuid) -> Result<(), AppError> { self.get(id).await?; self.repository.delete_widget(id).await?; Ok(()) }
    pub async fn searches(&self,id:Uuid)->Result<Vec<crate::entities::dashboard_searches::Model>,AppError>{self.get(id).await?;self.search_service.list(id).await}
    pub async fn calculations(&self,id:Uuid)->Result<Vec<crate::entities::dashboard_calculations::Model>,AppError>{self.get(id).await?;self.calculation_service.list(id).await}
}
fn validate_widget(kind:&str,frequency:&str,scope:&str,name:&str)->Result<(),AppError>{if name.trim().is_empty(){return Err(AppError::Validation("widget name is required".into()));} if !matches!(kind,"kpi"|"chart"){return Err(AppError::Validation("widget_type must be 'kpi' or 'chart'".into()));} if !matches!(frequency,"day"|"month"|"year"){return Err(AppError::Validation("frequency must be 'day', 'month' or 'year'".into()));} if !matches!(scope,"period"|"global"){return Err(AppError::Validation("calculation_scope must be 'period' or 'global'".into()));} Ok(())}
