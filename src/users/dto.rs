use serde::{Deserialize, Serialize};

use crate::entities::users;

#[derive(Serialize, Clone, Debug)]
pub struct UserResponse {
    pub id: i32,
    pub firstname: String,
    pub lastname: String,
    pub email: String,
}

impl From<users::Model> for UserResponse {
    fn from(user: users::Model) -> Self {
        Self {
            id: user.id,
            firstname: user.firstname,
            lastname: user.lastname,
            email: user.email,
        }
    }
}

#[derive(Deserialize)]
pub struct CreateUserRequest {
    pub firstname: String,
    pub lastname: String,
    pub email: String,
    pub password: String,
}

#[derive(Deserialize)]
pub struct UpdateUserRequest {
    pub firstname: String,
    pub lastname: String,
}

#[derive(Deserialize)]
pub struct Pagination {
    pub page: u32,
    pub limit: u32,
}