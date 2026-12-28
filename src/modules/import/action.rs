use async_trait::async_trait;

use crate::{error::AppError, modules::dto::ModuleImportOperationDto};

use super::{
    context::{ExecuteContext, PreviewContext, TestContext},
    ModuleImportPreview,
    PreviewAction,
};

#[typetag::serde(tag = "op", content = "data")]
#[async_trait]
pub trait ImportAction: Send + Sync {
    fn operation_name(&self) -> &'static str;

    fn to_dto(&self) -> ModuleImportOperationDto;

    fn planned_action(&self, preview: &ModuleImportPreview) -> PreviewAction;

    async fn preview(
        &self,
        context: &mut PreviewContext<'_>,
        operation_index: usize,
    ) -> Result<(), AppError>;

    async fn execute(
        &self,
        context: &mut ExecuteContext<'_>,
        operation_index: usize,
    ) -> Result<PreviewAction, AppError>;

    async fn test(
        &self,
        context: &mut TestContext<'_>,
        operation_index: usize,
    ) -> Result<PreviewAction, AppError>;
}
