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
pub struct ModuleImportSavedViewDto {
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    pub view_type: String,
    pub name: String,
    pub config: Value,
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

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportNavigationGroupDto {
    pub uuid: Uuid,
    pub name: String,
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportNavigationTableLinkDto {
    pub uuid: Uuid,
    pub group_uuid: Uuid,
    pub table_uuid: Uuid,
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportNavigationSheetLinkDto {
    pub uuid: Uuid,
    pub group_uuid: Uuid,
    pub dashboard_sheet_uuid: Uuid,
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportHideTableDto {
    pub table_uuid: Uuid,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportPortalAccessDto {
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    pub login_field_uuid: Uuid,
    pub firstname_field_uuid: Uuid,
    pub lastname_field_uuid: Uuid,
    pub email_field_uuid: Uuid,
    pub role_field_uuid: Uuid,
    pub access_field_uuid: Uuid,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportDashboardSheetDto {
    pub uuid: Uuid,
    pub name: String,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportDashboardRowDto {
    pub uuid: Uuid,
    pub sheet_uuid: Uuid,
    pub position: i32,
    pub columns_count: i16,
    #[serde(default)]
    pub ignore: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleImportDashboardWidgetDto {
    pub uuid: Uuid,
    pub row_uuid: Uuid,
    pub position: i16,
    pub name: String,
    pub widget_type: String,
    pub frequency: String,
    #[serde(default)]
    pub searches: Vec<crate::dashboard::CreateSearch>,
    #[serde(default)]
    pub calculations: Vec<crate::dashboard::CreateCalculation>,
    #[serde(default)]
    pub ignore: bool,
}
