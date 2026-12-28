use async_trait::async_trait;
use crate::{
    error::AppError,
    modules::{dto::ModuleImportHideTableDto, import::{action::ImportAction, context::{ExecuteContext, PreviewContext, TestContext}, ModuleImportPreview, PreviewAction}},
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HideCustomTable(pub ModuleImportHideTableDto);

#[typetag::serde(name = "hide_custom_table")]
#[async_trait]
impl ImportAction for HideCustomTable {
    fn operation_name(&self) -> &'static str { "hide_custom_table" }
    fn planned_action(&self, _preview: &ModuleImportPreview) -> PreviewAction { if self.0.ignore { PreviewAction::Ignored } else { PreviewAction::Create } }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        if !self.0.ignore {
            context.table_index(self.0.table_uuid, index, "hidden table must be declared before it can be hidden")?;
        }
        Ok(())
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { context.attempted_action = Some(PreviewAction::Ignored); return Ok(PreviewAction::Ignored); }
        let table_uuid = context.table_uuid(self.0.table_uuid, index)?;
        context.attempted_action = Some(PreviewAction::Create);
        context.services.hide_navigation_table(table_uuid).await?;
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { return Ok(PreviewAction::Ignored); }
        let table_uuid = context.table_uuid(self.0.table_uuid, index)?;
        context.services.hide_navigation_table(table_uuid).await?;
        context.state.map_navigation_asset("hidden_custom_table", self.0.table_uuid, table_uuid);
        Ok(PreviewAction::Create)
    }
}
