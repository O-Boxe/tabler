use std::collections::HashMap;

use uuid::Uuid;

use super::PreviewAction;

/// State shared by every operation during one module import.
///
/// The context deliberately owns mappings instead of letting individual
/// operations maintain their own copies. A mapping registered by one action
/// is therefore immediately available to all following actions.
#[derive(Debug, Default)]
pub struct ImportContext {
    table_mappings: HashMap<Uuid, Uuid>,
    field_mappings: HashMap<Uuid, Uuid>,
}

impl ImportContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn table_uuid(&self, source_uuid: Uuid) -> Option<Uuid> {
        self.table_mappings.get(&source_uuid).copied()
    }

    pub fn field_uuid(&self, source_uuid: Uuid) -> Option<Uuid> {
        self.field_mappings.get(&source_uuid).copied()
    }

    pub fn map_table(&mut self, source_uuid: Uuid, target_uuid: Uuid) {
        self.table_mappings.insert(source_uuid, target_uuid);
    }

    pub fn map_field(&mut self, source_uuid: Uuid, target_uuid: Uuid) {
        self.field_mappings.insert(source_uuid, target_uuid);
    }

    pub fn table_mappings(&self) -> &HashMap<Uuid, Uuid> {
        &self.table_mappings
    }

    pub fn field_mappings(&self) -> &HashMap<Uuid, Uuid> {
        &self.field_mappings
    }

    pub fn into_mappings(self) -> (Vec<(Uuid, Uuid)>, Vec<(Uuid, Uuid)>) {
        (
            self.table_mappings.into_iter().collect(),
            self.field_mappings.into_iter().collect(),
        )
    }
}

/// Common information exposed by every operation while it is being planned.
#[derive(Clone, Copy, Debug)]
pub struct PlannedAction {
    pub action: PreviewAction,
    pub source_table_uuid: Uuid,
    pub source_uuid: Option<Uuid>,
}
