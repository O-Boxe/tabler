mod create_custom_table;
mod create_custom_table_field;
mod create_custom_table_record;
mod create_role;
mod create_pdf_document;
mod create_pdf_projection_mapping;
mod create_navigation_group;
mod link_custom_table_to_navigation_group;
mod link_dashboard_sheet_to_navigation_group;
mod hide_custom_table;
mod create_portal_access;
mod create_saved_view;

pub use create_custom_table::CreateCustomTable;
pub use create_custom_table_field::CreateCustomTableField;
pub use create_custom_table_record::CreateCustomTableRecord;
pub use create_role::CreateRole;
pub use create_pdf_document::CreatePdfDocument;
pub use create_pdf_projection_mapping::CreatePdfProjectionMapping;
pub use create_navigation_group::CreateNavigationGroup;
pub use link_custom_table_to_navigation_group::LinkCustomTableToNavigationGroup;
pub use link_dashboard_sheet_to_navigation_group::LinkDashboardSheetToNavigationGroup;
pub use hide_custom_table::HideCustomTable;
pub use create_portal_access::CreatePortalAccess;
pub use create_saved_view::CreateSavedView;

pub(super) fn table_matches(
    existing: &crate::custom_tables::dto::CustomTableResponse,
    incoming: &crate::custom_tables::dto::CreateCustomTableRequest,
) -> bool {
    existing.plural_name == incoming.plural_name.trim()
        && existing.singular_name == incoming.singular_name.trim()
        && existing.symbol == incoming.symbol.trim()
}

pub(super) fn field_matches(
    existing: &crate::custom_tables::dto::CustomFieldResponse,
    incoming: &crate::custom_tables::dto::CreateCustomFieldRequest,
) -> bool {
    existing.name == incoming.name.trim()
        && incoming.normalized_name.as_ref().is_none_or(|name| existing.normalized_name == *name)
        && existing.field_type == incoming.field_type.as_str()
        && existing.is_unique == incoming.is_unique.unwrap_or(false)
        && existing.is_required == incoming.is_required.unwrap_or(false)
        && existing.props == incoming.props.clone().unwrap_or_else(|| serde_json::json!({}))
}

pub(crate) fn procedure_error(index: usize, message: &str) -> crate::error::AppError {
    crate::error::AppError::Validation(format!("operation {}: {}", index + 1, message))
}

mod create_dashboard_sheet;
mod create_dashboard_row;
mod create_dashboard_widget;

pub use create_dashboard_sheet::CreateDashboardSheet;
pub use create_dashboard_row::CreateDashboardRow;
pub use create_dashboard_widget::CreateDashboardWidget;
