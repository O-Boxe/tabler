use std::collections::HashMap;

use async_trait::async_trait;
use sea_orm::DatabaseTransaction;
use serde_json::Value;
use uuid::Uuid;

use crate::{
    custom_tables::{
        dto::{CustomFieldResponse, CustomTableResponse, CreateCustomFieldRequest, CreateCustomTableRequest, UpdateCustomTableRequest},
        records::{CustomTableRecordResponse, CustomTableRecordService},
        repository::CustomTableRepository,
        service::CustomTableService,
        saved_views::CustomTableSavedViewService,
    },
    error::AppError,
    modules::import_repository::ModuleImportRepository,
    roles::{dto::{CreateRoleRequest, RoleResponse}, repository::SeaOrmRoleRepository, service::RoleService},
    pdf::{document_service::PdfDocumentService, projection_mapping_service::PdfProjectionMappingService},
    navigation::service::NavigationService,
    portal_access::{dto::{PortalAccessResponse, SavePortalAccessRequest}, repository::SeaOrmPortalAccessRepository, service::PortalAccessService},
    dashboard::{CreateSheet, CreateRow, WidgetPayload, WidgetDetails, services::{sheet::DashboardSheetService, row::DashboardRowService, widget::DashboardWidgetService}},
};

use super::{ModuleImportPreview, PreviewAction};
use crate::modules::dto::ModuleImportFieldDto;

#[async_trait]
pub trait PreviewServices: Send + Sync {
    async fn find_table_mapping(&self, import_uuid: Uuid, source_uuid: Uuid) -> Result<Option<Uuid>, AppError>;
    async fn find_field_mapping(&self, import_uuid: Uuid, source_uuid: Uuid) -> Result<Option<Uuid>, AppError>;
    async fn find_table(&self, uuid: Uuid) -> Result<Option<CustomTableResponse>, AppError>;
    async fn find_field(&self, uuid: Uuid) -> Result<Option<CustomFieldResponse>, AppError>;
    async fn find_record(&self, table_uuid: Uuid, record_id: &str) -> Result<Option<CustomTableRecordResponse>, AppError>;
}

pub struct PreviewServicesAdapter<'a, I, R> {
    pub import_repository: &'a I,
    pub table_service: &'a CustomTableService<R>,
    pub record_service: &'a CustomTableRecordService<R>,
}

#[async_trait]
impl<I, R> PreviewServices for PreviewServicesAdapter<'_, I, R>
where
    I: ModuleImportRepository + Clone + Send + Sync,
    R: CustomTableRepository + Clone + Send + Sync,
{
    async fn find_table_mapping(&self, import_uuid: Uuid, source_uuid: Uuid) -> Result<Option<Uuid>, AppError> {
        self.import_repository.find_table_mapping(import_uuid, source_uuid).await.map_err(AppError::from)
    }

    async fn find_field_mapping(&self, import_uuid: Uuid, source_uuid: Uuid) -> Result<Option<Uuid>, AppError> {
        self.import_repository.find_field_mapping(import_uuid, source_uuid).await.map_err(AppError::from)
    }

    async fn find_table(&self, uuid: Uuid) -> Result<Option<CustomTableResponse>, AppError> {
        self.table_service.find_table_with_fields(uuid).await
    }

    async fn find_field(&self, uuid: Uuid) -> Result<Option<CustomFieldResponse>, AppError> {
        self.table_service.find_field(uuid).await
    }

    async fn find_record(&self, table_uuid: Uuid, record_id: &str) -> Result<Option<CustomTableRecordResponse>, AppError> {
        self.record_service.find_record(table_uuid, record_id).await
    }
}

/// State shared by every operation during one module import.
#[derive(Debug, Default)]
pub struct ImportContext {
    table_mappings: HashMap<Uuid, Uuid>,
    field_mappings: HashMap<Uuid, Uuid>,
    pdf_mappings: HashMap<Uuid, Uuid>,
    role_mappings: HashMap<Uuid, Uuid>,
    pdf_projection_mapping_mappings: HashMap<Uuid, Uuid>,
    navigation_groups: HashMap<Uuid, Uuid>,
    navigation_assets: HashMap<(String, Uuid), Uuid>,
    portal_access_mappings: HashMap<Uuid, Uuid>,
    dashboard_sheets: HashMap<Uuid, Uuid>,
    dashboard_rows: HashMap<Uuid, Uuid>,
    dashboard_widgets: HashMap<Uuid, Uuid>,
}

