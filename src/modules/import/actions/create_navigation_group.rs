use async_trait::async_trait;
use crate::{
    error::AppError,
    modules::{dto::ModuleImportNavigationGroupDto, import::{action::ImportAction, actions::procedure_error, context::{ExecuteContext, PreviewContext, TestContext}, ModuleImportPreview, PreviewAction}},
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreateNavigationGroup(pub ModuleImportNavigationGroupDto);

#[typetag::serde(name = "create_navigation_group")]
#[async_trait]
impl ImportAction for CreateNavigationGroup {
    fn operation_name(&self) -> &'static str { "create_navigation_group" }
    fn planned_action(&self, _preview: &ModuleImportPreview) -> PreviewAction { if self.0.ignore { PreviewAction::Ignored } else { PreviewAction::Create } }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        if context.navigation_group_indexes.contains_key(&self.0.uuid) {
            return Err(procedure_error(index, "navigation group is declared more than once"));
        }
        if self.0.name.trim().is_empty() {
            return Err(procedure_error(index, "navigation group name is required"));
        }
        let group_index = context.navigation_group_indexes.len();
        context.navigation_group_indexes.insert(self.0.uuid, group_index);
        Ok(())
    }

    async fn test(&self, context: &mut TestContext<'_>, _index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { context.attempted_action = Some(PreviewAction::Ignored); return Ok(PreviewAction::Ignored); }
        context.attempted_action = Some(PreviewAction::Create);
        let group = context.services.create_navigation_group(self.0.name.clone(), self.0.position).await?;
        context.resolved_navigation_groups.insert(self.0.uuid, group.uuid);
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, _index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { return Ok(PreviewAction::Ignored); }
        let group = context.services.create_navigation_group(self.0.name.clone(), self.0.position).await?;
        context.state.map_navigation_group(self.0.uuid, group.uuid);
        context.state.map_navigation_asset("navigation_group", self.0.uuid, group.uuid);
        Ok(PreviewAction::Create)
    }
}
