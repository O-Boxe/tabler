use chrono::Utc;
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use serde_json::Value;
use uuid::Uuid;
use crate::{context::RequestContext, entities::files, error::AppError};
use super::{storage::LocalFileStorage, types::FileResponse};

const MAX_FILE_SIZE: usize = 25 * 1024 * 1024;

#[derive(Clone)]
pub struct FileService { db: DatabaseConnection, storage: LocalFileStorage }
impl FileService {
    pub fn new(db: DatabaseConnection) -> Self { Self { db, storage: LocalFileStorage::from_env() } }
    fn user_id(context: &RequestContext) -> Result<i32, AppError> {
        if context.portal_context.is_some() { return Err(AppError::AccessRestricted); }
        let session = context.user_session.as_ref().ok_or(AppError::AccessRestricted)?;
        i32::try_from(session.user.id).map_err(|_| AppError::AccessRestricted)
    }
    pub fn max_file_size() -> usize { MAX_FILE_SIZE }
    pub async fn upload(&self, filename: String, mime_type: String, bytes: Vec<u8>, context: &RequestContext) -> Result<FileResponse, AppError> {
        let user_id = Self::user_id(context)?;
        if bytes.is_empty() { return Err(AppError::Validation("The uploaded file is empty.".into())); }
        if bytes.len() > MAX_FILE_SIZE { return Err(AppError::Validation("The file exceeds the 25 MiB upload limit.".into())); }
        let filename = filename.chars().filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | '\0')).take(255).collect::<String>();
        let filename = if filename.trim().is_empty() { "file".to_owned() } else { filename };
        let mime_type = mime_type.split(';').next().unwrap_or("application/octet-stream").trim().to_ascii_lowercase();
        let mime_type = if mime_type.is_empty() || !mime_type.contains('/') { "application/octet-stream".to_owned() } else { mime_type };
        let uuid = Uuid::new_v4();
        let storage_key = self.storage.put(uuid, &bytes).await?;
        let now = Utc::now().fixed_offset();
        let inserted = files::ActiveModel { uuid: Set(uuid), user_id: Set(user_id), filename: Set(filename), mime_type: Set(mime_type), size_bytes: Set(i64::try_from(bytes.len()).unwrap_or(i64::MAX)), storage_key: Set(storage_key.clone()), metadata: Set(Value::Object(Default::default())), created_at: Set(now), updated_at: Set(now) }.insert(&self.db).await;
        match inserted {
            Ok(row) => Ok(row.into()),
            Err(error) => { let _ = self.storage.delete(&storage_key).await; Err(AppError::Database(error)) }
        }
    }
    pub async fn get(&self, uuid: Uuid, context: &RequestContext) -> Result<FileResponse, AppError> {
        let user_id = Self::user_id(context)?;
        let row = files::Entity::find_by_id(uuid).filter(files::Column::UserId.eq(user_id)).one(&self.db).await?.ok_or(AppError::RecordRestricted)?;
        Ok(row.into())
    }
    pub async fn read(&self, uuid: Uuid, context: &RequestContext) -> Result<(FileResponse, Vec<u8>), AppError> {
        let user_id = Self::user_id(context)?;
        let row = files::Entity::find_by_id(uuid).filter(files::Column::UserId.eq(user_id)).one(&self.db).await?.ok_or(AppError::RecordRestricted)?;
        let bytes = self.storage.read(&row.storage_key).await?;
        Ok((row.into(), bytes))
    }
    pub async fn delete(&self, uuid: Uuid, context: &RequestContext) -> Result<(), AppError> {
        let user_id = Self::user_id(context)?;
        let row = files::Entity::find_by_id(uuid).filter(files::Column::UserId.eq(user_id)).one(&self.db).await?.ok_or(AppError::RecordRestricted)?;
        self.storage.delete(&row.storage_key).await?;
        files::Entity::delete_by_id(uuid).exec(&self.db).await?;
        Ok(())
    }
}
