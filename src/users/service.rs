use argon2::{Argon2, password_hash::PasswordHasher};
use sea_orm::ActiveValue::Set;

use crate::{
    entities::users::ActiveModel,
    error::AppError,
    users::{
        dto::{CreateUserRequest, UpdateUserRequest, UserResponse},
        repository::UserRepository,
        validation::validate_user,
    },
};

#[derive(Clone)]
pub struct UserService<R> {
    repository: R,
}

impl<R> UserService<R>
where
    R: UserRepository,
{
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn get_users(&self) -> Result<Vec<UserResponse>, AppError> {
        let users = self.repository.find_all().await?;

        Ok(users.into_iter().map(UserResponse::from).collect())
    }

    pub async fn get_user(&self, id: i32) -> Result<UserResponse, AppError> {
        let user = self
            .repository
            .find_by_id(id)
            .await?
            .ok_or(AppError::UserNotFound)?;

        Ok(user.into())
    }

    pub async fn create_user(&self, payload: CreateUserRequest) -> Result<UserResponse, AppError> {
        validate_user(&payload.firstname, &payload.lastname, Some(&payload.email))?;

        let user_with_same_email = self
            .repository
            .find_by_email(&payload.email)
            .await?;

        if let Some(user_with_same_email) = user_with_same_email {
            return Err(AppError::UserWithSameEmail);
        }

        let password_hash = hash_password(&payload.password)?;

        let user = self
            .repository
            .create(
                payload.firstname,
                payload.lastname,
                payload.email,
                password_hash,
            )
            .await?;

        Ok(user.into())
    }

    pub async fn update_user(
        &self,
        id: i32,
        payload: UpdateUserRequest,
    ) -> Result<UserResponse, AppError> {
        validate_user(&payload.firstname, &payload.lastname, None)?;

        let user = self
            .repository
            .find_by_id(id)
            .await?
            .ok_or(AppError::UserNotFound)?;

        let mut user: ActiveModel = user.into();

        user.firstname = Set(payload.firstname);
        user.lastname = Set(payload.lastname);

        let user = self.repository.update(user).await?;

        Ok(user.into())
    }

    pub async fn delete_user(&self, id: i32) -> Result<(), AppError> {
        self.repository
            .find_by_id(id)
            .await?
            .ok_or(AppError::UserNotFound)?;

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


