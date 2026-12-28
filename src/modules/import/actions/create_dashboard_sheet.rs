use async_trait::async_trait;
use crate::{
    dashboard::CreateSheet,
    error::AppError,
    modules::{dto::ModuleImportDashboardSheetDto, import::{action::ImportAction, actions::procedure_error, context::{ExecuteContext, PreviewContext, TestContext}, ModuleImportPreview, PreviewAction}},
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreateDashboardSheet(pub ModuleImportDashboardSheetDto);

#[typetag::serde(name = "create_dashboard_sheet")]
#[async_trait]
impl ImportAction for CreateDashboardSheet {
    fn operation_name(&self) -> &'static str { "create_dashboard_sheet" }
    fn planned_action(&self, _: &ModuleImportPreview) -> PreviewAction { if self.0.ignore { PreviewAction::Ignored } else { PreviewAction::Create } }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        if context.dashboard_sheet_indexes.contains_key(&self.0.uuid) {
            return Err(procedure_error(index, "dashboard sheet is declared more than once"));
        }
        if !self.0.ignore {
            if self.0.name.trim().is_empty() { return Err(procedure_error(index, "dashboard sheet name is required")); }
            let position = context.dashboard_sheet_indexes.len();
            context.dashboard_sheet_indexes.insert(self.0.uuid, position);
        }
        Ok(())
    }

    async fn test(&self, context: &mut TestContext<'_>, _: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { context.attempted_action = Some(PreviewAction::Ignored); return Ok(PreviewAction::Ignored); }
        context.attempted_action = Some(PreviewAction::Create);
        let model = context.services.create_dashboard_sheet(CreateSheet { name: self.0.name.clone() }).await?;
        context.resolved_dashboard_sheets.insert(self.0.uuid, model.uuid);
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, _: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { return Ok(PreviewAction::Ignored); }
        let model = context.services.create_dashboard_sheet(CreateSheet { name: self.0.name.clone() }).await?;
        context.state.map_dashboard_sheet(self.0.uuid, model.uuid);
        Ok(PreviewAction::Create)
    }
}
