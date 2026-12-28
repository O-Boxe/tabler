use async_trait::async_trait;

use crate::{
    error::AppError,
    modules::dto::ModuleImportPdfProjectionMappingDto,
};

use super::procedure_error;
use super::super::{
    action::ImportAction,
    context::{ExecuteContext, PreviewContext, TestContext},
    ModuleImportPreview, PreviewAction,
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreatePdfProjectionMapping(pub ModuleImportPdfProjectionMappingDto);

#[typetag::serde(name = "create_pdf_projection_mapping")]
#[async_trait]
impl ImportAction for CreatePdfProjectionMapping {
    fn operation_name(&self) -> &'static str { "create_pdf_projection_mapping" }

    fn planned_action(&self, _preview: &ModuleImportPreview) -> PreviewAction {
        if self.0.ignore { PreviewAction::Ignored } else { PreviewAction::Create }
    }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        if self.0.ignore { return Ok(()); }

        let table_index = context.table_index(
            self.0.table_uuid,
            index,
            "PDF mapping references a table that must be declared first",
        )?;
        if context.table_action(table_index) == PreviewAction::Ignored {
            return Err(procedure_error(index, "PDF mapping references an ignored table"));
        }

        let pdf_index = context.pdf_index(self.0.pdf_uuid, index)?;
        if context.preview.pdfs[pdf_index].action == PreviewAction::Ignored {
            return Err(procedure_error(index, "PDF mapping references an ignored PDF document"));
        }

        if !self.0.mapping.is_object() {
            return Err(procedure_error(index, "PDF mapping must be a JSON object"));
        }
        Ok(())
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore {
            context.attempted_action = Some(PreviewAction::Ignored);
            return Ok(PreviewAction::Ignored);
        }

        context.attempted_action = Some(PreviewAction::Create);
        let table_uuid = context.table_uuid(self.0.table_uuid, index)?;
        let pdf_uuid = context.pdf_uuid(self.0.pdf_uuid, index)?;
        context.services.create_pdf_projection_mapping(
            table_uuid,
            pdf_uuid,
            self.0.mapping.clone(),
        ).await?;
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { return Ok(PreviewAction::Ignored); }

        let table_uuid = context.table_uuid(self.0.table_uuid, index)?;
        let pdf_uuid = context.pdf_uuid(self.0.pdf_uuid, index)?;
        let created = context.services.create_pdf_projection_mapping(
            table_uuid,
            pdf_uuid,
            self.0.mapping.clone(),
        ).await?;
        context.state.map_pdf_projection_mapping(self.0.uuid, created.uuid);
        Ok(PreviewAction::Create)
    }
}
