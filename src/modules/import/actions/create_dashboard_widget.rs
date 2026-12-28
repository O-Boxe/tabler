use async_trait::async_trait;
use crate::{
    dashboard::{CreateWidget, WidgetPayload},
    error::AppError,
    modules::{dto::ModuleImportDashboardWidgetDto, import::{action::ImportAction, actions::procedure_error, context::{ExecuteContext, PreviewContext, TestContext}, ModuleImportPreview, PreviewAction}},
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreateDashboardWidget(pub ModuleImportDashboardWidgetDto);

#[typetag::serde(name = "create_dashboard_widget")]
#[async_trait]
impl ImportAction for CreateDashboardWidget {
    fn operation_name(&self) -> &'static str { "create_dashboard_widget" }
    fn planned_action(&self, _: &ModuleImportPreview) -> PreviewAction { if self.0.ignore { PreviewAction::Ignored } else { PreviewAction::Create } }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        if self.0.ignore { return Ok(()); }
        if context.dashboard_widget_indexes.contains_key(&self.0.uuid) { return Err(procedure_error(index, "dashboard widget is declared more than once")); }
        if !context.dashboard_row_indexes.contains_key(&self.0.row_uuid) { return Err(procedure_error(index, "dashboard widget references a row that must be declared first")); }
        if self.0.name.trim().is_empty() { return Err(procedure_error(index, "dashboard widget name is required")); }
        // Every source table/field referenced by nested widget configuration must be declared in this module.
        for search in &self.0.searches {
            let table = context.table_index(search.table_uuid, index, "widget search references a table that is not declared in this module")?;
            if context.table_action(table) == PreviewAction::Ignored { return Err(procedure_error(index, "widget search references an ignored table")); }
            if !context.preview.tables[table].fields.iter().any(|f| f.original_field_uuid == search.date_field_uuid && f.action != PreviewAction::Ignored) {
                return Err(procedure_error(index, "widget search date_field_uuid must reference a field declared on its table in this module"));
            }
            validate_filter_fields(&search.filter, context, search.table_uuid, index)?;
        }
        for calculation in &self.0.calculations {
            if let Some(field_uuid) = calculation.field_uuid {
                let found = context.preview.tables.iter().any(|table| table.action != PreviewAction::Ignored && table.fields.iter().any(|f| f.original_field_uuid == field_uuid && f.action != PreviewAction::Ignored));
                if !found { return Err(procedure_error(index, "widget calculation field_uuid references a field that is not declared in this module")); }
            }
        }
        let position = context.dashboard_widget_indexes.len();
        context.dashboard_widget_indexes.insert(self.0.uuid, position);
        Ok(())
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { context.attempted_action = Some(PreviewAction::Ignored); return Ok(PreviewAction::Ignored); }
        let row_uuid = context.dashboard_row_uuid(self.0.row_uuid, index)?;
        let payload = self.build_payload(|id| context.table_uuid(id, index), |id| context.field_uuid(id, index), index)?;
        context.attempted_action = Some(PreviewAction::Create);
        let model = context.services.create_dashboard_widget(row_uuid, payload).await?;
        context.resolved_dashboard_widgets.insert(self.0.uuid, model.widget.uuid);
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { return Ok(PreviewAction::Ignored); }
        let row_uuid = context.dashboard_row_uuid(self.0.row_uuid, index)?;
        let payload = self.build_payload(|id| context.table_uuid(id, index), |id| context.field_uuid(id, index), index)?;
        let model = context.services.create_dashboard_widget(row_uuid, payload).await?;
        context.state.map_dashboard_widget(self.0.uuid, model.widget.uuid);
        Ok(PreviewAction::Create)
    }
}

impl CreateDashboardWidget {
    fn build_payload<T, F>(&self, mut table: T, mut field: F, index: usize) -> Result<WidgetPayload, AppError>
    where T: FnMut(uuid::Uuid) -> Result<uuid::Uuid, AppError>, F: FnMut(uuid::Uuid) -> Result<uuid::Uuid, AppError> {
        let mut searches = self.0.searches.clone();
        for search in &mut searches {
            search.table_uuid = table(search.table_uuid)?;
            search.date_field_uuid = field(search.date_field_uuid)?;
            remap_filter_field_uuids(&mut search.filter, &mut field, index)?;
        }
        let mut calculations = self.0.calculations.clone();
        for calculation in &mut calculations {
            if let Some(id) = calculation.field_uuid { calculation.field_uuid = Some(field(id)?); }
        }
        Ok(WidgetPayload {
            widget: CreateWidget { position: self.0.position, name: self.0.name.clone(), widget_type: self.0.widget_type.clone(), frequency: self.0.frequency.clone(), calculation_scope: String::new() },
            searches, calculations,
        })
    }
}

fn validate_filter_fields(value: &serde_json::Value, context: &PreviewContext<'_>, table_uuid: uuid::Uuid, index: usize) -> Result<(), AppError> {
    match value {
        serde_json::Value::Object(object) => for (key, value) in object {
            if key == "field_uuid" {
                let id = value.as_str().and_then(|s| uuid::Uuid::parse_str(s).ok()).ok_or_else(|| procedure_error(index, "filter contains an invalid field_uuid"))?;
                let table = context.preview.tables.iter().find(|t| t.original_table_uuid == table_uuid).ok_or_else(|| procedure_error(index, "widget filter table is not declared"))?;
                if !table.fields.iter().any(|f| f.original_field_uuid == id && f.action != PreviewAction::Ignored) {
                    return Err(procedure_error(index, "widget filter field_uuid must reference a field declared on its search table"));
                }
            } else { validate_filter_fields(value, context, table_uuid, index)?; }
        },
        serde_json::Value::Array(items) => for item in items { validate_filter_fields(item, context, table_uuid, index)?; },
        _ => {}
    }
    Ok(())
}

fn remap_filter_field_uuids<F>(value: &mut serde_json::Value, field: &mut F, index: usize) -> Result<(), AppError>
where F: FnMut(uuid::Uuid) -> Result<uuid::Uuid, AppError> {
    match value {
        serde_json::Value::Object(object) => for (key, value) in object.iter_mut() {
            if key == "field_uuid" {
                let raw = value.as_str().ok_or_else(|| procedure_error(index, "filter contains an invalid field_uuid"))?;
                let source = uuid::Uuid::parse_str(raw).map_err(|_| procedure_error(index, "filter contains an invalid field_uuid"))?;
                *value = serde_json::Value::String(field(source)?.to_string());
            } else { remap_filter_field_uuids(value, field, index)?; }
        },
        serde_json::Value::Array(items) => for item in items { remap_filter_field_uuids(item, field, index)?; },
        _ => {}
    }
    Ok(())
}
