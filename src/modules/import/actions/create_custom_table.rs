use uuid::Uuid;

use crate::modules::dto::ModuleImportTableDto;

use super::super::action::ImportAction;

#[derive(Clone, Debug)]
pub struct CreateCustomTable(pub ModuleImportTableDto);

impl ImportAction for CreateCustomTable {
    fn operation_name(&self) -> &'static str {
        "create_custom_table"
    }

    fn source_table_uuid(&self) -> Uuid {
        self.0.uuid
    }

    fn source_uuid(&self) -> Option<Uuid> {
        Some(self.0.uuid)
    }

    fn is_ignored(&self) -> bool {
        self.0.ignore
    }
}
