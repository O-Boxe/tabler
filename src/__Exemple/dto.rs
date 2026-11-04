use serde::{Deserialize, Serialize};

use crate::entities::{{entity}}s;

#[derive(Serialize, Clone, Debug)]
pub struct {{Entity}}Response {
    pub id: i32,
    pub name: String,
}

impl From<{{entity}}s::Model> for {{Entity}}Response {
    fn from({{entity}}: {{entity}}s::Model) -> Self {
        Self {
            id: {{entity}}.id,
            name: {{entity}}.name,
        }
    }
}

#[derive(Deserialize)]
pub struct Create{{Entity}}Request {
    pub name: String,
}

#[derive(Deserialize)]
pub struct Update{{Entity}}Request {
    pub name: String,
}

#[derive(Deserialize)]
pub struct Pagination {
    pub page: u32,
    pub limit: u32,
}