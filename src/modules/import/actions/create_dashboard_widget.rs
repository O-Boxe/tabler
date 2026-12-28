use async_trait::async_trait;
use crate::{
    dashboard::CreateWidget,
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
        if context.dashboard_widget_indexes.contains_key(&self.0.uuid) {
            return Err(procedure_error(index, "dashboard widget is declared more than once"));
        }
        if !context.dashboard_row_indexes.contains_key(&self.0.row_uuid) {
            return Err(procedure_error(index, "dashboard widget references a row that must be declared first"));
        }
        if self.0.name.trim().is_empty() { return Err(procedure_error(index, "dashboard widget name is required")); }
        let position = context.dashboard_widget_indexes.len();
        context.dashboard_widget_indexes.insert(self.0.uuid, position);
        Ok(())
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { context.attempted_action = Some(PreviewAction::Ignored); return Ok(PreviewAction::Ignored); }
        let row_uuid = context.dashboard_row_uuid(self.0.row_uuid, index)?;
        context.attempted_action = Some(PreviewAction::Create);
        let model = context.services.create_dashboard_widget(row_uuid, CreateWidget {
            position: self.0.position, name: self.0.name.clone(), widget_type: self.0.widget_type.clone(),
            frequency: self.0.frequency.clone(), calculation_scope: String::new(),
        }).await?;
        context.resolved_dashboard_widgets.insert(self.0.uuid, model.uuid);
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { return Ok(PreviewAction::Ignored); }
        let row_uuid = context.dashboard_row_uuid(self.0.row_uuid, index)?;
        let model = context.services.create_dashboard_widget(row_uuid, CreateWidget {
            position: self.0.position, name: self.0.name.clone(), widget_type: self.0.widget_type.clone(),
            frequency: self.0.frequency.clone(), calculation_scope: String::new(),
        }).await?;
        context.state.map_dashboard_widget(self.0.uuid, model.uuid);
        Ok(PreviewAction::Create)
    }
}
