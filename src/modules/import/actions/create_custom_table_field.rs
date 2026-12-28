use uuid::Uuid;

use crate::modules::dto::ModuleImportFieldDto;

use super::super::action::ImportAction;

#[derive(Clone, Debug)]
pub struct CreateCustomTableField(pub ModuleImportFieldDto);

impl ImportAction for CreateCustomTableField {
    fn operation_name(&self) -> &'static str {
        "create_custom_table_field"
    }

    fn source_table_uuid(&self) -> Uuid {
        self.0.table_uuid
    }

    fn source_uuid(&self) -> Option<Uuid> {
        Some(self.0.uuid)
    }

    fn is_ignored(&self) -> bool {
        self.0.ignore
    }
}
