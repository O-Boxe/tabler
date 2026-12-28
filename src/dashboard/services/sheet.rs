use super::super::repository::DashboardRepository;
use crate::{
    dashboard::{CreateSheet, UpdateSheet},
    error::AppError,
};
use uuid::Uuid;
use sea_orm::DatabaseTransaction;
use sea_orm::DatabaseTransaction;

#[derive(Clone)]
pub struct DashboardSheetService {
    repository: DashboardRepository,
}
impl DashboardSheetService {
    pub fn new(repository: DashboardRepository) -> Self {
        Self { repository }
    }
    pub async fn list(&self) -> Result<Vec<crate::entities::dashboard_sheets::Model>, AppError> {
        Ok(self.repository.list_sheets().await?)
    }
    pub async fn get(
        &self,
        id: Uuid,
    ) -> Result<crate::entities::dashboard_sheets::Model, AppError> {
        self.repository
            .find_sheet(id)
            .await?
            .ok_or_else(|| AppError::Validation(format!("dashboard sheet {id} not found")))
    }
    pub async fn create(
        &self,
        p: CreateSheet,
    ) -> Result<crate::entities::dashboard_sheets::Model, AppError> {
        let name = p.name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("sheet name is required".into()));
        }
        Ok(self.repository.create_sheet(name.into()).await?)
    }
    pub async fn create_in_transaction(&self, p: CreateSheet, transaction: &DatabaseTransaction) -> Result<crate::entities::dashboard_sheets::Model, AppError> {
        let name = p.name.trim();
        if name.is_empty() { return Err(AppError::Validation("sheet name is required".into())); }
        Ok(self.repository.create_sheet_in_transaction(name.into(), transaction).await?)
    }
    pub async fn update(
        &self,
        id: Uuid,
        p: UpdateSheet,
    ) -> Result<crate::entities::dashboard_sheets::Model, AppError> {
        let model = self.get(id).await?;
        let name = p.name.unwrap_or(model.name.clone());
        if name.trim().is_empty() {
            return Err(AppError::Validation("sheet name is required".into()));
        }
        Ok(self
            .repository
            .save_sheet(model, name.trim().into())
            .await?)
    }
    pub async fn delete(&self, id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        self.repository.delete_sheet(id).await?;
        Ok(())
    }
}
