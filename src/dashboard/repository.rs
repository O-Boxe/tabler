use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, DatabaseTransaction, EntityTrait, QueryFilter, QueryOrder, Set,
    TransactionTrait,
};
use serde_json::Value;
use uuid::Uuid;

use crate::entities::{
    dashboard_calculations as calculations, dashboard_rows as rows, dashboard_searches as searches,
    dashboard_sheets as sheets, dashboard_widgets as widgets,
};

#[derive(Clone)]
pub struct DashboardRepository {
    db: DatabaseConnection,
}

impl DashboardRepository {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
    pub fn db(&self) -> &DatabaseConnection {
        &self.db
    }

    pub async fn find_table(
        &self,
        id: Uuid,
    ) -> Result<Option<crate::entities::custom_tables::Model>, sea_orm::DbErr> {
        crate::entities::custom_tables::Entity::find_by_id(id)
            .one(&self.db)
            .await
    }
    pub async fn find_field(
        &self,
        id: Uuid,
    ) -> Result<Option<crate::entities::custom_table_fields::Model>, sea_orm::DbErr> {
        crate::entities::custom_table_fields::Entity::find_by_id(id)
            .one(&self.db)
            .await
    }

    pub async fn list_sheets(&self) -> Result<Vec<sheets::Model>, sea_orm::DbErr> {
        sheets::Entity::find()
            .order_by_asc(sheets::Column::Name)
            .all(&self.db)
            .await
    }
    pub async fn find_sheet_in_transaction(&self, id: Uuid, transaction: &DatabaseTransaction) -> Result<Option<sheets::Model>, sea_orm::DbErr> {
        sheets::Entity::find_by_id(id).one(transaction).await
    }
    pub async fn find_sheet(&self, id: Uuid) -> Result<Option<sheets::Model>, sea_orm::DbErr> {
        sheets::Entity::find_by_id(id).one(&self.db).await
    }
    pub async fn create_sheet_in_transaction(&self, name: String, transaction: &DatabaseTransaction) -> Result<sheets::Model, sea_orm::DbErr> {
        sheets::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            name: Set(name),
            created_at: Set(Utc::now().into()),
            updated_at: Set(Utc::now().into()),
        }.insert(transaction).await
    }

    pub async fn create_sheet(&self, name: String) -> Result<sheets::Model, sea_orm::DbErr> {
        sheets::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            name: Set(name),
            created_at: Set(Utc::now().into()),
            updated_at: Set(Utc::now().into()),
        }
        .insert(&self.db)
        .await
    }
    pub async fn save_sheet(
        &self,
        model: sheets::Model,
        name: String,
    ) -> Result<sheets::Model, sea_orm::DbErr> {
        let mut active: sheets::ActiveModel = model.into();
        active.name = Set(name);
        active.updated_at = Set(Utc::now().into());
        active.update(&self.db).await
    }
    pub async fn delete_sheet(&self, id: Uuid) -> Result<(), sea_orm::DbErr> {
        sheets::Entity::delete_by_id(id).exec(&self.db).await?;
        Ok(())
    }

    pub async fn list_rows(&self, sheet_id: Uuid) -> Result<Vec<rows::Model>, sea_orm::DbErr> {
        rows::Entity::find()
            .filter(rows::Column::SheetUuid.eq(sheet_id))
            .order_by_asc(rows::Column::Position)
            .all(&self.db)
            .await
    }
    pub async fn find_row_in_transaction(&self, id: Uuid, transaction: &DatabaseTransaction) -> Result<Option<rows::Model>, sea_orm::DbErr> {
        rows::Entity::find_by_id(id).one(transaction).await
    }
    pub async fn find_row(&self, id: Uuid) -> Result<Option<rows::Model>, sea_orm::DbErr> {
        rows::Entity::find_by_id(id).one(&self.db).await
    }
    pub async fn create_row_in_transaction(&self, sheet_id: Uuid, position: i32, columns_count: i16, transaction: &DatabaseTransaction) -> Result<rows::Model, sea_orm::DbErr> {
        rows::ActiveModel { uuid: Set(Uuid::new_v4()), sheet_uuid: Set(sheet_id), position: Set(position), columns_count: Set(columns_count) }.insert(transaction).await
    }
    pub async fn create_row(
        &self,
        sheet_id: Uuid,
        position: i32,
        columns_count: i16,
    ) -> Result<rows::Model, sea_orm::DbErr> {
        rows::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            sheet_uuid: Set(sheet_id),
            position: Set(position),
            columns_count: Set(columns_count),
        }
        .insert(&self.db)
        .await
    }
    pub async fn save_row(
        &self,
        model: rows::Model,
        position: Option<i32>,
        columns_count: Option<i16>,
    ) -> Result<rows::Model, sea_orm::DbErr> {
        let mut active: rows::ActiveModel = model.into();
        if let Some(v) = position {
            active.position = Set(v);
        }
        if let Some(v) = columns_count {
            active.columns_count = Set(v);
        }
        active.update(&self.db).await
    }

    /// Updates the row width and compacts its widgets into consecutive slots.
    /// Temporary positions avoid collisions when a (row_uuid, position) unique
    /// constraint exists.
    pub async fn save_row_with_compacted_widgets(
        &self,
        model: rows::Model,
        position: Option<i32>,
        columns_count: i16,
    ) -> Result<rows::Model, sea_orm::DbErr> {
        let txn = self.db.begin().await?;
        let mut row_widgets = widgets::Entity::find()
            .filter(widgets::Column::RowUuid.eq(model.uuid))
            .order_by_asc(widgets::Column::Position)
            .all(&txn)
            .await?;

        for (index, widget) in row_widgets.iter_mut().enumerate() {
            let mut active: widgets::ActiveModel = widget.clone().into();
            // Existing slots are non-negative; negative temporary slots avoid
            // collisions without risking i16 overflow near the maximum value.
            active.position = Set(-((index as i16) + 1));
            active.updated_at = Set(Utc::now().into());
            *widget = active.update(&txn).await?;
        }

        for (index, widget) in row_widgets.into_iter().enumerate() {
            let mut active: widgets::ActiveModel = widget.into();
            active.position = Set(index as i16);
            active.updated_at = Set(Utc::now().into());
            active.update(&txn).await?;
        }

        let mut active: rows::ActiveModel = model.into();
        if let Some(value) = position {
            active.position = Set(value);
        }
        active.columns_count = Set(columns_count);
        let updated = active.update(&txn).await?;
        txn.commit().await?;
        Ok(updated)
    }
    pub async fn delete_row(&self, id: Uuid) -> Result<(), sea_orm::DbErr> {
        rows::Entity::delete_by_id(id).exec(&self.db).await?;
        Ok(())
    }

    pub async fn list_widgets_in_transaction(&self, row_id: Uuid, transaction: &DatabaseTransaction) -> Result<Vec<widgets::Model>, sea_orm::DbErr> {
        widgets::Entity::find().filter(widgets::Column::RowUuid.eq(row_id)).all(transaction).await
    }
    pub async fn list_widgets(&self, row_id: Uuid) -> Result<Vec<widgets::Model>, sea_orm::DbErr> {
        widgets::Entity::find()
            .filter(widgets::Column::RowUuid.eq(row_id))
            .order_by_asc(widgets::Column::Position)
            .all(&self.db)
            .await
    }
    pub async fn find_widget(&self, id: Uuid) -> Result<Option<widgets::Model>, sea_orm::DbErr> {
        widgets::Entity::find_by_id(id).one(&self.db).await
    }
    pub async fn create_widget_in_transaction(&self, row_id: Uuid, p: crate::dashboard::CreateWidget, transaction: &DatabaseTransaction) -> Result<widgets::Model, sea_orm::DbErr> {
        widgets::ActiveModel {
            uuid: Set(Uuid::new_v4()), row_uuid: Set(row_id), position: Set(p.position), name: Set(p.name),
            widget_type: Set(p.widget_type), frequency: Set(p.frequency), calculation_scope: Set(p.calculation_scope),
            created_at: Set(Utc::now().into()), updated_at: Set(Utc::now().into()),
        }.insert(transaction).await
    }
    pub async fn create_widget(
        &self,
        row_id: Uuid,
        p: crate::dashboard::CreateWidget,
    ) -> Result<widgets::Model, sea_orm::DbErr> {
        widgets::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            row_uuid: Set(row_id),
            position: Set(p.position),
            name: Set(p.name),
            widget_type: Set(p.widget_type),
            frequency: Set(p.frequency),
            calculation_scope: Set(p.calculation_scope),
            created_at: Set(Utc::now().into()),
            updated_at: Set(Utc::now().into()),
        }
        .insert(&self.db)
        .await
    }
    pub async fn save_widget(
        &self,
        model: widgets::Model,
        p: crate::dashboard::UpdateWidget,
    ) -> Result<widgets::Model, sea_orm::DbErr> {
        let mut a: widgets::ActiveModel = model.into();
        if let Some(v) = p.position {
            a.position = Set(v);
        }
        if let Some(v) = p.name {
            a.name = Set(v);
        }
        if let Some(v) = p.widget_type {
            a.widget_type = Set(v);
        }
        if let Some(v) = p.frequency {
            a.frequency = Set(v);
        }
        if let Some(v) = p.calculation_scope {
            a.calculation_scope = Set(v);
        }
        a.updated_at = Set(Utc::now().into());
        a.update(&self.db).await
    }
    pub async fn move_widget(
        &self,
        widget_id: Uuid,
        target_row_id: Uuid,
        target_position: i16,
        swap_widget_id: Option<Uuid>,
    ) -> Result<(), sea_orm::DbErr> {
        let txn = self.db.begin().await?;
        let source = widgets::Entity::find_by_id(widget_id)
            .one(&txn)
            .await?
            .ok_or(sea_orm::DbErr::RecordNotFound(format!(
                "dashboard widget {widget_id}"
            )))?;
        let mut source_active: widgets::ActiveModel = source.clone().into();
        source_active.row_uuid = Set(target_row_id);
        source_active.position = Set(target_position);
        source_active.updated_at = Set(Utc::now().into());
        source_active.update(&txn).await?;

        if let Some(other_id) = swap_widget_id {
            if other_id != widget_id {
                let target = widgets::Entity::find_by_id(other_id)
                    .one(&txn)
                    .await?
                    .ok_or(sea_orm::DbErr::RecordNotFound(format!(
                        "dashboard widget {other_id}"
                    )))?;
                let mut target_active: widgets::ActiveModel = target.into();
                target_active.row_uuid = Set(source.row_uuid);
                target_active.position = Set(source.position);
                target_active.updated_at = Set(Utc::now().into());
                target_active.update(&txn).await?;
            }
        }
        txn.commit().await?;
        Ok(())
    }
    pub async fn delete_widget(&self, id: Uuid) -> Result<(), sea_orm::DbErr> {
        widgets::Entity::delete_by_id(id).exec(&self.db).await?;
        Ok(())
    }

    pub async fn list_searches(
        &self,
        widget_id: Uuid,
    ) -> Result<Vec<searches::Model>, sea_orm::DbErr> {
        searches::Entity::find()
            .filter(searches::Column::WidgetUuid.eq(widget_id))
            .order_by_asc(searches::Column::Position)
            .all(&self.db)
            .await
    }
    pub async fn find_search(&self, id: Uuid) -> Result<Option<searches::Model>, sea_orm::DbErr> {
        searches::Entity::find_by_id(id).one(&self.db).await
    }
    pub async fn create_search(
        &self,
        widget_id: Uuid,
        p: crate::dashboard::CreateSearch,
    ) -> Result<searches::Model, sea_orm::DbErr> {
        searches::ActiveModel {
            uuid: Set(p.uuid.unwrap_or_else(Uuid::new_v4)),
            widget_uuid: Set(widget_id),
            name: Set(p.name),
            table_uuid: Set(p.table_uuid),
            filter: Set(p.filter),
            date_field_uuid: Set(p.date_field_uuid),
            position: Set(p.position),
        }
        .insert(&self.db)
        .await
    }
    pub async fn save_search(
        &self,
        model: searches::Model,
        p: crate::dashboard::UpdateSearch,
    ) -> Result<searches::Model, sea_orm::DbErr> {
        let mut a: searches::ActiveModel = model.into();
        if let Some(v) = p.name {
            a.name = Set(v);
        }
        if let Some(v) = p.table_uuid {
            a.table_uuid = Set(v);
        }
        if let Some(v) = p.filter {
            a.filter = Set(v);
        }
        if let Some(v) = p.date_field_uuid {
            a.date_field_uuid = Set(v);
        }
        if let Some(v) = p.position {
            a.position = Set(v);
        }
        a.update(&self.db).await
    }
    pub async fn delete_search(&self, id: Uuid) -> Result<(), sea_orm::DbErr> {
        searches::Entity::delete_by_id(id).exec(&self.db).await?;
        Ok(())
    }

    pub async fn list_calculations(
        &self,
        widget_id: Uuid,
    ) -> Result<Vec<calculations::Model>, sea_orm::DbErr> {
        calculations::Entity::find()
            .filter(calculations::Column::WidgetUuid.eq(widget_id))
            .all(&self.db)
            .await
    }
    pub async fn find_calculation(
        &self,
        id: Uuid,
    ) -> Result<Option<calculations::Model>, sea_orm::DbErr> {
        calculations::Entity::find_by_id(id).one(&self.db).await
    }
    pub async fn create_calculation(
        &self,
        widget_id: Uuid,
        p: crate::dashboard::CreateCalculation,
    ) -> Result<calculations::Model, sea_orm::DbErr> {
        calculations::ActiveModel {
            uuid: Set(p.uuid.unwrap_or_else(Uuid::new_v4)),
            widget_uuid: Set(widget_id),
            search_uuid: Set(p.search_uuid),
            field_uuid: Set(p.field_uuid),
            name: Set(p.name),
            operation: Set(p.operation),
            left_calculation_uuid: Set(p.left_calculation_uuid),
            right_calculation_uuid: Set(p.right_calculation_uuid),
            hidden: Set(p.hidden),
        }
        .insert(&self.db)
        .await
    }
    pub async fn save_calculation(
        &self,
        model: calculations::Model,
        p: crate::dashboard::UpdateCalculation,
    ) -> Result<calculations::Model, sea_orm::DbErr> {
        let mut a: calculations::ActiveModel = model.into();
        if let Some(v) = p.search_uuid {
            a.search_uuid = Set(Some(v));
        }
        if let Some(v) = p.field_uuid {
            a.field_uuid = Set(Some(v));
        }
        if let Some(v) = p.name {
            a.name = Set(v);
        }
        if let Some(v) = p.operation {
            a.operation = Set(v);
        }
        if let Some(v) = p.left_calculation_uuid {
            a.left_calculation_uuid = Set(Some(v));
        }
        if let Some(v) = p.right_calculation_uuid {
            a.right_calculation_uuid = Set(Some(v));
        }
        if let Some(v) = p.hidden {
            a.hidden = Set(v);
        }
        a.update(&self.db).await
    }
    pub async fn delete_calculation(&self, id: Uuid) -> Result<(), sea_orm::DbErr> {
        calculations::Entity::delete_by_id(id)
            .exec(&self.db)
            .await?;
        Ok(())
    }

    pub async fn create_widget_full(
        &self,
        row_id: Uuid,
        payload: crate::dashboard::WidgetPayload,
    ) -> Result<crate::dashboard::WidgetDetails, sea_orm::DbErr> {
        let txn = self.db.begin().await?;
        let result = self.create_widget_full_in_transaction(row_id, payload, &txn).await?;
        txn.commit().await?;
        Ok(result)
    }

    pub async fn create_widget_full_in_transaction(
        &self,
        row_id: Uuid,
        payload: crate::dashboard::WidgetPayload,
        txn: &DatabaseTransaction,
    ) -> Result<crate::dashboard::WidgetDetails, sea_orm::DbErr> {
        let widget_id = Uuid::new_v4();
        let now = Utc::now().into();
        let widget = widgets::ActiveModel {
            uuid: Set(widget_id),
            row_uuid: Set(row_id),
            position: Set(payload.widget.position),
            name: Set(payload.widget.name),
            widget_type: Set(payload.widget.widget_type),
            frequency: Set(payload.widget.frequency),
            calculation_scope: Set(payload.widget.calculation_scope),
            created_at: Set(now),
            updated_at: Set(now),
        }
        .insert(&txn)
        .await?;

        for search in payload.searches {
            searches::ActiveModel {
                uuid: Set(search.uuid.unwrap_or_else(Uuid::new_v4)),
                widget_uuid: Set(widget_id),
                name: Set(search.name),
                table_uuid: Set(search.table_uuid),
                filter: Set(search.filter),
                date_field_uuid: Set(search.date_field_uuid),
                position: Set(search.position),
            }
            .insert(&txn)
            .await?;
        }

        for calculation in payload.calculations {
            calculations::ActiveModel {
                uuid: Set(calculation.uuid.unwrap_or_else(Uuid::new_v4)),
                widget_uuid: Set(widget_id),
                search_uuid: Set(calculation.search_uuid),
                field_uuid: Set(calculation.field_uuid),
                name: Set(calculation.name),
                operation: Set(calculation.operation),
                left_calculation_uuid: Set(calculation.left_calculation_uuid),
                right_calculation_uuid: Set(calculation.right_calculation_uuid),
                hidden: Set(calculation.hidden),
            }
            .insert(&txn)
            .await?;
        }

        let searches = searches::Entity::find()
            .filter(searches::Column::WidgetUuid.eq(widget_id))
            .order_by_asc(searches::Column::Position)
            .all(&txn)
            .await?;
        let calculations = calculations::Entity::find()
            .filter(calculations::Column::WidgetUuid.eq(widget_id))
            .all(&txn)
            .await?;
        Ok(crate::dashboard::WidgetDetails {
            widget,
            searches,
            calculations,
        })
    }

    pub async fn update_widget_full(
        &self,
        widget_id: Uuid,
        payload: crate::dashboard::WidgetPayload,
    ) -> Result<crate::dashboard::WidgetDetails, sea_orm::DbErr> {
        let txn = self.db.begin().await?;
        let model = widgets::Entity::find_by_id(widget_id)
            .one(&txn)
            .await?
            .ok_or(sea_orm::DbErr::RecordNotFound(format!(
                "dashboard widget {widget_id}"
            )))?;
        let mut active: widgets::ActiveModel = model.into();
        active.position = Set(payload.widget.position);
        active.name = Set(payload.widget.name);
        active.widget_type = Set(payload.widget.widget_type);
        active.frequency = Set(payload.widget.frequency);
        active.calculation_scope = Set(payload.widget.calculation_scope);
        active.updated_at = Set(Utc::now().into());
        let widget = active.update(&txn).await?;

        calculations::Entity::delete_many()
            .filter(calculations::Column::WidgetUuid.eq(widget_id))
            .exec(&txn)
            .await?;
        searches::Entity::delete_many()
            .filter(searches::Column::WidgetUuid.eq(widget_id))
            .exec(&txn)
            .await?;

        for search in payload.searches {
            searches::ActiveModel {
                uuid: Set(search.uuid.unwrap_or_else(Uuid::new_v4)),
                widget_uuid: Set(widget_id),
                name: Set(search.name),
                table_uuid: Set(search.table_uuid),
                filter: Set(search.filter),
                date_field_uuid: Set(search.date_field_uuid),
                position: Set(search.position),
            }
            .insert(&txn)
            .await?;
        }
        for calculation in payload.calculations {
            calculations::ActiveModel {
                uuid: Set(calculation.uuid.unwrap_or_else(Uuid::new_v4)),
                widget_uuid: Set(widget_id),
                search_uuid: Set(calculation.search_uuid),
                field_uuid: Set(calculation.field_uuid),
                name: Set(calculation.name),
                operation: Set(calculation.operation),
                left_calculation_uuid: Set(calculation.left_calculation_uuid),
                right_calculation_uuid: Set(calculation.right_calculation_uuid),
                hidden: Set(calculation.hidden),
            }
            .insert(&txn)
            .await?;
        }

        let searches = searches::Entity::find()
            .filter(searches::Column::WidgetUuid.eq(widget_id))
            .order_by_asc(searches::Column::Position)
            .all(&txn)
            .await?;
        let calculations = calculations::Entity::find()
            .filter(calculations::Column::WidgetUuid.eq(widget_id))
            .all(&txn)
            .await?;
        txn.commit().await?;
        Ok(crate::dashboard::WidgetDetails {
            widget,
            searches,
            calculations,
        })
    }

    pub async fn delete_widget_full(&self, widget_id: Uuid) -> Result<(), sea_orm::DbErr> {
        let txn = self.db.begin().await?;
        calculations::Entity::delete_many()
            .filter(calculations::Column::WidgetUuid.eq(widget_id))
            .exec(&txn)
            .await?;
        searches::Entity::delete_many()
            .filter(searches::Column::WidgetUuid.eq(widget_id))
            .exec(&txn)
            .await?;
        widgets::Entity::delete_by_id(widget_id).exec(&txn).await?;
        txn.commit().await?;
        Ok(())
    }
}
