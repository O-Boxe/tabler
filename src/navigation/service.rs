use uuid::Uuid;

use crate::{
    error::AppError,
    navigation::dto::{
        CreateNavigationGroupRequest, NavigationGroupCustomTableResponse,
        NavigationGroupDashboardSheetResponse, NavigationGroupResponse, UpdateNavigationGroupRequest,
    },
};

use super::repository::NavigationRepository;

#[derive(Clone)]
pub struct NavigationService {
    repository: NavigationRepository,
}

impl NavigationService {
    pub fn new(repository: NavigationRepository) -> Self { Self { repository } }

    pub async fn list_groups(&self) -> Result<Vec<NavigationGroupResponse>, AppError> {
        Ok(self.repository.list_groups().await?.into_iter().map(Into::into).collect())
    }

    pub async fn create_group(&self, payload: CreateNavigationGroupRequest) -> Result<NavigationGroupResponse, AppError> {
        let name = payload.name.trim();
        if name.is_empty() { return Err(AppError::Validation("group name is required".into())); }
        Ok(self.repository.create_group(name.to_string(), payload.position).await?.into())
    }

    pub async fn update_group(&self, uuid: Uuid, payload: UpdateNavigationGroupRequest) -> Result<NavigationGroupResponse, AppError> {
        let model = self.repository.find_group(uuid).await?.ok_or_else(|| AppError::Validation(format!("navigation group {uuid} not found")))?;
        let name = payload.name.map(|value| {
            let trimmed = value.trim().to_string();
            if trimmed.is_empty() { Err(AppError::Validation("group name cannot be empty".into())) } else { Ok(trimmed) }
        }).transpose()?;
        Ok(self.repository.update_group(model, name, payload.position).await?.into())
    }

    pub async fn delete_group(&self, uuid: Uuid) -> Result<(), AppError> {
        self.repository.find_group(uuid).await?.ok_or_else(|| AppError::Validation(format!("navigation group {uuid} not found")))?;
        self.repository.delete_group(uuid).await?;
        Ok(())
    }

    pub async fn hide_table(&self, table_uuid: Uuid) -> Result<(), AppError> {
        if !self.repository.table_exists(table_uuid).await? { return Err(AppError::Validation(format!("custom table {table_uuid} not found"))); }
        self.repository.hide_table(table_uuid).await?;
        Ok(())
    }
    pub async fn show_table(&self, table_uuid: Uuid) -> Result<(), AppError> {
        self.repository.show_table(table_uuid).await?;
        Ok(())
    }
    pub async fn list_hidden_tables(&self) -> Result<Vec<Uuid>, AppError> {
        Ok(self.repository.list_hidden_tables().await?)
    }

    pub async fn move_table(&self, table_uuid: Uuid, group_uuid: Uuid, position: i32) -> Result<NavigationGroupCustomTableResponse, AppError> {
        self.repository.find_group(group_uuid).await?.ok_or_else(|| AppError::Validation(format!("navigation group {group_uuid} not found")))?;
        if !self.repository.table_exists(table_uuid).await? { return Err(AppError::Validation(format!("custom table {table_uuid} not found"))); }
        Ok(self.repository.move_table(table_uuid, group_uuid, position).await?.into())
    }
    pub async fn unlink_table(&self, table_uuid: Uuid, group_uuid: Uuid) -> Result<(), AppError> {
        self.repository.unlink_table(table_uuid, group_uuid).await?;
        Ok(())
    }
    pub async fn list_group_tables(&self, group_uuid: Uuid) -> Result<Vec<NavigationGroupCustomTableResponse>, AppError> {
        self.ensure_group(group_uuid).await?;
        Ok(self.repository.list_group_tables(group_uuid).await?.into_iter().map(Into::into).collect())
    }

    pub async fn move_sheet(&self, sheet_uuid: Uuid, group_uuid: Uuid, position: i32) -> Result<NavigationGroupDashboardSheetResponse, AppError> {
        self.repository.find_group(group_uuid).await?.ok_or_else(|| AppError::Validation(format!("navigation group {group_uuid} not found")))?;
        if !self.repository.sheet_exists(sheet_uuid).await? { return Err(AppError::Validation(format!("dashboard sheet {sheet_uuid} not found"))); }
        Ok(self.repository.move_sheet(sheet_uuid, group_uuid, position).await?.into())
    }
    pub async fn unlink_sheet(&self, sheet_uuid: Uuid, group_uuid: Uuid) -> Result<(), AppError> {
        self.repository.unlink_sheet(sheet_uuid, group_uuid).await?;
        Ok(())
    }
    pub async fn list_group_sheets(&self, group_uuid: Uuid) -> Result<Vec<NavigationGroupDashboardSheetResponse>, AppError> {
        self.ensure_group(group_uuid).await?;
        Ok(self.repository.list_group_sheets(group_uuid).await?.into_iter().map(Into::into).collect())
    }

    async fn ensure_group(&self, uuid: Uuid) -> Result<(), AppError> {
        self.repository.find_group(uuid).await?.ok_or_else(|| AppError::Validation(format!("navigation group {uuid} not found")))?;
        Ok(())
    }
    pub async fn create_group_in_transaction(
        &self, payload: CreateNavigationGroupRequest, txn: &sea_orm::DatabaseTransaction,
    ) -> Result<NavigationGroupResponse, AppError> {
        let name = payload.name.trim();
        if name.is_empty() { return Err(AppError::Validation("group name is required".into())); }
        Ok(self.repository.create_group_in_transaction(name.to_owned(), payload.position, txn).await?.into())
    }

    pub async fn link_table_in_transaction(
        &self, table_uuid: Uuid, group_uuid: Uuid, position: i32,
        txn: &sea_orm::DatabaseTransaction,
    ) -> Result<NavigationGroupCustomTableResponse, AppError> {
        Ok(self.repository.link_table_in_transaction(table_uuid, group_uuid, position, txn).await?.into())
    }

    pub async fn link_sheet_in_transaction(
        &self, sheet_uuid: Uuid, group_uuid: Uuid, position: i32,
        txn: &sea_orm::DatabaseTransaction,
    ) -> Result<NavigationGroupDashboardSheetResponse, AppError> {
        Ok(self.repository.link_sheet_in_transaction(sheet_uuid, group_uuid, position, txn).await?.into())
    }

    pub async fn hide_table_in_transaction(
        &self, table_uuid: Uuid, txn: &sea_orm::DatabaseTransaction,
    ) -> Result<(), AppError> {
        self.repository.hide_table_in_transaction(table_uuid, txn).await?;
        Ok(())
    }
}