impl ImportContext {
    pub fn new() -> Self { Self::default() }
    pub fn table_uuid(&self, source_uuid: Uuid) -> Option<Uuid> { self.table_mappings.get(&source_uuid).copied() }
    pub fn field_uuid(&self, source_uuid: Uuid) -> Option<Uuid> { self.field_mappings.get(&source_uuid).copied() }
    pub fn map_table(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.table_mappings.insert(source_uuid, target_uuid); }
    pub fn map_field(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.field_mappings.insert(source_uuid, target_uuid); }
    pub fn pdf_uuid(&self, source_uuid: Uuid) -> Option<Uuid> { self.pdf_mappings.get(&source_uuid).copied() }
    pub fn map_pdf(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.pdf_mappings.insert(source_uuid, target_uuid); }
    pub fn map_role(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.role_mappings.insert(source_uuid, target_uuid); }
    pub fn map_pdf_projection_mapping(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.pdf_projection_mapping_mappings.insert(source_uuid, target_uuid); }
    pub fn navigation_group_uuid(&self, source_uuid: Uuid) -> Option<Uuid> { self.navigation_groups.get(&source_uuid).copied() }
    pub fn map_navigation_group(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.navigation_groups.insert(source_uuid, target_uuid); }
    pub fn map_navigation_asset(&mut self, kind: &str, source_uuid: Uuid, target_uuid: Uuid) { self.navigation_assets.insert((kind.to_owned(), source_uuid), target_uuid); }
    pub fn map_portal_access(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.portal_access_mappings.insert(source_uuid, target_uuid); }
    pub fn dashboard_sheet_uuid(&self, source_uuid: Uuid) -> Option<Uuid> { self.dashboard_sheets.get(&source_uuid).copied() }
    pub fn dashboard_row_uuid(&self, source_uuid: Uuid) -> Option<Uuid> { self.dashboard_rows.get(&source_uuid).copied() }
    pub fn map_dashboard_sheet(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.dashboard_sheets.insert(source_uuid, target_uuid); self.map_navigation_asset("dashboard_sheet", source_uuid, target_uuid); }
    pub fn map_dashboard_row(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.dashboard_rows.insert(source_uuid, target_uuid); self.map_navigation_asset("dashboard_row", source_uuid, target_uuid); }
    pub fn map_dashboard_widget(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.dashboard_widgets.insert(source_uuid, target_uuid); self.map_navigation_asset("dashboard_widget", source_uuid, target_uuid); }
    pub fn table_mappings(&self) -> &HashMap<Uuid, Uuid> { &self.table_mappings }
    pub fn field_mappings(&self) -> &HashMap<Uuid, Uuid> { &self.field_mappings }
    pub fn into_mappings(self) -> ImportMappings {
        ImportMappings {
            tables: self.table_mappings.into_iter().collect(),
            fields: self.field_mappings.into_iter().collect(),
            roles: self.role_mappings.into_iter().collect(),
            pdfs: self.pdf_mappings.into_iter().collect(),
            pdf_projection_mappings: self.pdf_projection_mapping_mappings.into_iter().collect(),
            navigation_groups: self.navigation_groups.into_iter().collect(),
            navigation_assets: self.navigation_assets.into_iter().map(|((kind, source), target)| (kind, source, target)).collect(),
            portal_accesses: self.portal_access_mappings.into_iter().collect(),
        }
    }
}

