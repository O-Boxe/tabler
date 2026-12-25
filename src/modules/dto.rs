use serde::Deserialize;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::custom_tables::dto::{CreateCustomFieldRequest, CreateCustomTableRequest};

#[derive(Clone, Debug, Deserialize)]
pub struct ModuleDefinitionDto {
    pub module_uuid: Uuid,
    pub operations: Vec<ModuleImportOperationDto>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", content = "data", rename_all = "snake_case")]
pub enum ModuleImportOperationDto {
    CreateCustomTable(ModuleImportTableDto),
    CreateCustomTableField(ModuleImportFieldDto),
    CreateCustomTableRecord(ModuleImportRecordDto),
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModuleImportTableDto {
    pub uuid: Uuid,
    #[serde(flatten)]
    pub table: CreateCustomTableRequest,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModuleImportFieldDto {
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    #[serde(flatten)]
    pub field: CreateCustomFieldRequest,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModuleImportRecordDto {
    pub table_uuid: Uuid,
    pub values: Map<String, Value>,
    #[serde(default)]
    pub ignore: bool,
}
