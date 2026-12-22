use super::super::repository::DashboardRepository;
use crate::{
    dashboard::{CreateSearch, UpdateSearch},
    error::AppError,
};
use uuid::Uuid;

#[derive(Clone)]
pub struct DashboardSearchService {
    repository: DashboardRepository,
}
impl DashboardSearchService {
    pub fn new(repository: DashboardRepository) -> Self {
        Self { repository }
    }
    pub async fn list(
        &self,
        widget_id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_searches::Model>, AppError> {
        Ok(self.repository.list_searches(widget_id).await?)
    }
    pub async fn get(
        &self,
        id: Uuid,
    ) -> Result<crate::entities::dashboard_searches::Model, AppError> {
        self.repository
            .find_search(id)
            .await?
            .ok_or_else(|| AppError::Validation(format!("dashboard search {id} not found")))
    }
    pub async fn create(
        &self,
        widget_id: Uuid,
        p: CreateSearch,
    ) -> Result<crate::entities::dashboard_searches::Model, AppError> {
        if self.repository.find_widget(widget_id).await?.is_none() {
            return Err(AppError::Validation(format!(
                "dashboard widget {widget_id} not found"
            )));
        }
        if p.name.trim().is_empty() {
            return Err(AppError::Validation("search name is required".into()));
        }
        if self.repository.find_table(p.table_uuid).await?.is_none() {
            return Err(AppError::Validation(format!(
                "custom table {} not found",
                p.table_uuid
            )));
        }
        let field = self
            .repository
            .find_field(p.date_field_uuid)
            .await?
            .ok_or_else(|| {
                AppError::Validation(format!("date field {} not found", p.date_field_uuid))
            })?;
        if field.table_uuid != p.table_uuid {
            return Err(AppError::Validation(
                "date field must belong to the selected custom table".into(),
            ));
        }
        let widget = self
            .repository
            .find_widget(widget_id)
            .await?
            .ok_or_else(|| {
                AppError::Validation(format!("dashboard widget {widget_id} not found"))
            })?;
        if widget.frequency == "day" && field.r#type != "date_time" {
            return Err(AppError::Validation(
                "daily dashboard searches require a date_time field".into(),
            ));
        }
        if widget.frequency != "day"
            && !matches!(
                field.r#type.as_str(),
                "date" | "date_time" | "created_at" | "updated_at"
            )
        {
            return Err(AppError::Validation(
                "dashboard date field must be a date or datetime field".into(),
            ));
        }
        Ok(self.repository.create_search(widget_id, p).await?)
    }
    pub async fn update(
        &self,
        id: Uuid,
        p: UpdateSearch,
    ) -> Result<crate::entities::dashboard_searches::Model, AppError> {
        let model = self.get(id).await?;
        let table_id = p.table_uuid.unwrap_or(model.table_uuid);
        let date_id = p.date_field_uuid.unwrap_or(model.date_field_uuid);
        if self.repository.find_table(table_id).await?.is_none() {
            return Err(AppError::Validation(format!(
                "custom table {table_id} not found"
            )));
        }
        let field = self
            .repository
            .find_field(date_id)
            .await?
            .ok_or_else(|| AppError::Validation(format!("date field {date_id} not found")))?;
        if field.table_uuid != table_id {
            return Err(AppError::Validation(
                "date field must belong to the selected custom table".into(),
            ));
        }
        let widget = self
            .repository
            .find_widget(model.widget_uuid)
            .await?
            .ok_or_else(|| {
                AppError::Validation(format!("dashboard widget {} not found", model.widget_uuid))
            })?;
        if widget.frequency == "day" && field.r#type != "date_time" {
            return Err(AppError::Validation(
                "daily dashboard searches require a date_time field".into(),
            ));
        }
        if widget.frequency != "day"
            && !matches!(
                field.r#type.as_str(),
                "date" | "date_time" | "created_at" | "updated_at"
            )
        {
            return Err(AppError::Validation(
                "dashboard date field must be a date or datetime field".into(),
            ));
        }
        Ok(self.repository.save_search(model, p).await?)
    }
    pub async fn delete(&self, id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        self.repository.delete_search(id).await?;
        Ok(())
    }
}
