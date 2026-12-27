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
