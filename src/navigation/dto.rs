use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::entities::{navigation_groups, navigation_group_custom_tables, navigation_group_dashboard_sheets};

#[derive(Debug, Clone, Deserialize)]
pub struct CreateNavigationGroupRequest {
    pub name: String,
    #[serde(default)]
    pub position: i32,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct UpdateNavigationGroupRequest {
    pub name: Option<String>,
    pub position: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MoveNavigationItemRequest {
    pub group_uuid: Uuid,
    pub position: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct NavigationGroupResponse {
    pub uuid: Uuid,
    pub name: String,
    pub position: i32,
    pub created_at: DateTime<FixedOffset>,
    pub updated_at: DateTime<FixedOffset>,
}

impl From<navigation_groups::Model> for NavigationGroupResponse {
    fn from(value: navigation_groups::Model) -> Self {
        Self { uuid: value.uuid, name: value.name, position: value.position, created_at: value.created_at, updated_at: value.updated_at }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct NavigationGroupCustomTableResponse {
    pub uuid: Uuid,
    pub group_uuid: Uuid,
    pub table_uuid: Uuid,
    pub position: i32,
}

impl From<navigation_group_custom_tables::Model> for NavigationGroupCustomTableResponse {
    fn from(value: navigation_group_custom_tables::Model) -> Self {
        Self { uuid: value.uuid, group_uuid: value.group_uuid, table_uuid: value.table_uuid, position: value.position }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct NavigationGroupDashboardSheetResponse {
    pub uuid: Uuid,
    pub group_uuid: Uuid,
    pub dashboard_sheet_uuid: Uuid,
    pub position: i32,
}

impl From<navigation_group_dashboard_sheets::Model> for NavigationGroupDashboardSheetResponse {
    fn from(value: navigation_group_dashboard_sheets::Model) -> Self {
        Self { uuid: value.uuid, group_uuid: value.group_uuid, dashboard_sheet_uuid: value.dashboard_sheet_uuid, position: value.position }
    }
}
