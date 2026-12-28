use uuid::Uuid;

/// Common contract implemented by every module-import operation.
///
/// Operation-specific data and behavior live in the corresponding action
/// type. The shared metadata is used by the import pipeline for ordering,
/// diagnostics and context lookups.
pub trait ImportAction: Send + Sync {
    fn operation_name(&self) -> &'static str;
    fn source_table_uuid(&self) -> Uuid;
    fn source_uuid(&self) -> Option<Uuid>;
    fn is_ignored(&self) -> bool;
}
