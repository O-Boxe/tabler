use async_trait::async_trait;
use crate::{
    error::AppError,
    modules::{dto::ModuleImportNavigationTableLinkDto, import::{action::ImportAction, actions::procedure_error, context::{ExecuteContext, PreviewContext, TestContext}, ModuleImportPreview, PreviewAction}},
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LinkCustomTableToNavigationGroup(pub ModuleImportNavigationTableLinkDto);

#[typetag::serde(name = "link_custom_table_to_navigation_group")]
#[async_trait]
impl ImportAction for LinkCustomTableToNavigationGroup {
    fn operation_name(&self) -> &'static str { "link_custom_table_to_navigation_group" }
    fn planned_action(&self, _preview: &ModuleImportPreview) -> PreviewAction { if self.0.ignore { PreviewAction::Ignored } else { PreviewAction::Create } }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        if self.0.ignore { return Ok(()); }
        context.table_index(self.0.table_uuid, index, "table link references a table that must be declared first")?;
        if !context.navigation_group_indexes.contains_key(&self.0.group_uuid) {
            return Err(procedure_error(index, "table link references a navigation group that must be declared first"));
        }
        Ok(())
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { context.attempted_action = Some(PreviewAction::Ignored); return Ok(PreviewAction::Ignored); }
        let table_uuid = context.table_uuid(self.0.table_uuid, index)?;
        let group_uuid = context.navigation_group_uuid(self.0.group_uuid, index)?;
        context.attempted_action = Some(PreviewAction::Create);
        context.services.link_navigation_table(table_uuid, group_uuid, self.0.position).await?;
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { return Ok(PreviewAction::Ignored); }
        let table_uuid = context.table_uuid(self.0.table_uuid, index)?;
        let group_uuid = context.navigation_group_uuid(self.0.group_uuid, index)?;
        let link = context.services.link_navigation_table(table_uuid, group_uuid, self.0.position).await?;
        context.state.map_navigation_asset("navigation_group_custom_table", self.0.uuid, link.uuid);
        Ok(PreviewAction::Create)
    }
}
