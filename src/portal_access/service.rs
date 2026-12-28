use sea_orm::{ColumnTrait, ConnectionTrait, DatabaseTransaction, EntityTrait, QueryFilter};

use crate::{
    entities::{custom_table_fields, custom_tables},
    error::AppError,
    portal_access::{
        dto::{PortalAccessResponse, SavePortalAccessRequest},
        repository::PortalAccessRepository,
    },
};

#[derive(Clone)]
pub struct PortalAccessService<R> {
    repository: R,
}

impl<R> PortalAccessService<R>
where
    R: PortalAccessRepository,
{
    pub fn new(repository: R) -> Self { Self { repository } }

    pub async fn get_portal_accesses(&self) -> Result<Vec<PortalAccessResponse>, AppError> {
        Ok(self.repository.find_all().await?.into_iter().map(Into::into).collect())
    }

    pub async fn get_portal_access(&self, table_uuid: uuid::Uuid) -> Result<Option<PortalAccessResponse>, AppError> {
        Ok(self.repository.find_by_table_uuid(table_uuid).await?.map(Into::into))
    }

    pub async fn get_portal_access_by_slug(
        &self,
        slug: &str,
    ) -> Result<Option<crate::entities::portal_access::Model>, AppError> {
        Ok(self.repository.find_by_table_slug(slug).await?)
    }

    pub async fn create_portal_access(
        &self,
        payload: SavePortalAccessRequest,
    ) -> Result<PortalAccessResponse, AppError> {
        self.validate_fields_on(&payload, self.repository.db()).await?;

        if self.repository.find_by_table_uuid(payload.table_uuid).await?.is_some() {
            return Err(AppError::Validation(
                "portal access is already configured for this table".to_string(),
            ));
        }

        self.repository
            .create(
                payload.table_uuid,
                payload.login_field_uuid,
                payload.firstname_field_uuid,
                payload.lastname_field_uuid,
                payload.email_field_uuid,
                payload.role_field_uuid,
                payload.access_field_uuid,
            )
            .await
            .map(Into::into)
            .map_err(AppError::from)
    }

    pub async fn create_portal_access_in_transaction(
        &self,
        payload: SavePortalAccessRequest,
        transaction: &DatabaseTransaction,
    ) -> Result<PortalAccessResponse, AppError> {
        self.validate_fields_on(&payload, transaction).await?;
        if crate::entities::portal_access::Entity::find()
            .filter(crate::entities::portal_access::Column::TableUuid.eq(payload.table_uuid))
            .one(transaction).await?.is_some()
        {
            return Err(AppError::Validation("portal access is already configured for this table".to_string()));
        }
        self.repository.create_in_transaction(payload, transaction).await
            .map(Into::into).map_err(AppError::from)
    }

    pub async fn update_portal_access(
        &self,
        uuid: uuid::Uuid,
        payload: SavePortalAccessRequest,
    ) -> Result<PortalAccessResponse, AppError> {
        let current = crate::entities::portal_access::Entity::find_by_id(uuid)
            .one(self.repository.db())
            .await?
            .ok_or_else(|| AppError::Validation(format!("portal access {} not found", uuid)))?;

        if current.table_uuid != payload.table_uuid {
            return Err(AppError::Validation(
                "table_uuid cannot be changed when updating portal access".to_string(),
            ));
        }

        self.validate_fields_on(&payload, self.repository.db()).await?;

        self.repository
            .update(
                current,
                payload.login_field_uuid,
                payload.firstname_field_uuid,
                payload.lastname_field_uuid,
                payload.email_field_uuid,
                payload.role_field_uuid,
                payload.access_field_uuid,
            )
            .await
            .map(Into::into)
            .map_err(AppError::from)
    }

    pub async fn delete_portal_access(&self, uuid: uuid::Uuid) -> Result<(), AppError> {
        crate::entities::portal_access::Entity::find_by_id(uuid)
            .one(self.repository.db())
            .await?
            .ok_or_else(|| AppError::Validation(format!("portal access {} not found", uuid)))?;

        self.repository.delete(uuid).await.map_err(AppError::from)
    }

    async fn validate_fields_on<C: ConnectionTrait>(&self, payload: &SavePortalAccessRequest, connection: &C) -> Result<(), AppError> {
        custom_tables::Entity::find_by_id(payload.table_uuid)
            .one(connection)
            .await?
            .ok_or_else(|| AppError::Validation(format!("custom table {} not found", payload.table_uuid)))?;

        if payload.login_field_uuid == payload.role_field_uuid
            || payload.login_field_uuid == payload.access_field_uuid
            || payload.role_field_uuid == payload.access_field_uuid
        {
            return Err(AppError::Validation(
                "login, role and access fields must be different fields".to_string(),
            ));
        }

        let fields = custom_table_fields::Entity::find()
            .filter(custom_table_fields::Column::TableUuid.eq(payload.table_uuid))
            .all(connection)
            .await?;

        let login = fields.iter().find(|field| field.uuid == payload.login_field_uuid)
            .ok_or_else(|| AppError::Validation("login field does not belong to the selected table".to_string()))?;
        let firstname = fields.iter().find(|field| field.uuid == payload.firstname_field_uuid)
            .ok_or_else(|| AppError::Validation("firstname field does not belong to the selected table".to_string()))?;
        let lastname = fields.iter().find(|field| field.uuid == payload.lastname_field_uuid)
            .ok_or_else(|| AppError::Validation("lastname field does not belong to the selected table".to_string()))?;
        let email = fields.iter().find(|field| field.uuid == payload.email_field_uuid)
            .ok_or_else(|| AppError::Validation("email field does not belong to the selected table".to_string()))?;
        let role = fields.iter().find(|field| field.uuid == payload.role_field_uuid)
            .ok_or_else(|| AppError::Validation("role field does not belong to the selected table".to_string()))?;
        let access = fields.iter().find(|field| field.uuid == payload.access_field_uuid)
            .ok_or_else(|| AppError::Validation("access field does not belong to the selected table".to_string()))?;

        if login.r#type != "text" {
            return Err(AppError::Validation("login field must be of type text".to_string()));
        }
        if firstname.r#type != "text" {
            return Err(AppError::Validation("firstname field must be of type text".to_string()));
        }
        if lastname.r#type != "text" {
            return Err(AppError::Validation("lastname field must be of type text".to_string()));
        }
        if email.r#type != "text" {
            return Err(AppError::Validation("email field must be of type text".to_string()));
        }
        if role.r#type != "role" {
            return Err(AppError::Validation("role field must be of type role".to_string()));
        }
        if access.r#type != "boolean" {
            return Err(AppError::Validation("access field must be of type boolean".to_string()));
        }

        Ok(())
    }
}
