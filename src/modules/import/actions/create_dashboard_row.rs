use async_trait::async_trait;
use crate::{
    dashboard::CreateRow,
    error::AppError,
    modules::{dto::ModuleImportDashboardRowDto, import::{action::ImportAction, actions::procedure_error, context::{ExecuteContext, PreviewContext, TestContext}, ModuleImportPreview, PreviewAction}},
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreateDashboardRow(pub ModuleImportDashboardRowDto);

#[typetag::serde(name = "create_dashboard_row")]
#[async_trait]
impl ImportAction for CreateDashboardRow {
    fn operation_name(&self) -> &'static str { "create_dashboard_row" }
    fn planned_action(&self, _: &ModuleImportPreview) -> PreviewAction { if self.0.ignore { PreviewAction::Ignored } else { PreviewAction::Create } }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        if self.0.ignore { return Ok(()); }
        if context.dashboard_row_indexes.contains_key(&self.0.uuid) { return Err(procedure_error(index, "dashboard row is declared more than once")); }
        if !context.dashboard_sheet_indexes.contains_key(&self.0.sheet_uuid) {
            return Err(procedure_error(index, "dashboard row references a sheet that must be declared first"));
        }
        if !(1..=4).contains(&self.0.columns_count) { return Err(procedure_error(index, "columns_count must be between 1 and 4")); }
        let position = context.dashboard_row_indexes.len();
        context.dashboard_row_indexes.insert(self.0.uuid, position);
        Ok(())
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { context.attempted_action = Some(PreviewAction::Ignored); return Ok(PreviewAction::Ignored); }
        let sheet_uuid = context.dashboard_sheet_uuid(self.0.sheet_uuid, index)?;
        context.attempted_action = Some(PreviewAction::Create);
        let model = context.services.create_dashboard_row(sheet_uuid, CreateRow { position: self.0.position, columns_count: self.0.columns_count }).await?;
        context.resolved_dashboard_rows.insert(self.0.uuid, model.uuid);
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { return Ok(PreviewAction::Ignored); }
        let sheet_uuid = context.dashboard_sheet_uuid(self.0.sheet_uuid, index)?;
        let model = context.services.create_dashboard_row(sheet_uuid, CreateRow { position: self.0.position, columns_count: self.0.columns_count }).await?;
        context.state.map_dashboard_row(self.0.uuid, model.uuid);
        Ok(PreviewAction::Create)
    }
}
