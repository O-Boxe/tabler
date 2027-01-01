use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "mail_message_folders")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub message_uuid: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub folder_uuid: Uuid,
}
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}
impl ActiveModelBehavior for ActiveModel {}
