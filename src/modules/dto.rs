use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{
    custom_tables::dto::{CreateCustomFieldRequest, CreateCustomTableRequest},
    roles::dto::CreateRoleRequest,
    modules::import::action::ImportAction,
};

#[derive(Deserialize)]
pub struct ModuleDefinitionDto {
    pub module_uuid: Uuid,
    pub operations: Vec<Box<dyn ImportAction>>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportTableDto {
    pub uuid: Uuid,
    #[serde(flatten)]
    pub table: CreateCustomTableRequest,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportFieldDto {
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    #[serde(flatten)]
    pub field: CreateCustomFieldRequest,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportRecordDto {
    pub table_uuid: Uuid,
    pub values: Map<String, Value>,
    #[serde(default)]
    pub ignore: bool,
}


#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportPdfDto {
    pub uuid: Uuid,
    pub name: String,
    pub content: Value,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportPdfProjectionMappingDto {
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    pub pdf_uuid: Uuid,
    pub mapping: Value,
    #[serde(default)]
    pub ignore: bool,
}


#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportRoleDto {
    #[serde(default)]
    pub uuid: Option<Uuid>,
    #[serde(flatten)]
    pub role: CreateRoleRequest,
}
