use axum::{extract::State, http::{header, StatusCode}, response::{IntoResponse, Response}, Json};

use crate::{error::AppError, pdf::dto::PdfDocumentRequest, state::AppState};

pub async fn preview_pdf_document(
    State(state): State<AppState>,
    Json(payload): Json<PdfDocumentRequest>,
) -> Result<Response, AppError> {
    let html = state.pdf_service.render_html(&payload.document, payload.css.as_deref())?;
    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        html,
    ).into_response())
}

pub async fn render_pdf_document(
    State(state): State<AppState>,
    Json(payload): Json<PdfDocumentRequest>,
) -> Result<Response, AppError> {
    let html = state.pdf_service.render_html(&payload.document, None)?;
    let pdf = state.pdf_service.render_pdf(html).await?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/pdf"),
            (header::CONTENT_DISPOSITION, "inline; filename=document.pdf"),
        ],
        pdf,
    ).into_response())
}

use axum::extract::Path;
use uuid::Uuid;
use crate::pdf::document_dto::SavePdfDocumentRequest;

pub async fn list_pdf_documents(
    State(state): State<AppState>,
) -> Result<Json<Vec<crate::entities::pdf_documents::Model>>, AppError> {
    Ok(Json(state.pdf_document_service.list().await?))
}

pub async fn get_pdf_document(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<crate::entities::pdf_documents::Model>, AppError> {
    Ok(Json(state.pdf_document_service.get(uuid).await?))
}

pub async fn create_pdf_document(
    State(state): State<AppState>,
    Json(payload): Json<SavePdfDocumentRequest>,
) -> Result<Json<crate::entities::pdf_documents::Model>, AppError> {
    Ok(Json(state.pdf_document_service.create(payload.name, payload.content).await?))
}

pub async fn update_pdf_document(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<SavePdfDocumentRequest>,
) -> Result<Json<crate::entities::pdf_documents::Model>, AppError> {
    Ok(Json(state.pdf_document_service.update(uuid, payload.name, payload.content).await?))
}

pub async fn delete_pdf_document(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
) -> Result<(), AppError> {
    state.pdf_document_service.delete(uuid).await
}