/// Operation-scoped view of shared state. It is non-generic so actions are object-safe.
pub struct PreviewContext<'a> {
    pub services: &'a dyn PreviewServices,
    pub latest_import_uuid: Option<Uuid>,
    pub preview: &'a mut ModuleImportPreview,
    pub table_indexes: HashMap<Uuid, usize>,
    pub pdf_indexes: HashMap<Uuid, usize>,
    pub navigation_group_indexes: HashMap<Uuid, usize>,
    pub dashboard_sheet_indexes: HashMap<Uuid, usize>,
    pub dashboard_row_indexes: HashMap<Uuid, usize>,
    pub dashboard_widget_indexes: HashMap<Uuid, usize>,
    pub state: ImportContext,
}

impl PreviewContext<'_> {
    pub fn table_index(&self, source_table_uuid: Uuid, index: usize, message: &str) -> Result<usize, AppError> {
        self.table_indexes.get(&source_table_uuid).copied()
            .ok_or_else(|| super::actions::procedure_error(index, message))
    }

    pub fn table_action(&self, table_index: usize) -> PreviewAction {
        self.preview.tables[table_index].action
    }

    pub fn pdf_index(&self, source_pdf_uuid: Uuid, index: usize) -> Result<usize, AppError> {
        self.pdf_indexes.get(&source_pdf_uuid).copied()
            .ok_or_else(|| super::actions::procedure_error(index, "mapping references a PDF that must be declared first"))
    }
}


#[async_trait]
pub trait ImportTransactionServices: Send + Sync {
    async fn create_table(&self, payload: CreateCustomTableRequest) -> Result<CustomTableResponse, AppError>;
    async fn update_table(&self, uuid: Uuid, payload: UpdateCustomTableRequest) -> Result<CustomTableResponse, AppError>;
    async fn create_field(&self, table_uuid: Uuid, payload: CreateCustomFieldRequest) -> Result<CustomFieldResponse, AppError>;
    async fn update_field(&self, field: &ModuleImportFieldDto) -> Result<CustomFieldResponse, AppError>;
    async fn get_table(&self, uuid: Uuid) -> Result<CustomTableResponse, AppError>;
    async fn find_field(&self, uuid: Uuid) -> Result<Option<CustomFieldResponse>, AppError>;
    async fn find_record(&self, table_uuid: Uuid, record_id: &str) -> Result<Option<CustomTableRecordResponse>, AppError>;
    async fn create_record(&self, table_uuid: Uuid, values: Value) -> Result<CustomTableRecordResponse, AppError>;
    async fn update_record(&self, table_uuid: Uuid, record_id: String, values: Value) -> Result<CustomTableRecordResponse, AppError>;
    async fn create_role(&self, payload: CreateRoleRequest) -> Result<RoleResponse, AppError>;
    async fn create_pdf_document(&self, name: String, content: Value) -> Result<crate::entities::pdf_documents::Model, AppError>;
    async fn create_pdf_projection_mapping(&self, table_uuid: Uuid, pdf_uuid: Uuid, mapping: Value) -> Result<crate::entities::pdf_projection_mappings::Model, AppError>;
    async fn create_navigation_group(&self, name: String, position: i32) -> Result<crate::navigation::dto::NavigationGroupResponse, AppError>;
    async fn link_navigation_table(&self, table_uuid: Uuid, group_uuid: Uuid, position: i32) -> Result<crate::navigation::dto::NavigationGroupCustomTableResponse, AppError>;
    async fn link_navigation_sheet(&self, sheet_uuid: Uuid, group_uuid: Uuid, position: i32) -> Result<crate::navigation::dto::NavigationGroupDashboardSheetResponse, AppError>;
    async fn hide_navigation_table(&self, table_uuid: Uuid) -> Result<(), AppError>;
    async fn create_portal_access(&self, payload: SavePortalAccessRequest) -> Result<PortalAccessResponse, AppError>;
    async fn create_saved_view(&self, table_uuid: Uuid, view_type: String, name: String, config: Value) -> Result<crate::entities::custom_table_saved_views::Model, AppError>;
    async fn create_dashboard_sheet(&self, payload: CreateSheet) -> Result<crate::entities::dashboard_sheets::Model, AppError>;
    async fn create_dashboard_row(&self, sheet_uuid: Uuid, payload: CreateRow) -> Result<crate::entities::dashboard_rows::Model, AppError>;
    async fn create_dashboard_widget(&self, row_uuid: Uuid, payload: WidgetPayload) -> Result<WidgetDetails, AppError>;
}

