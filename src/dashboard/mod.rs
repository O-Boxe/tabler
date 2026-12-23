pub mod handler;
pub mod repository;
pub mod services;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSheet {
    pub name: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSheet {
    pub name: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateRow {
    pub position: i32,
    pub columns_count: i16,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateRow {
    pub position: Option<i32>,
    pub columns_count: Option<i16>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateWidget {
    pub position: i16,
    pub name: String,
    pub widget_type: String,
    pub frequency: String,
    #[serde(default)]
    pub calculation_scope: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MoveWidget {
    pub row_uuid: Uuid,
    pub position: i16,
    #[serde(default)]
    pub swap_widget_uuid: Option<Uuid>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateWidget {
    pub position: Option<i16>,
    pub name: Option<String>,
    pub widget_type: Option<String>,
    pub frequency: Option<String>,
    pub calculation_scope: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSearch {
    #[serde(default)]
    pub uuid: Option<Uuid>,
    pub name: String,
    pub table_uuid: Uuid,
    pub filter: Value,
    pub date_field_uuid: Uuid,
    pub position: i32,
    #[serde(default)]
    pub hidden: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSearch {
    pub name: Option<String>,
    pub table_uuid: Option<Uuid>,
    pub filter: Option<Value>,
    pub date_field_uuid: Option<Uuid>,
    pub position: Option<i32>,
    pub hidden: Option<bool>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCalculation {
    #[serde(default)]
    pub uuid: Option<Uuid>,
    pub search_uuid: Option<Uuid>,
    pub field_uuid: Option<Uuid>,
    pub name: String,
    pub operation: String,
    pub left_calculation_uuid: Option<Uuid>,
    pub right_calculation_uuid: Option<Uuid>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCalculation {
    pub search_uuid: Option<Uuid>,
    pub field_uuid: Option<Uuid>,
    pub name: Option<String>,
    pub operation: Option<String>,
    pub left_calculation_uuid: Option<Uuid>,
    pub right_calculation_uuid: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetPayload {
    pub widget: CreateWidget,
    #[serde(default)]
    pub searches: Vec<CreateSearch>,
    #[serde(default)]
    pub calculations: Vec<CreateCalculation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetTestResult {
    pub widget_uuid: Uuid,
    pub searches: Vec<SearchTestResult>,
    pub calculations: Vec<CalculationTestResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchCountResult {
    pub search_uuid: Uuid,
    pub name: String,
    pub matching_records: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchTestResult {
    pub search_uuid: Uuid,
    pub name: String,
    pub processed_records: i64,
    pub buckets: Vec<SearchTestBucket>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchTestBucket {
    pub period: String,
    pub record_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalculationTestResult {
    pub calculation_uuid: Uuid,
    pub name: String,
    pub operation: String,
    pub values: Vec<CalculationTestValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalculationTestValue {
    pub period: String,
    pub value: Option<f64>,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetDetails {
    pub widget: crate::entities::dashboard_widgets::Model,
    pub searches: Vec<crate::entities::dashboard_searches::Model>,
    pub calculations: Vec<crate::entities::dashboard_calculations::Model>,
}
