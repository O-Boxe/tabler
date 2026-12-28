use async_trait::async_trait;

use crate::{error::AppError, modules::dto::ModuleImportOperationDto};

use super::context::PreviewContext;

#[typetag::serde(tag = "op", content = "data")]
#[async_trait]
pub trait ImportAction: Send + Sync {
    fn operation_name(&self) -> &'static str;

    fn to_dto(&self) -> ModuleImportOperationDto;

    async fn preview(
        &self,
        context: &mut PreviewContext<'_>,
        operation_index: usize,
    ) -> Result<(), AppError>;
}
