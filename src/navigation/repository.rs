use chrono::Utc;
use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, Set, TransactionTrait};
use uuid::Uuid;

use crate::entities::{custom_tables, dashboard_sheets, hidden_custom_tables, navigation_groups, navigation_group_custom_tables, navigation_group_dashboard_sheets};

enum GroupNavigationItem {
    Table(navigation_group_custom_tables::Model),
    Sheet(navigation_group_dashboard_sheets::Model),
}

impl GroupNavigationItem {
    fn position(&self) -> i32 {
        match self {
            Self::Table(item) => item.position,
            Self::Sheet(item) => item.position,
        }
    }

    async fn set_position(&self, txn: &sea_orm::DatabaseTransaction, position: i32) -> Result<(), sea_orm::DbErr> {
        match self {
            Self::Table(item) => {
                let mut active: navigation_group_custom_tables::ActiveModel = item.clone().into();
                active.position = Set(position);
                active.update(txn).await?;
            }
            Self::Sheet(item) => {
                let mut active: navigation_group_dashboard_sheets::ActiveModel = item.clone().into();
                active.position = Set(position);
                active.update(txn).await?;
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct NavigationRepository {
    db: DatabaseConnection,
}

impl NavigationRepository {
    pub fn new(db: DatabaseConnection) -> Self { Self { db } }

    pub async fn list_groups(&self) -> Result<Vec<navigation_groups::Model>, sea_orm::DbErr> {
        navigation_groups::Entity::find().order_by_asc(navigation_groups::Column::Position).all(&self.db).await
    }
    pub async fn find_group(&self, uuid: Uuid) -> Result<Option<navigation_groups::Model>, sea_orm::DbErr> {
        navigation_groups::Entity::find_by_id(uuid).one(&self.db).await
    }
    pub async fn create_group(&self, name: String, position: i32) -> Result<navigation_groups::Model, sea_orm::DbErr> {
        let now = Utc::now().fixed_offset();
        navigation_groups::ActiveModel { uuid: Set(Uuid::new_v4()), name: Set(name), position: Set(position), created_at: Set(now), updated_at: Set(now) }.insert(&self.db).await
    }
    pub async fn update_group(&self, model: navigation_groups::Model, name: Option<String>, position: Option<i32>) -> Result<navigation_groups::Model, sea_orm::DbErr> {
        let mut active: navigation_groups::ActiveModel = model.into();
        if let Some(value) = name { active.name = Set(value); }
        if let Some(value) = position { active.position = Set(value); }
        active.updated_at = Set(Utc::now().fixed_offset());
        active.update(&self.db).await
    }
    pub async fn delete_group(&self, uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        navigation_groups::Entity::delete_by_id(uuid).exec(&self.db).await?;
        Ok(())
    }

    pub async fn list_hidden_tables(&self) -> Result<Vec<Uuid>, sea_orm::DbErr> {
        Ok(hidden_custom_tables::Entity::find().all(&self.db).await?.into_iter().map(|row| row.table_uuid).collect())
    }
    pub async fn hide_table(&self, table_uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        if hidden_custom_tables::Entity::find_by_id(table_uuid).one(&self.db).await?.is_none() {
            hidden_custom_tables::ActiveModel { table_uuid: Set(table_uuid) }.insert(&self.db).await?;
        }
        Ok(())
    }
    pub async fn show_table(&self, table_uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        hidden_custom_tables::Entity::delete_by_id(table_uuid).exec(&self.db).await?;
        Ok(())
    }

    pub async fn table_exists(&self, uuid: Uuid) -> Result<bool, sea_orm::DbErr> {
        Ok(custom_tables::Entity::find_by_id(uuid).one(&self.db).await?.is_some())
    }
    pub async fn sheet_exists(&self, uuid: Uuid) -> Result<bool, sea_orm::DbErr> {
        Ok(dashboard_sheets::Entity::find_by_id(uuid).one(&self.db).await?.is_some())
    }

    pub async fn list_group_tables(&self, group_uuid: Uuid) -> Result<Vec<navigation_group_custom_tables::Model>, sea_orm::DbErr> {
        navigation_group_custom_tables::Entity::find().filter(navigation_group_custom_tables::Column::GroupUuid.eq(group_uuid)).order_by_asc(navigation_group_custom_tables::Column::Position).all(&self.db).await
    }
    pub async fn list_group_sheets(&self, group_uuid: Uuid) -> Result<Vec<navigation_group_dashboard_sheets::Model>, sea_orm::DbErr> {
        navigation_group_dashboard_sheets::Entity::find().filter(navigation_group_dashboard_sheets::Column::GroupUuid.eq(group_uuid)).order_by_asc(navigation_group_dashboard_sheets::Column::Position).all(&self.db).await
    }

    pub async fn move_table(&self, table_uuid: Uuid, group_uuid: Uuid, position: i32) -> Result<navigation_group_custom_tables::Model, sea_orm::DbErr> {
        let txn = self.db.begin().await?;
        let existing = navigation_group_custom_tables::Entity::find()
            .filter(navigation_group_custom_tables::Column::TableUuid.eq(table_uuid))
            .one(&txn).await?;
        let old_group_uuid = existing.as_ref().map(|item| item.group_uuid);

        let tables = navigation_group_custom_tables::Entity::find()
            .filter(navigation_group_custom_tables::Column::GroupUuid.eq(group_uuid)).all(&txn).await?;
        let sheets = navigation_group_dashboard_sheets::Entity::find()
            .filter(navigation_group_dashboard_sheets::Column::GroupUuid.eq(group_uuid)).all(&txn).await?;
        let mut items: Vec<GroupNavigationItem> = tables.into_iter()
            .filter(|item| item.table_uuid != table_uuid)
            .map(GroupNavigationItem::Table)
            .chain(sheets.into_iter().map(GroupNavigationItem::Sheet))
            .collect();
        items.sort_by_key(GroupNavigationItem::position);

        let insert_at = position.max(0).min(items.len() as i32) as usize;
        let moved = if let Some(existing) = existing {
            let mut active: navigation_group_custom_tables::ActiveModel = existing.into();
            active.group_uuid = Set(group_uuid);
            active.position = Set(insert_at as i32);
            active.update(&txn).await?
        } else {
            navigation_group_custom_tables::ActiveModel {
                uuid: Set(Uuid::new_v4()),
                group_uuid: Set(group_uuid),
                table_uuid: Set(table_uuid),
                position: Set(insert_at as i32),
            }.insert(&txn).await?
        };
        items.insert(insert_at, GroupNavigationItem::Table(moved.clone()));
        for (index, item) in items.iter().enumerate() {
            item.set_position(&txn, index as i32).await?;
        }

        if let Some(old_group_uuid) = old_group_uuid.filter(|old| *old != group_uuid) {
            let old_tables = navigation_group_custom_tables::Entity::find()
                .filter(navigation_group_custom_tables::Column::GroupUuid.eq(old_group_uuid)).all(&txn).await?;
            let old_sheets = navigation_group_dashboard_sheets::Entity::find()
                .filter(navigation_group_dashboard_sheets::Column::GroupUuid.eq(old_group_uuid)).all(&txn).await?;
            let mut old_items: Vec<GroupNavigationItem> = old_tables.into_iter().map(GroupNavigationItem::Table)
                .chain(old_sheets.into_iter().map(GroupNavigationItem::Sheet)).collect();
            old_items.sort_by_key(GroupNavigationItem::position);
            for (index, item) in old_items.iter().enumerate() {
                item.set_position(&txn, index as i32).await?;
            }
        }

        txn.commit().await?;
        Ok(moved)
    }
    pub async fn unlink_table(&self, table_uuid: Uuid, group_uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        navigation_group_custom_tables::Entity::delete_many().filter(navigation_group_custom_tables::Column::TableUuid.eq(table_uuid)).filter(navigation_group_custom_tables::Column::GroupUuid.eq(group_uuid)).exec(&self.db).await?;
        Ok(())
    }

    pub async fn move_sheet(&self, sheet_uuid: Uuid, group_uuid: Uuid, position: i32) -> Result<navigation_group_dashboard_sheets::Model, sea_orm::DbErr> {
        let txn = self.db.begin().await?;
        let existing = navigation_group_dashboard_sheets::Entity::find()
            .filter(navigation_group_dashboard_sheets::Column::DashboardSheetUuid.eq(sheet_uuid))
            .one(&txn).await?;
        let old_group_uuid = existing.as_ref().map(|item| item.group_uuid);

        let tables = navigation_group_custom_tables::Entity::find()
            .filter(navigation_group_custom_tables::Column::GroupUuid.eq(group_uuid)).all(&txn).await?;
        let sheets = navigation_group_dashboard_sheets::Entity::find()
            .filter(navigation_group_dashboard_sheets::Column::GroupUuid.eq(group_uuid)).all(&txn).await?;
        let mut items: Vec<GroupNavigationItem> = tables.into_iter().map(GroupNavigationItem::Table)
            .chain(sheets.into_iter().filter(|item| item.dashboard_sheet_uuid != sheet_uuid).map(GroupNavigationItem::Sheet))
            .collect();
        items.sort_by_key(GroupNavigationItem::position);

        let insert_at = position.max(0).min(items.len() as i32) as usize;
        let moved = if let Some(existing) = existing {
            let mut active: navigation_group_dashboard_sheets::ActiveModel = existing.into();
            active.group_uuid = Set(group_uuid);
            active.position = Set(insert_at as i32);
            active.update(&txn).await?
        } else {
            navigation_group_dashboard_sheets::ActiveModel {
                uuid: Set(Uuid::new_v4()),
                group_uuid: Set(group_uuid),
                dashboard_sheet_uuid: Set(sheet_uuid),
                position: Set(insert_at as i32),
            }.insert(&txn).await?
        };
        items.insert(insert_at, GroupNavigationItem::Sheet(moved.clone()));
        for (index, item) in items.iter().enumerate() {
            item.set_position(&txn, index as i32).await?;
        }

        if let Some(old_group_uuid) = old_group_uuid.filter(|old| *old != group_uuid) {
            let old_tables = navigation_group_custom_tables::Entity::find()
                .filter(navigation_group_custom_tables::Column::GroupUuid.eq(old_group_uuid)).all(&txn).await?;
            let old_sheets = navigation_group_dashboard_sheets::Entity::find()
                .filter(navigation_group_dashboard_sheets::Column::GroupUuid.eq(old_group_uuid)).all(&txn).await?;
            let mut old_items: Vec<GroupNavigationItem> = old_tables.into_iter().map(GroupNavigationItem::Table)
                .chain(old_sheets.into_iter().map(GroupNavigationItem::Sheet)).collect();
            old_items.sort_by_key(GroupNavigationItem::position);
            for (index, item) in old_items.iter().enumerate() {
                item.set_position(&txn, index as i32).await?;
            }
        }

        txn.commit().await?;
        Ok(moved)
    }
    pub async fn unlink_sheet(&self, sheet_uuid: Uuid, group_uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        navigation_group_dashboard_sheets::Entity::delete_many().filter(navigation_group_dashboard_sheets::Column::DashboardSheetUuid.eq(sheet_uuid)).filter(navigation_group_dashboard_sheets::Column::GroupUuid.eq(group_uuid)).exec(&self.db).await?;
        Ok(())
    }
    pub async fn create_group_in_transaction(
        &self, name: String, position: i32, txn: &sea_orm::DatabaseTransaction,
    ) -> Result<navigation_groups::Model, sea_orm::DbErr> {
        let now = Utc::now().fixed_offset();
        navigation_groups::ActiveModel {
            uuid: Set(Uuid::new_v4()), name: Set(name), position: Set(position),
            created_at: Set(now), updated_at: Set(now),
        }.insert(txn).await
    }

    pub async fn link_table_in_transaction(
        &self, table_uuid: Uuid, group_uuid: Uuid, position: i32,
        txn: &sea_orm::DatabaseTransaction,
    ) -> Result<navigation_group_custom_tables::Model, sea_orm::DbErr> {
        navigation_group_custom_tables::ActiveModel {
            uuid: Set(Uuid::new_v4()), group_uuid: Set(group_uuid),
            table_uuid: Set(table_uuid), position: Set(position),
        }.insert(txn).await
    }

    pub async fn link_sheet_in_transaction(
        &self, sheet_uuid: Uuid, group_uuid: Uuid, position: i32,
        txn: &sea_orm::DatabaseTransaction,
    ) -> Result<navigation_group_dashboard_sheets::Model, sea_orm::DbErr> {
        navigation_group_dashboard_sheets::ActiveModel {
            uuid: Set(Uuid::new_v4()), group_uuid: Set(group_uuid),
            dashboard_sheet_uuid: Set(sheet_uuid), position: Set(position),
        }.insert(txn).await
    }

    pub async fn hide_table_in_transaction(
        &self, table_uuid: Uuid, txn: &sea_orm::DatabaseTransaction,
    ) -> Result<(), sea_orm::DbErr> {
        if hidden_custom_tables::Entity::find_by_id(table_uuid).one(txn).await?.is_none() {
            hidden_custom_tables::ActiveModel { table_uuid: Set(table_uuid) }.insert(txn).await?;
        }
        Ok(())
    }
}