pub struct ImportTransactionServicesAdapter<'a, R> {
    pub table_service: &'a CustomTableService<R>,
    pub record_service: &'a CustomTableRecordService<R>,
    pub role_service: &'a RoleService<SeaOrmRoleRepository>,
    pub pdf_document_service: &'a PdfDocumentService,
    pub pdf_projection_mapping_service: &'a PdfProjectionMappingService,
    pub navigation_service: &'a NavigationService,
    pub portal_access_service: &'a PortalAccessService<SeaOrmPortalAccessRepository>,
    pub dashboard_sheet_service: &'a DashboardSheetService,
    pub dashboard_row_service: &'a DashboardRowService,
    pub dashboard_widget_service: &'a DashboardWidgetService,
    pub saved_view_service: &'a CustomTableSavedViewService<R>,
    pub transaction: &'a DatabaseTransaction,
}

#[async_trait]
impl<R> ImportTransactionServices for ImportTransactionServicesAdapter<'_, R>
where
    R: CustomTableRepository + Clone + Send + Sync,
{
    async fn create_table(&self, payload: CreateCustomTableRequest) -> Result<CustomTableResponse, AppError> {
        self.table_service.create_table_in_transaction(payload, self.transaction).await
    }

    async fn update_table(&self, uuid: Uuid, payload: UpdateCustomTableRequest) -> Result<CustomTableResponse, AppError> {
        self.table_service.update_table_with_transaction(uuid, payload, Some(self.transaction)).await
    }

    async fn create_field(&self, table_uuid: Uuid, payload: CreateCustomFieldRequest) -> Result<CustomFieldResponse, AppError> {
        self.table_service.create_field_in_transaction(table_uuid, payload, self.transaction).await
    }

    async fn update_field(&self, field: &ModuleImportFieldDto) -> Result<CustomFieldResponse, AppError> {
        self.table_service.update_field_with_transaction(
            field.uuid,
            Some(field.field.name.clone()),
            Some(field.field.field_type.clone()),
            Some(field.field.is_unique.unwrap_or(false)),
            Some(field.field.is_required.unwrap_or(false)),
            Some(field.field.props.clone().unwrap_or_else(|| serde_json::json!({}))),
            Some(self.transaction),
        ).await
    }

    async fn get_table(&self, uuid: Uuid) -> Result<CustomTableResponse, AppError> {
        self.table_service.get_table_with_fields_in_transaction(uuid, self.transaction).await
    }

    async fn find_field(&self, uuid: Uuid) -> Result<Option<CustomFieldResponse>, AppError> {
        self.table_service.find_field(uuid).await
    }

    async fn find_record(&self, table_uuid: Uuid, record_id: &str) -> Result<Option<CustomTableRecordResponse>, AppError> {
        self.record_service.find_record_in_transaction(table_uuid, record_id, self.transaction).await
    }

    async fn create_record(&self, table_uuid: Uuid, values: Value) -> Result<CustomTableRecordResponse, AppError> {
        self.record_service.create_record_in_transaction(table_uuid, values, self.transaction).await
    }

    async fn update_record(&self, table_uuid: Uuid, record_id: String, values: Value) -> Result<CustomTableRecordResponse, AppError> {
        self.record_service.update_record_in_transaction(table_uuid, record_id, values, self.transaction).await
    }

    async fn create_role(&self, payload: CreateRoleRequest) -> Result<RoleResponse, AppError> {
        self.role_service.create_role_in_transaction(self.transaction, payload).await
    }

    async fn create_pdf_document(&self, name: String, content: Value) -> Result<crate::entities::pdf_documents::Model, AppError> {
        self.pdf_document_service.create_in_transaction(name, content, self.transaction).await
    }

    async fn create_pdf_projection_mapping(&self, table_uuid: Uuid, pdf_uuid: Uuid, mapping: Value) -> Result<crate::entities::pdf_projection_mappings::Model, AppError> {
        self.pdf_projection_mapping_service.create_in_transaction(table_uuid, pdf_uuid, mapping, self.transaction).await
    }

    async fn create_navigation_group(&self, name: String, position: i32) -> Result<crate::navigation::dto::NavigationGroupResponse, AppError> {
        self.navigation_service.create_group_in_transaction(crate::navigation::dto::CreateNavigationGroupRequest { name, position }, self.transaction).await
    }
    async fn link_navigation_table(&self, table_uuid: Uuid, group_uuid: Uuid, position: i32) -> Result<crate::navigation::dto::NavigationGroupCustomTableResponse, AppError> {
        self.navigation_service.link_table_in_transaction(table_uuid, group_uuid, position, self.transaction).await
    }
    async fn link_navigation_sheet(&self, sheet_uuid: Uuid, group_uuid: Uuid, position: i32) -> Result<crate::navigation::dto::NavigationGroupDashboardSheetResponse, AppError> {
        self.navigation_service.link_sheet_in_transaction(sheet_uuid, group_uuid, position, self.transaction).await
    }
    async fn hide_navigation_table(&self, table_uuid: Uuid) -> Result<(), AppError> {
        self.navigation_service.hide_table_in_transaction(table_uuid, self.transaction).await
    }

    async fn create_portal_access(&self, payload: SavePortalAccessRequest) -> Result<PortalAccessResponse, AppError> {
        self.portal_access_service.create_portal_access_in_transaction(payload, self.transaction).await
    }
    async fn create_saved_view(&self, table_uuid: Uuid, view_type: String, name: String, config: Value) -> Result<crate::entities::custom_table_saved_views::Model, AppError> {
        self.saved_view_service.create_in_transaction(self.transaction, table_uuid, view_type, name, config).await
    }

    async fn create_dashboard_sheet(&self, payload: CreateSheet) -> Result<crate::entities::dashboard_sheets::Model, AppError> { self.dashboard_sheet_service.create_in_transaction(payload, self.transaction).await }
    async fn create_dashboard_row(&self, sheet_uuid: Uuid, payload: CreateRow) -> Result<crate::entities::dashboard_rows::Model, AppError> { self.dashboard_row_service.create_in_transaction(sheet_uuid, payload, self.transaction).await }
    async fn create_dashboard_widget(&self, row_uuid: Uuid, payload: WidgetPayload) -> Result<WidgetDetails, AppError> { self.dashboard_widget_service.create_full_in_transaction(row_uuid, payload, self.transaction).await }
}

