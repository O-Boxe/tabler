
use super::super::repository::DashboardRepository;
use super::{calculation::DashboardCalculationService, search::DashboardSearchService};
use crate::{
    custom_tables::{
        records::CustomTableRecordService,
        repository::SeaOrmCustomTableRepository,
    },
    dashboard::{
        CreateWidget, UpdateWidget, WidgetPayload, WidgetDetails, WidgetTestResult,
    },
    error::AppError,
};
use uuid::Uuid;
use sea_orm::{DatabaseTransaction, EntityTrait};
use std::collections::HashMap;
use serde_json::Value;
use crate::{context::RequestContext, custom_tables::records::CustomTableRecordResponse};
use super::widgets::{config::scope_for_widget_type, DashboardWidgets};

#[derive(Clone)]
pub struct DashboardWidgetService {
    repository: DashboardRepository,
    search_service: DashboardSearchService,
    calculation_service: DashboardCalculationService,
    record_service: CustomTableRecordService<SeaOrmCustomTableRepository>,
    widgets: DashboardWidgets,
}
impl DashboardWidgetService {
    pub fn new(
        repository: DashboardRepository,
        search_service: DashboardSearchService,
        calculation_service: DashboardCalculationService,
        record_service: CustomTableRecordService<SeaOrmCustomTableRepository>,
    ) -> Self {
        let widgets = DashboardWidgets::new(
            repository.clone(),
            search_service.clone(),
            calculation_service.clone(),
            record_service.clone(),
        );
        Self { repository, search_service, calculation_service, record_service, widgets }
    }
    pub async fn list(
        &self,
        row_id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_widgets::Model>, AppError> {
        Ok(self.repository.list_widgets(row_id).await?)
    }
    pub async fn get_model(
        &self,
        id: Uuid,
    ) -> Result<crate::entities::dashboard_widgets::Model, AppError> {
        self.repository
            .find_widget(id)
            .await?
            .ok_or_else(|| AppError::Validation(format!("dashboard widget {id} not found")))
    }
    pub async fn create(
        &self,
        row_id: Uuid,
        mut p: CreateWidget,
    ) -> Result<crate::entities::dashboard_widgets::Model, AppError> {
        let row = self
            .repository
            .find_row(row_id)
            .await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {row_id} not found")))?;
        let widgets = self.repository.list_widgets(row_id).await?;
        if widgets.len() >= row.columns_count as usize {
            return Err(AppError::Validation(
                "this row has no available widget cell".into(),
            ));
        }
        p.calculation_scope = scope_for_widget_type(&p.widget_type)?.to_string();
        self.widgets.validate_config(&p.widget_type, &p.frequency, &p.name)?;
        Ok(self.repository.create_widget(row_id, p).await?)
    }
    pub async fn create_in_transaction(&self, row_id: Uuid, mut p: CreateWidget, transaction: &DatabaseTransaction) -> Result<crate::entities::dashboard_widgets::Model, AppError> {
        let row = self.repository.find_row_in_transaction(row_id, transaction).await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {row_id} not found")))?;
        let widgets = self.repository.list_widgets_in_transaction(row_id, transaction).await?;
        if widgets.len() >= row.columns_count as usize { return Err(AppError::Validation("this row has no available widget cell".into())); }
        p.calculation_scope = scope_for_widget_type(&p.widget_type)?.to_string();
        self.widgets.validate_config(&p.widget_type, &p.frequency, &p.name)?;
        Ok(self.repository.create_widget_in_transaction(row_id, p, transaction).await?)
    }
    pub async fn update(
        &self,
        id: Uuid,
        mut p: UpdateWidget,
    ) -> Result<crate::entities::dashboard_widgets::Model, AppError> {
        let model = self.get_model(id).await?;
        let widget_type = p.widget_type.as_deref().unwrap_or(&model.widget_type);
        p.calculation_scope = Some(scope_for_widget_type(widget_type)?.to_string());
        self.widgets.validate_config(
            widget_type,
            p.frequency.as_deref().unwrap_or(&model.frequency),
            p.name.as_deref().unwrap_or(&model.name),
        )?;
        Ok(self.repository.save_widget(model, p).await?)
    }
    pub async fn move_to_row(
        &self,
        id: Uuid,
        payload: crate::dashboard::MoveWidget,
    ) -> Result<(), AppError> {
        let source = self.get_model(id).await?;
        let target_row = self.repository.find_row(payload.row_uuid).await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {} not found", payload.row_uuid)))?;
        let source_row = self.repository.find_row(source.row_uuid).await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {} not found", source.row_uuid)))?;
        if source_row.sheet_uuid != target_row.sheet_uuid {
            return Err(AppError::Validation("a widget can only be moved within the same dashboard sheet".into()));
        }
        if payload.position < 0 || payload.position >= target_row.columns_count {
            return Err(AppError::Validation("target widget position is outside the row columns".into()));
        }
        if let Some(other_id) = payload.swap_widget_uuid {
            let other = self.get_model(other_id).await?;
            if other.row_uuid != target_row.uuid {
                return Err(AppError::Validation("target widget does not belong to the destination row".into()));
            }
        } else if source.row_uuid != target_row.uuid {
            let widgets = self.repository.list_widgets(target_row.uuid).await?;
            if widgets.len() >= target_row.columns_count as usize {
                return Err(AppError::Validation("destination row has no free widget slot".into()));
            }
        }
        self.repository.move_widget(id, target_row.uuid, payload.position, payload.swap_widget_uuid).await?;
        Ok(())
    }

    pub async fn delete(&self, id: Uuid) -> Result<(), AppError> {
        let widget = self.get_model(id).await?;
        self.widgets.delete(id, &widget.widget_type).await
    }

    pub async fn get(&self, id: Uuid) -> Result<WidgetDetails, AppError> {
        let widget = self.get_model(id).await?;
        let searches = self.search_service.list(id).await?;
        let calculations = self.calculation_service.list(id).await?;
        Ok(WidgetDetails { widget, searches, calculations })
    }

    /// Compte les enregistrements correspondant à une recherche sans charger les lignes.
    pub async fn count_search(&self, search_id: Uuid, context: RequestContext) -> Result<crate::dashboard::SearchCountResult, AppError> {
        let search = self.search_service.get(search_id).await?;
        let widget = self.get_model(search.widget_uuid).await?;
        let role_filters = role_filters_for_dashboard(&context)?;
        if context.portal_table_uuid.is_some() && !role_filters.contains_key(&search.table_uuid) {
            return Err(AppError::RecordRestricted);
        }
        let role_filter = role_filters.get(&search.table_uuid).cloned().filter(|filter| {
            filter.as_object().is_some_and(|object| !object.is_empty())
        });
        let matching_records = self.record_service.for_each_dashboard_record(
            search.table_uuid,
            Some(search.filter.clone()),
            search.date_field_uuid,
            &[],
            &widget.frequency,
            false,
            role_filter,
            context.portal_record.as_ref(),
            |_, _| Ok(()),
        ).await?;

        Ok(crate::dashboard::SearchCountResult {
            search_uuid: search.uuid,
            name: search.name,
            matching_records,
        })
    }

    /// Exécute toutes les recherches et calculs du widget sans modifier sa configuration.
    /// Les lignes des tables personnalisées sont lues une par une via un curseur SQL.
    /// Délègue l'exécution au widget concret (global ou périodique).
    pub async fn test(&self, id: Uuid, context: RequestContext) -> Result<WidgetTestResult, AppError> {
        let widget = self.get_model(id).await?;
        self.widgets.get_data(id, &widget.widget_type, role_filters_for_dashboard(&context)?, context.portal_record.as_ref(), context.portal_table_uuid.is_some()).await
    }

    pub async fn create_full(&self, row_id: Uuid, mut payload: WidgetPayload) -> Result<WidgetDetails, AppError> {
        let row = self.repository.find_row(row_id).await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {row_id} not found")))?;
        let widgets = self.repository.list_widgets(row_id).await?;
        if widgets.len() >= row.columns_count as usize {
            return Err(AppError::Validation("this row has no available widget cell".into()));
        }
        payload.widget.calculation_scope = scope_for_widget_type(&payload.widget.widget_type)?.to_string();
        self.widgets.validate_config(
            &payload.widget.widget_type,
            &payload.widget.frequency,
            &payload.widget.name,
        )?;
        Ok(self.repository.create_widget_full(row_id, payload).await?)
    }

    pub async fn create_full_in_transaction(&self, row_id: Uuid, mut payload: WidgetPayload, transaction: &DatabaseTransaction) -> Result<WidgetDetails, AppError> {
        let row = self.repository.find_row_in_transaction(row_id, transaction).await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {row_id} not found")))?;
        let widgets = self.repository.list_widgets_in_transaction(row_id, transaction).await?;
        if widgets.len() >= row.columns_count as usize { return Err(AppError::Validation("this row has no available widget cell".into())); }
        payload.widget.calculation_scope = scope_for_widget_type(&payload.widget.widget_type)?.to_string();
        self.widgets.validate_config(&payload.widget.widget_type, &payload.widget.frequency, &payload.widget.name)?;
        for search in &payload.searches {
            if search.name.trim().is_empty() { return Err(AppError::Validation("search name is required".into())); }
            let table = crate::entities::custom_tables::Entity::find_by_id(search.table_uuid).one(transaction).await?
                .ok_or_else(|| AppError::Validation(format!("custom table {} not found", search.table_uuid)))?;
            let field = crate::entities::custom_table_fields::Entity::find_by_id(search.date_field_uuid).one(transaction).await?
                .ok_or_else(|| AppError::Validation(format!("date field {} not found", search.date_field_uuid)))?;
            if field.table_uuid != table.uuid { return Err(AppError::Validation("date field must belong to the selected custom table".into())); }
            if payload.widget.frequency == "day" && field.r#type != "date_time" { return Err(AppError::Validation("daily dashboard searches require a date_time field".into())); }
            if payload.widget.frequency != "day" && !matches!(field.r#type.as_str(), "date" | "date_time" | "created_at" | "updated_at") { return Err(AppError::Validation("dashboard date field must be a date or datetime field".into())); }
        }
        for calculation in &payload.calculations {
            if let Some(field_uuid) = calculation.field_uuid {
                if crate::entities::custom_table_fields::Entity::find_by_id(field_uuid).one(transaction).await?.is_none() {
                    return Err(AppError::Validation(format!("calculation field {field_uuid} not found")));
                }
            }
        }
        self.repository.create_widget_full_in_transaction(row_id, payload, transaction).await.map_err(AppError::from)
    }

    pub async fn update_full(&self, id: Uuid, mut payload: WidgetPayload) -> Result<WidgetDetails, AppError> {
        let current = self.get_model(id).await?;
        payload.widget.calculation_scope = scope_for_widget_type(&payload.widget.widget_type)?.to_string();
        self.widgets.validate_config(
            &payload.widget.widget_type,
            &payload.widget.frequency,
            &payload.widget.name,
        )?;
        // Validate nested payload references before opening the write transaction.
        for search in &payload.searches {
            if search.name.trim().is_empty() {
                return Err(AppError::Validation("search name is required".into()));
            }
            if self.repository.find_table(search.table_uuid).await?.is_none() {
                return Err(AppError::Validation(format!("custom table {} not found", search.table_uuid)));
            }
            let field = self.repository.find_field(search.date_field_uuid).await?
                .ok_or_else(|| AppError::Validation(format!("date field {} not found", search.date_field_uuid)))?;
            if field.table_uuid != search.table_uuid {
                return Err(AppError::Validation("date field must belong to the selected custom table".into()));
            }
            if payload.widget.frequency == "day" && field.r#type != "date_time" {
                return Err(AppError::Validation("daily dashboard searches require a date_time field".into()));
            }
            if payload.widget.frequency != "day" && !matches!(field.r#type.as_str(), "date" | "date_time" | "created_at" | "updated_at") {
                return Err(AppError::Validation("dashboard date field must be a date or datetime field".into()));
            }
        }
        for calculation in &payload.calculations {
            let source = matches!(calculation.operation.as_str(), "sum" | "average" | "count");
            let binary = matches!(calculation.operation.as_str(), "add" | "subtract" | "multiply" | "divide");
            if !source && !binary {
                return Err(AppError::Validation(format!("unsupported calculation operation '{}'", calculation.operation)));
            }
            let valid_source = match calculation.operation.as_str() {
                "sum" | "average" => calculation.search_uuid.is_some() && calculation.field_uuid.is_some(),
                "count" => calculation.search_uuid.is_some() && calculation.field_uuid.is_none(),
                _ => false,
            };
            if source && (!valid_source || calculation.left_calculation_uuid.is_some() || calculation.right_calculation_uuid.is_some()) {
                return Err(AppError::Validation("sum/average require search_uuid and field_uuid; count requires search_uuid only".into()));
            }
            if binary && (calculation.search_uuid.is_some() || calculation.field_uuid.is_some() || calculation.left_calculation_uuid.is_none() || calculation.right_calculation_uuid.is_none()) {
                return Err(AppError::Validation("combined calculations require left and right calculation UUIDs only".into()));
            }
        }
        let _ = current;
        self.repository.update_widget_full(id, payload).await.map_err(AppError::from)
    }

    pub async fn create_search(
        &self,
        id: Uuid,
        p: crate::dashboard::CreateSearch,
    ) -> Result<crate::entities::dashboard_searches::Model, AppError> {
        self.get(id).await?;
        self.search_service.create(id, p).await
    }
    pub async fn update_search(
        &self,
        id: Uuid,
        search_id: Uuid,
        p: crate::dashboard::UpdateSearch,
    ) -> Result<crate::entities::dashboard_searches::Model, AppError> {
        self.get(id).await?;
        let search = self.search_service.get(search_id).await?;
        if search.widget_uuid != id {
            return Err(AppError::Validation(
                "search does not belong to this widget".into(),
            ));
        }
        self.search_service.update(search_id, p).await
    }
    pub async fn delete_search(&self, id: Uuid, search_id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        let search = self.search_service.get(search_id).await?;
        if search.widget_uuid != id {
            return Err(AppError::Validation(
                "search does not belong to this widget".into(),
            ));
        }
        self.search_service.delete(search_id).await
    }
    pub async fn create_calculation(
        &self,
        id: Uuid,
        p: crate::dashboard::CreateCalculation,
    ) -> Result<crate::entities::dashboard_calculations::Model, AppError> {
        self.get(id).await?;
        self.calculation_service.create(id, p).await
    }
    pub async fn update_calculation(
        &self,
        id: Uuid,
        calculation_id: Uuid,
        p: crate::dashboard::UpdateCalculation,
    ) -> Result<crate::entities::dashboard_calculations::Model, AppError> {
        self.get(id).await?;
        let calculation = self.calculation_service.get(calculation_id).await?;
        if calculation.widget_uuid != id {
            return Err(AppError::Validation(
                "calculation does not belong to this widget".into(),
            ));
        }
        self.calculation_service.update(calculation_id, p).await
    }
    pub async fn delete_calculation(&self, id: Uuid, calculation_id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        let calculation = self.calculation_service.get(calculation_id).await?;
        if calculation.widget_uuid != id {
            return Err(AppError::Validation(
                "calculation does not belong to this widget".into(),
            ));
        }
        self.calculation_service.delete(calculation_id).await
    }
    pub async fn searches(
        &self,
        id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_searches::Model>, AppError> {
        self.get(id).await?;
        self.search_service.list(id).await
    }
    pub async fn calculations(
        &self,
        id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_calculations::Model>, AppError> {
        self.get(id).await?;
        self.calculation_service.list(id).await
    }
}


fn role_filters_for_dashboard(context: &RequestContext) -> Result<HashMap<Uuid, Value>, AppError> {
    let mut filters = HashMap::new();
    let Some(role) = context.user_role.as_ref() else {
        if context.portal_table_uuid.is_some() {
            return Err(AppError::RecordRestricted);
        }
        return Ok(filters);
    };
    if context.portal_table_uuid.is_none() {
        return Ok(filters);
    }
    for table_role in role.table_roles.as_ref().into_iter().flatten() {
        if table_role.record_permissions.read {
            if let Some(filter) = table_role.record_filters.clone() {
                filters.insert(table_role.table_uuid, filter);
            } else {
                // Keep a matchable empty filter marker for tables with read access
                // but no row-level restriction.
                filters.insert(table_role.table_uuid, serde_json::json!({}));
            }
        }
    }
    Ok(filters)
}
