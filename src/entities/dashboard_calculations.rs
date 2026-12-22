use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "dashboard_calculations")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub uuid: Uuid,
    pub widget_uuid: Uuid,
    pub search_uuid: Option<Uuid>,
    pub field_uuid: Option<Uuid>,
    pub name: String,
    pub operation: String,
    pub left_calculation_uuid: Option<Uuid>,
    pub right_calculation_uuid: Option<Uuid>,
}
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}
impl ActiveModelBehavior for ActiveModel {}
