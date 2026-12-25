use serde_json::Value;
use uuid::Uuid;

use crate::error::AppError;

/// Coordinates importing a module into the current workspace.
#[derive(Clone, Default)]
pub struct ModuleImportService;

impl ModuleImportService {
    pub fn new() -> Self {
        Self
    }

    /// Returns the changes that would be applied by importing the module.
    pub async fn preview_import(
        &self,
        module_uuid: Uuid,
        module_definition: &Value,
    ) -> Result<Value, AppError> {
        todo!("Module import preview is not implemented yet")
    }

    /// Imports the module into the current workspace.
    pub async fn execute_import(
        &self,
        module_uuid: Uuid,
        module_definition: &Value,
    ) -> Result<Value, AppError> {
        todo!("Module import execution is not implemented yet")
    }
}
