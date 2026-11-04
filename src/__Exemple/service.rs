use argon2::{Argon2, password_hash::PasswordHasher};
use sea_orm::ActiveValue::Set;

use crate::{
    entities::{{entity}}s::ActiveModel,
    error::AppError,
    {{entity}}s::{
        dto::{Create{{Entity}}Request, Update{{Entity}}Request, {{Entity}}Response},
        repository::{{Entity}}Repository,
        validation::validate_{{entity}},
    },
};

#[derive(Clone)]
pub struct {{Entity}}Service<R> {
    repository: R,
}

impl<R> {{Entity}}Service<R>
where
    R: {{Entity}}Repository,
{
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn get_{{entity}}s(&self) -> Result<Vec<{{Entity}}Response>, AppError> {
        let {{entity}}s = self.repository.find_all().await?;

        Ok({{entity}}s.into_iter().map({{Entity}}Response::from).collect())
    }

    pub async fn get_{{entity}}(&self, id: i32) -> Result<{{Entity}}Response, AppError> {
        let {{entity}} = self
            .repository
            .find_by_id(id)
            .await?
            .ok_or(AppError::{{Entity}}NotFound)?;

        Ok({{entity}}.into())
    }

    pub async fn create_{{entity}}(&self, payload: Create{{Entity}}Request) -> Result<{{Entity}}Response, AppError> {
        validate_{{entity}}(&payload.name)?;

        let {{entity}} = self
            .repository
            .create(
                payload.name,
            )
            .await?;

        Ok({{entity}}.into())
    }

    pub async fn update_{{entity}}(
        &self,
        id: i32,
        payload: Update{{Entity}}Request,
    ) -> Result<{{Entity}}Response, AppError> {
        validate_{{entity}}(&payload.name)?;

        let {{entity}} = self
            .repository
            .find_by_id(id)
            .await?
            .ok_or(AppError::{{Entity}}NotFound)?;

        let mut {{entity}}: ActiveModel = {{entity}}.into();

        {{entity}}.name = Set(payload.name);

        let {{entity}} = self.repository.update({{entity}}).await?;

        Ok({{entity}}.into())
    }

    pub async fn delete_{{entity}}(&self, id: i32) -> Result<(), AppError> {
        self.repository
            .find_by_id(id)
            .await?
            .ok_or(AppError::{{Entity}}NotFound)?;

        self.repository.delete(id).await?;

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


