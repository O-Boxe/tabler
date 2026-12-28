mod create_custom_table;
mod create_custom_table_field;
mod create_custom_table_record;

pub use create_custom_table::CreateCustomTable;
pub use create_custom_table_field::CreateCustomTableField;
pub use create_custom_table_record::CreateCustomTableRecord;

use crate::modules::dto::ModuleImportOperationDto;

use super::action::ImportAction;

/// Convert the stable JSON DTO enum into the dedicated operation type.
///
/// This is the single transport-to-domain dispatch point. The JSON shape
/// remains tagged with `op` and `data` for backwards compatibility.
pub fn from_dto(operation: &ModuleImportOperationDto) -> Box<dyn ImportAction> {
    match operation {
        ModuleImportOperationDto::CreateCustomTable(data) => {
            Box::new(CreateCustomTable(data.clone()))
        }
        ModuleImportOperationDto::CreateCustomTableField(data) => {
            Box::new(CreateCustomTableField(data.clone()))
        }
        ModuleImportOperationDto::CreateCustomTableRecord(data) => {
            Box::new(CreateCustomTableRecord(data.clone()))
        }
    }
}
