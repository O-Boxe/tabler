use super::super::repository::DashboardRepository;
use crate::{
    dashboard::{CreateRow, UpdateRow},
    error::AppError,
};
use uuid::Uuid;
use sea_orm::DatabaseTransaction;
use sea_orm::DatabaseTransaction;

#[derive(Clone)]
pub struct DashboardRowService {
    repository: DashboardRepository,
}
impl DashboardRowService {
    pub fn new(repository: DashboardRepository) -> Self {
        Self { repository }
    }
    pub async fn list(
        &self,
        sheet_id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_rows::Model>, AppError> {
        Ok(self.repository.list_rows(sheet_id).await?)
    }
    pub async fn get(&self, id: Uuid) -> Result<crate::entities::dashboard_rows::Model, AppError> {
        self.repository
            .find_row(id)
            .await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {id} not found")))
    }
    pub async fn create(
        &self,
        sheet_id: Uuid,
        p: CreateRow,
    ) -> Result<crate::entities::dashboard_rows::Model, AppError> {
        if self.repository.find_sheet(sheet_id).await?.is_none() {
            return Err(AppError::Validation(format!(
                "dashboard sheet {sheet_id} not found"
            )));
        }
        if !(1..=4).contains(&p.columns_count) {
            return Err(AppError::Validation(
                "columns_count must be between 1 and 4".into(),
            ));
        }
        Ok(self
            .repository
            .create_row(sheet_id, p.position, p.columns_count)
            .await?)
    }
    pub async fn create_in_transaction(&self, sheet_id: Uuid, p: CreateRow, transaction: &DatabaseTransaction) -> Result<crate::entities::dashboard_rows::Model, AppError> {
        if !(1..=4).contains(&p.columns_count) { return Err(AppError::Validation("columns_count must be between 1 and 4".into())); }
        if self.repository.find_sheet_in_transaction(sheet_id, transaction).await?.is_none() {
            return Err(AppError::Validation(format!("dashboard sheet {sheet_id} not found")));
        }
        Ok(self.repository.create_row_in_transaction(sheet_id, p.position, p.columns_count, transaction).await?)
    }
    pub async fn update(
        &self,
        id: Uuid,
        p: UpdateRow,
    ) -> Result<crate::entities::dashboard_rows::Model, AppError> {
        let model = self.get(id).await?;
        if p.columns_count.is_some_and(|v| !(1..=4).contains(&v)) {
            return Err(AppError::Validation(
                "columns_count must be between 1 and 4".into(),
            ));
        }
        if let Some(count) = p.columns_count {
            let widgets = self.repository.list_widgets(id).await?;
            if widgets.len() > count as usize {
                return Err(AppError::Validation(
                    "columns_count cannot be lower than the number of widgets in this row".into(),
                ));
            }
            // Keep every widget visible after a resize, even when its previous
            // position was outside the new column range or there were gaps.
            return Ok(self
                .repository
                .save_row_with_compacted_widgets(model, p.position, count)
                .await?);
        }
        Ok(self.repository.save_row(model, p.position, None).await?)
    }
    pub async fn delete(&self, id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        self.repository.delete_row(id).await?;
        Ok(())
    }
}
