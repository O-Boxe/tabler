use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "constant_groups")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)] pub uuid: Uuid,
    pub name: String,
    pub normalized_name: String,
    pub slug: String,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation { #[sea_orm(has_many = "super::constants::Entity")] Constants }
impl Related<super::constants::Entity> for Entity { fn to() -> RelationDef { Relation::Constants.def() } }
impl ActiveModelBehavior for ActiveModel {}
