use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{
    custom_tables::dto::{CreateCustomFieldRequest, CreateCustomTableRequest},
    modules::import::action::ImportAction,
};

#[derive(Deserialize)]
pub struct ModuleDefinitionDto {
    pub module_uuid: Uuid,
    pub operations: Vec<Box<dyn ImportAction>>,
}

// Internal compatibility representation used by the existing test/execute pipeline.
// JSON deserialization goes directly to the concrete ImportAction implementations.
#[derive(Clone, Debug)]
pub enum ModuleImportOperationDto {
    CreateCustomTable(ModuleImportTableDto),
    CreateCustomTableField(ModuleImportFieldDto),
    CreateCustomTableRecord(ModuleImportRecordDto),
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
