use sea_orm::sea_query::PgFunction::Some;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::entities::{roles, table_roles};

#[derive(Serialize, Clone, Debug)]
pub struct RoleResponse {
    pub uuid: Uuid,
    pub name: String,
    pub normalized_name: String,
    pub slug: String,
    pub table_roles: Option<Vec<TableRoleRequest>>,
    pub table_uuid: Option<Uuid>,
}

impl From<roles::Model> for RoleResponse {
    fn from(role: roles::Model) -> Self {
        Self {
            uuid: role.uuid,
            name: role.name,
            normalized_name: role.normalized_name,
            slug: role.slug,
            table_roles: None,
            table_uuid: role.table_uuid,
        }
    }
}

#[derive(Deserialize)]
pub struct UpdateRoleRequest {
    pub name: String,
    pub normalized_name: String,
    pub slug: String,
    pub table_roles: Vec<TableRoleRequest>,
    pub table_uuid: Option<Uuid>,
}

#[derive(serde::Deserialize, Default)]
pub struct RoleQuery {
    pub include: Option<String>,
}

#[derive(Deserialize)]
pub struct Pagination {
    pub page: u32,
    pub limit: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateRoleRequest {
    pub name: String,
    pub normalized_name: String,
    pub slug: String,
    pub table_roles: Vec<TableRoleRequest>,
    pub table_uuid: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableRoleRequest {
    pub table_uuid: Uuid,
    pub record_permissions: RecordPermissions,
    pub record_filters: Option<serde_json::Value>,
    pub table_permissions: TablePermissions,
}

impl From<table_roles::Model> for TableRoleRequest {
    fn from(table_role: table_roles::Model) -> Self {
        Self {
            table_uuid: table_role.table_uuid,

            record_permissions: RecordPermissions {
                read: table_role.read,
                create: table_role.create,
                update: table_role.update,
                delete: table_role.delete,
            },

            table_permissions: TablePermissions {
                edit_general_settings: table_role.edit_general_settings,
                edit_relation_settings: table_role.edit_relation_settings,
                clear_records: table_role.clear_records,
                clear_column: table_role.clear_column,
                delete_table: table_role.delete_table,
            },

            record_filters: table_role.record_filters,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordPermissions {
    pub read: bool,
    pub create: bool,
    pub update: bool,
    pub delete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TablePermissions {
    pub edit_general_settings: bool,
    pub edit_relation_settings: bool,
    pub clear_records: bool,
    pub clear_column: bool,
    pub delete_table: bool,
}
