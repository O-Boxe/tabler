use axum::{body::Body, extract::{Extension, Multipart, Path, State}, http::{header, HeaderValue, StatusCode}, response::Response, Json};
use uuid::Uuid;
use crate::{context::RequestContext, error::AppError, state::AppState};
use super::{service::FileService, types::FileResponse};

pub async fn upload_file(State(state): State<AppState>, Extension(context): Extension<RequestContext>, mut multipart: Multipart) -> Result<(StatusCode, Json<FileResponse>), AppError> {
    let mut uploaded = None;
    while let Some(field) = multipart.next_field().await.map_err(|e| AppError::Validation(format!("Invalid multipart upload: {e}")))? {
        if field.name() != Some("file") { continue; }
        if uploaded.is_some() { return Err(AppError::Validation("Only one file can be uploaded per request.".into())); }
        let filename = field.file_name().unwrap_or("file").to_owned();
        let mime_type = field.content_type().unwrap_or("application/octet-stream").to_owned();
        let mut bytes = Vec::new();
        let mut field = field;
        while let Some(chunk) = field.chunk().await.map_err(|e| AppError::Validation(format!("Could not read uploaded file: {e}")))? {
            if bytes.len().saturating_add(chunk.len()) > FileService::max_file_size() {
                return Err(AppError::Validation("The file exceeds the 25 MiB upload limit.".into()));
            }
            bytes.extend_from_slice(&chunk);
        }
        uploaded = Some((filename, mime_type, bytes));
    }
    let (filename, mime_type, bytes) = uploaded.ok_or_else(|| AppError::Validation("A multipart field named 'file' is required.".into()))?;
    let file = state.file_service.upload(filename, mime_type, bytes, &context).await?;
    Ok((StatusCode::CREATED, Json(file)))
}
pub async fn get_file(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>) -> Result<Json<FileResponse>, AppError> {
    Ok(Json(state.file_service.get(uuid, &context).await?))
}
pub async fn download_file(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>) -> Result<Response, AppError> {
    let (file, bytes) = state.file_service.read(uuid, &context).await?;
    let filename = file.filename.replace('"', "").replace('\\', "");
    let encoded = file.filename.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let disposition = format!("attachment; filename=\"{filename}\"; filename*=UTF-8''{encoded}");
    let mut response = Response::new(Body::from(bytes));
    *response.status_mut() = StatusCode::OK;
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_str(&file.mime_type).unwrap_or(HeaderValue::from_static("application/octet-stream")));
    response.headers_mut().insert(header::CONTENT_DISPOSITION, HeaderValue::from_str(&disposition).unwrap_or(HeaderValue::from_static("attachment")));
    response.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    Ok(response)
}
pub async fn delete_file(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Path(uuid): Path<Uuid>) -> Result<StatusCode, AppError> {
    state.file_service.delete(uuid, &context).await?;
    Ok(StatusCode::NO_CONTENT)
}