pub struct TestContext<'a> {
    pub resolved_roles: HashMap<Uuid, Uuid>,
    pub resolved_fields: HashMap<Uuid, Uuid>,
    pub resolved_portal_accesses: HashMap<Uuid, Uuid>,
    pub resolved_dashboard_sheets: HashMap<Uuid, Uuid>,
    pub resolved_dashboard_rows: HashMap<Uuid, Uuid>,
    pub resolved_dashboard_widgets: HashMap<Uuid, Uuid>,
    pub services: &'a dyn ImportTransactionServices,
    pub preview: &'a ModuleImportPreview,
    pub resolved_tables: HashMap<Uuid, Uuid>,
    pub resolved_pdfs: HashMap<Uuid, Uuid>,
    pub resolved_navigation_groups: HashMap<Uuid, Uuid>,
    pub attempted_action: Option<PreviewAction>,
}

impl TestContext<'_> {
    pub fn table_preview(&self, source_uuid: Uuid, index: usize, message: &str) -> Result<super::TableImportPreview, AppError> {
        self.preview.tables.iter()
            .find(|table| table.original_table_uuid == source_uuid)
            .cloned()
            .ok_or_else(|| super::actions::procedure_error(index, message))
    }

    pub fn field_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> {
        self.resolved_fields.get(&source_uuid).copied()
            .or_else(|| self.preview.tables.iter().flat_map(|table| table.fields.iter()).find(|field| field.original_field_uuid == source_uuid).and_then(|field| field.target_field_uuid))
            .ok_or_else(|| super::actions::procedure_error(index, "target field was not created or resolved"))
    }

    pub fn dashboard_sheet_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> { self.resolved_dashboard_sheets.get(&source_uuid).copied().ok_or_else(|| super::actions::procedure_error(index, "dashboard sheet was not created or resolved")) }
    pub fn dashboard_row_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> { self.resolved_dashboard_rows.get(&source_uuid).copied().ok_or_else(|| super::actions::procedure_error(index, "dashboard row was not created or resolved")) }

    pub fn navigation_group_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> {
        self.resolved_navigation_groups.get(&source_uuid).copied().ok_or_else(|| super::actions::procedure_error(index, "navigation group was not created or resolved"))
    }

    pub fn pdf_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> {
        self.resolved_pdfs.get(&source_uuid).copied().ok_or_else(|| super::actions::procedure_error(index, "PDF document was not created or resolved"))
    }

    pub fn table_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> {
        self.resolved_tables.get(&source_uuid).copied()
            .or_else(|| self.preview.tables.iter()
                .find(|table| table.original_table_uuid == source_uuid)
                .and_then(|table| table.target_table_uuid))
            .ok_or_else(|| super::actions::procedure_error(index, "target table was not created or resolved"))
    }
}


