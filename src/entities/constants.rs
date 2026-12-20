use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "constants")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)] pub uuid: Uuid,
    pub group_uuid: Option<Uuid>,
    pub name: String,
    pub normalized_name: String,
    pub field_type: String,
    #[sea_orm(column_type = "JsonBinary")] pub props: Json,
    #[sea_orm(column_type = "JsonBinary")] pub value: Option<Json>,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation { #[sea_orm(belongs_to = "super::constant_groups::Entity", from = "Column::GroupUuid", to = "super::constant_groups::Column::Uuid")] Group }
impl Related<super::constant_groups::Entity> for Entity { fn to() -> RelationDef { Relation::Group.def() } }
impl ActiveModelBehavior for ActiveModel {}
