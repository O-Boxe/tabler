use async_trait::async_trait;

use crate::{
    error::AppError,
    modules::dto::ModuleImportPdfDto,
};

use super::procedure_error;
use super::super::{
    action::ImportAction,
    context::{ExecuteContext, PreviewContext, TestContext},
    ModuleImportPreview, PdfImportPreview, PreviewAction,
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreatePdfDocument(pub ModuleImportPdfDto);

#[typetag::serde(name = "create_pdf_document")]
#[async_trait]
impl ImportAction for CreatePdfDocument {
    fn operation_name(&self) -> &'static str { "create_pdf_document" }

    fn planned_action(&self, preview: &ModuleImportPreview) -> PreviewAction {
        preview.pdfs.iter()
            .find(|pdf| pdf.original_pdf_uuid == self.0.uuid)
            .map(|pdf| pdf.action)
            .unwrap_or(PreviewAction::Ignored)
    }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        let data = &self.0;
        if context.pdf_indexes.contains_key(&data.uuid) {
            return Err(procedure_error(index, "PDF document is declared more than once"));
        }
        if data.name.trim().is_empty() {
            return Err(procedure_error(index, "PDF document name is required"));
        }
        let action = if data.ignore { PreviewAction::Ignored } else { PreviewAction::Create };
        let pdf_index = context.preview.pdfs.len();
        context.pdf_indexes.insert(data.uuid, pdf_index);
        context.preview.pdfs.push(PdfImportPreview {
            original_pdf_uuid: data.uuid,
            name: data.name.clone(),
            action,
        });
        Ok(())
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore {
            context.attempted_action = Some(PreviewAction::Ignored);
            return Ok(PreviewAction::Ignored);
        }
        context.attempted_action = Some(PreviewAction::Create);
        let pdf = context.services.create_pdf_document(self.0.name.clone(), self.0.content.clone()).await?;
        context.resolved_pdfs.insert(self.0.uuid, pdf.uuid);
        let _ = index;
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { return Ok(PreviewAction::Ignored); }
        let pdf = context.services.create_pdf_document(self.0.name.clone(), self.0.content.clone()).await?;
        context.state.map_pdf(self.0.uuid, pdf.uuid);
        let _ = index;
        Ok(PreviewAction::Create)
    }
}