/// Execution context shared by all operations during a committed import.
pub struct ExecuteContext<'a> {
    pub services: &'a dyn ImportTransactionServices,
    pub preview: &'a ModuleImportPreview,
    pub state: ImportContext,
}

impl ExecuteContext<'_> {
    pub fn table_preview(&self, source_uuid: Uuid, index: usize, message: &str) -> Result<super::TableImportPreview, AppError> {
        self.preview.tables.iter()
            .find(|table| table.original_table_uuid == source_uuid)
            .cloned()
            .ok_or_else(|| super::actions::procedure_error(index, message))
    }

    pub fn field_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> {
        self.state.field_uuid(source_uuid)
            .or_else(|| self.preview.tables.iter().flat_map(|table| table.fields.iter()).find(|field| field.original_field_uuid == source_uuid).and_then(|field| field.target_field_uuid))
            .ok_or_else(|| super::actions::procedure_error(index, "target field was not created or resolved"))
    }

    pub fn dashboard_sheet_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> { self.state.dashboard_sheet_uuid(source_uuid).ok_or_else(|| super::actions::procedure_error(index, "dashboard sheet was not created or resolved")) }
    pub fn dashboard_row_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> { self.state.dashboard_row_uuid(source_uuid).ok_or_else(|| super::actions::procedure_error(index, "dashboard row was not created or resolved")) }

    pub fn navigation_group_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> {
        self.state.navigation_group_uuid(source_uuid).ok_or_else(|| super::actions::procedure_error(index, "navigation group was not created or resolved"))
    }

    pub fn pdf_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> {
        self.state.pdf_uuid(source_uuid).ok_or_else(|| super::actions::procedure_error(index, "PDF document was not created or resolved"))
    }

    pub fn table_uuid(&self, source_uuid: Uuid, index: usize) -> Result<Uuid, AppError> {
        self.state.table_uuid(source_uuid)
            .or_else(|| self.preview.tables.iter()
                .find(|table| table.original_table_uuid == source_uuid)
                .and_then(|table| table.target_table_uuid))
            .ok_or_else(|| super::actions::procedure_error(index, "target table was not created or resolved"))
    }
}


#[derive(Debug, Default)]
pub struct ImportMappings {
    pub tables: Vec<(Uuid, Uuid)>,
    pub fields: Vec<(Uuid, Uuid)>,
    pub roles: Vec<(Uuid, Uuid)>,
    pub pdfs: Vec<(Uuid, Uuid)>,
    pub pdf_projection_mappings: Vec<(Uuid, Uuid)>,
    pub navigation_groups: Vec<(Uuid, Uuid)>,
    pub navigation_assets: Vec<(String, Uuid, Uuid)>,
    pub portal_accesses: Vec<(Uuid, Uuid)>,
}
