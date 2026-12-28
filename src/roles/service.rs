use argon2::{password_hash::PasswordHasher, Argon2};
use sea_orm::{ActiveValue::Set, TransactionTrait};
use uuid::Uuid;

use crate::{
    entities::{
        roles::{self, ActiveModel},
        table_roles,
    },
    error::AppError,
    roles::{
        dto::{CreateRoleRequest, RoleResponse, UpdateRoleRequest},
        repository::RoleRepository,
        validation::validate_role,
    },
};

#[derive(Clone)]
pub struct RoleService<R> {
    repository: R,
}

impl<R> RoleService<R>
where
    R: RoleRepository,
{
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn get_roles(&self) -> Result<Vec<RoleResponse>, AppError> {
        let roles = self.repository.find_all().await?;

        let roles: Vec<RoleResponse> = roles.into_iter().map(RoleResponse::from).collect();

        Ok(roles)
    }

    pub async fn get_roles_with_table_role(&self) -> Result<Vec<RoleResponse>, AppError> {
        let roles = self.repository.find_all().await?;

        let mut roles: Vec<RoleResponse> = roles.into_iter().map(RoleResponse::from).collect();

        for role in &mut roles {
            role.table_roles = Some(
                self.repository
                    .find_table_role_by_role_uuid(None, role.uuid)
                    .await?
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            );
        }

        Ok(roles)
    }

    pub async fn get_role(&self, id: Uuid) -> Result<RoleResponse, AppError> {
        let role = self
            .repository
            .find_by_uuid(id)
            .await?
            .ok_or(AppError::RoleNotFound)?;

        let mut role: RoleResponse = role.into();

        role.table_roles = Some(
            self.repository
                .find_table_role_by_role_uuid(None, id)
                .await?
                .into_iter()
                .map(Into::into)
                .collect(),
        );

        Ok(role)
    }

    pub async fn get_portal_role(
        &self,
        role_uuid: Uuid,
        portal_table_uuid: Uuid,
    ) -> Result<RoleResponse, AppError> {
        let role = self.get_role(role_uuid).await?;

        if role.table_uuid != Some(portal_table_uuid) {
            return Err(AppError::RecordRestricted);
        }

        Ok(role)
    }

    pub async fn create_role(&self, payload: CreateRoleRequest) -> Result<RoleResponse, AppError> {
        validate_role(&payload.name)?;

        let transaction: sea_orm::DatabaseTransaction = self.repository.db().begin().await?;

        let result = self
            .repository
            .create(
                &transaction,
                payload.table_uuid,
                payload.name,
                payload.normalized_name,
                payload.slug,
                payload.table_roles,
            )
            .await;

        match result {
            Ok(role) => {
                transaction.commit().await?;
                Ok(role.into())
            }
            Err(error) => {
                transaction.rollback().await?;
                Err(error.into())
            }
        }
    }

    /// Creates a role inside a caller-owned transaction (used by module imports).
    pub async fn create_role_in_transaction(
        &self,
        transaction: &sea_orm::DatabaseTransaction,
        payload: CreateRoleRequest,
    ) -> Result<RoleResponse, AppError> {
        validate_role(&payload.name)?;
        let role = self.repository.create(
            transaction,
            payload.table_uuid,
            payload.name,
            payload.normalized_name,
            payload.slug,
            payload.table_roles,
        ).await?;
        Ok(role.into())
    }

    pub async fn update_role(
        &self,
        id: Uuid,
        payload: UpdateRoleRequest,
    ) -> Result<RoleResponse, AppError> {
        validate_role(&payload.name)?;

        let transaction = self.repository.db().begin().await?;

        let result = async {
            let existing_role = self
                .repository
                .find_by_uuid(id)
                .await?
                .ok_or(AppError::RoleNotFound)?;

            let mut role: roles::ActiveModel = existing_role.into();

            role.table_uuid = Set(payload.table_uuid);
            role.name = Set(payload.name);
            role.normalized_name = Set(payload.normalized_name);
            role.slug = Set(payload.slug);

            let updated_role = self.repository.update(&transaction, role).await?;

            self.repository
                .delete_table_roles_by_role_uuid(&transaction, id)
                .await?;

            self.repository
                .create_table_roles(&transaction, id, payload.table_roles)
                .await?;

            let table_roles = self
                .repository
                .find_table_role_by_role_uuid(Some(&transaction), id)
                .await?;

            let mut response: RoleResponse = updated_role.into();

            response.table_roles = Some(table_roles.into_iter().map(Into::into).collect());

            Ok(response)
        }
        .await;

        match result {
            Ok(response) => {
                transaction.commit().await?;
                Ok(response)
            }
            Err(error) => {
                transaction.rollback().await?;
                Err(error)
            }
        }
    }

    pub async fn delete_role(&self, uuid: Uuid) -> Result<(), AppError> {
        self.repository
            .find_by_uuid(uuid)
            .await?
            .ok_or(AppError::RoleNotFound)?;

        self.repository.delete(uuid).await?;

        Ok(())
    }
}

fn hash_password(password: &str) -> Result<String, AppError> {
    let password_hash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|_| AppError::PasswordHash)?
        .to_string();

    Ok(password_hash)
}
