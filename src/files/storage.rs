use std::path::PathBuf;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::error::AppError;

#[derive(Clone)]
pub struct LocalFileStorage { root: PathBuf }

impl LocalFileStorage {
    pub fn from_env() -> Self {
        Self { root: std::env::var("TABLER_FILE_STORAGE_DIR").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("./storage/files")) }
    }
    fn path(&self, key: &str) -> Result<PathBuf, AppError> {
        if key.is_empty() || key.contains('/') || key.contains('\\') || key == "." || key == ".." {
            return Err(AppError::Validation("Invalid storage key.".into()));
        }
        Ok(self.root.join(key))
    }
    pub async fn put(&self, uuid: Uuid, bytes: &[u8]) -> Result<String, AppError> {
        let key = uuid.to_string();
        let path = self.path(&key)?;
        tokio::fs::create_dir_all(&self.root).await.map_err(|e| AppError::Integration(format!("Could not create file storage directory: {e}")))?;
        let mut file = tokio::fs::File::create(path).await.map_err(|e| AppError::Integration(format!("Could not create stored file: {e}")))?;
        file.write_all(bytes).await.map_err(|e| AppError::Integration(format!("Could not write stored file: {e}")))?;
        file.flush().await.map_err(|e| AppError::Integration(format!("Could not flush stored file: {e}")))?;
        Ok(key)
    }
    pub async fn read(&self, key: &str) -> Result<Vec<u8>, AppError> {
        tokio::fs::read(self.path(key)?).await.map_err(|e| AppError::Integration(format!("Could not read stored file: {e}")))
    }
    pub async fn delete(&self, key: &str) -> Result<(), AppError> {
        match tokio::fs::remove_file(self.path(key)?).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(AppError::Integration(format!("Could not delete stored file: {e}"))),
        }
    }
}
