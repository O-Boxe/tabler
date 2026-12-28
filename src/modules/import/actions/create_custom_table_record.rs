use uuid::Uuid;

use crate::modules::dto::ModuleImportRecordDto;

use super::super::action::ImportAction;

#[derive(Clone, Debug)]
pub struct CreateCustomTableRecord(pub ModuleImportRecordDto);

impl ImportAction for CreateCustomTableRecord {
    fn operation_name(&self) -> &'static str {
        "create_custom_table_record"
    }

    fn source_table_uuid(&self) -> Uuid {
        self.0.table_uuid
    }

    fn source_uuid(&self) -> Option<Uuid> {
        None
    }

    fn is_ignored(&self) -> bool {
        self.0.ignore
    }
}
