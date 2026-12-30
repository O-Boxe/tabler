use std::collections::HashMap;

use sea_orm::{ConnectionTrait, DatabaseBackend, Statement};
use serde::Serialize;
use uuid::Uuid;

use crate::{
    custom_tables::{
        records::CustomTableRecordService,
        repository::CustomTableRepository,
        service::CustomTableService,
        saved_views::CustomTableSavedViewService,
    },
    roles::{repository::SeaOrmRoleRepository, service::RoleService},
    pdf::{document_service::PdfDocumentService, projection_mapping_service::PdfProjectionMappingService},
    navigation::service::NavigationService,
    portal_access::{repository::SeaOrmPortalAccessRepository, service::PortalAccessService},
    dashboard::services::{sheet::DashboardSheetService, row::DashboardRowService, widget::DashboardWidgetService},
    error::AppError,
    modules::{
        dto::ModuleDefinitionDto,
        import_repository::ModuleImportRepository,
    },
};

use self::context::{ImportContext, PreviewServicesAdapter, ImportTransactionServicesAdapter, ExecuteContext};

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PreviewAction {
    Create,
    Update,
    Unchanged,
    Ignored,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct RecordPreviewCounts {
    pub create: u64,
    pub update: u64,
    pub unchanged: u64,
    pub ignored: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct FieldImportPreview {
    pub original_field_uuid: Uuid,
    pub target_field_uuid: Option<Uuid>,
    pub name: String,
    pub action: PreviewAction,
}

#[derive(Clone, Debug, Serialize)]
pub struct TableImportPreview {
    pub original_table_uuid: Uuid,
    pub target_table_uuid: Option<Uuid>,
    pub plural_name: String,
    pub action: PreviewAction,
    pub fields: Vec<FieldImportPreview>,
    pub records: RecordPreviewCounts,
}

#[derive(Clone, Debug, Serialize)]
pub struct PdfImportPreview {
    pub original_pdf_uuid: Uuid,
    pub name: String,
    pub action: PreviewAction,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModuleImportPreview {
    pub module_uuid: Uuid,
    pub tables: Vec<TableImportPreview>,
    pub pdfs: Vec<PdfImportPreview>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ImportOperationTestResult {
    pub operation_index: usize,
    pub operation: String,
    pub action: PreviewAction,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModuleImportTestResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub import_uuid: Option<Uuid>,
    pub preview: ModuleImportPreview,
    pub success: bool,
    pub operations: Vec<ImportOperationTestResult>,
}

#[derive(Clone)]
pub struct ModuleImportService<I, R> {
    import_repository: I,
    table_service: CustomTableService<R>,
    record_service: CustomTableRecordService<R>,
    role_service: RoleService<SeaOrmRoleRepository>,
    pdf_document_service: PdfDocumentService,
    pdf_projection_mapping_service: PdfProjectionMappingService,
    navigation_service: NavigationService,
    portal_access_service: PortalAccessService<SeaOrmPortalAccessRepository>,
    dashboard_sheet_service: DashboardSheetService,
    dashboard_row_service: DashboardRowService,
    dashboard_widget_service: DashboardWidgetService,
    saved_view_service: CustomTableSavedViewService<R>,
}

impl<I, R> ModuleImportService<I, R>
where
    I: ModuleImportRepository + Clone + Send + Sync,
    R: CustomTableRepository + Clone + Send + Sync,
{
    pub fn new(
        import_repository: I,
        table_service: CustomTableService<R>,
        record_service: CustomTableRecordService<R>,
        role_service: RoleService<SeaOrmRoleRepository>,
        pdf_document_service: PdfDocumentService,
        pdf_projection_mapping_service: PdfProjectionMappingService,
        navigation_service: NavigationService,
        portal_access_service: PortalAccessService<SeaOrmPortalAccessRepository>,
        dashboard_sheet_service: DashboardSheetService,
        dashboard_row_service: DashboardRowService,
        dashboard_widget_service: DashboardWidgetService,
        saved_view_service: CustomTableSavedViewService<R>,
    ) -> Self {
        Self {
            import_repository,
            table_service,
            record_service,
            role_service,
            pdf_document_service,
            pdf_projection_mapping_service,
            navigation_service,
            portal_access_service,
            dashboard_sheet_service,
            dashboard_row_service,
            dashboard_widget_service,
            saved_view_service,
        }
    }

    pub async fn find_imports(
        &self,
        module_uuid: Option<Uuid>,
    ) -> Result<Vec<crate::entities::module_imports::Model>, AppError> {
        self.import_repository.find_imports(module_uuid).await.map_err(AppError::from)
    }

    pub async fn find_import(
        &self,
        import_uuid: Uuid,
    ) -> Result<Option<crate::entities::module_imports::Model>, AppError> {
        self.import_repository.find_import(import_uuid).await.map_err(AppError::from)
    }

    /// Analyze a module definition without changing application data.
    pub async fn preview_import(
        &self,
        definition: &ModuleDefinitionDto,
    ) -> Result<ModuleImportPreview, AppError> {
        let latest_import_uuid = self.import_repository
            .find_latest_import_uuid(definition.module_uuid)
            .await?;

        let mut preview = ModuleImportPreview {
            module_uuid: definition.module_uuid,
            tables: Vec::new(),
            pdfs: Vec::new(),
        };
        let services = PreviewServicesAdapter {
            import_repository: &self.import_repository,
            table_service: &self.table_service,
            record_service: &self.record_service,
        };
        let mut context = self::context::PreviewContext {
            services: &services,
            latest_import_uuid,
            preview: &mut preview,
            table_indexes: HashMap::new(),
            pdf_indexes: HashMap::new(),
            navigation_group_indexes: HashMap::new(),
            dashboard_sheet_indexes: HashMap::new(),
            dashboard_row_indexes: HashMap::new(),
            dashboard_widget_indexes: HashMap::new(),
            state: ImportContext::new(),
        };

        for (index, operation) in definition.operations.iter().enumerate() {
            operation.preview(&mut context, index).await?;
        }

        Ok(preview)
    }

    /// Runs the preview and then exercises every planned operation inside one
    /// transaction. Each operation is isolated by a savepoint; the outer
    /// transaction is always rolled back before returning.
    pub async fn test_import(
        &self,
        definition: &ModuleDefinitionDto,
    ) -> Result<ModuleImportTestResult, AppError> {
        let preview = self.preview_import(definition).await?;
        let transaction = self.table_service.begin_transaction().await?;
        let services = self::context::ImportTransactionServicesAdapter {
            table_service: &self.table_service,
            record_service: &self.record_service,
            role_service: &self.role_service,
            pdf_document_service: &self.pdf_document_service,
            pdf_projection_mapping_service: &self.pdf_projection_mapping_service,
            navigation_service: &self.navigation_service,
            portal_access_service: &self.portal_access_service,
            dashboard_sheet_service: &self.dashboard_sheet_service,
            dashboard_row_service: &self.dashboard_row_service,
            dashboard_widget_service: &self.dashboard_widget_service,
            saved_view_service: &self.saved_view_service,
            transaction: &transaction,
        };
        let mut context = self::context::TestContext {
            services: &services,
            preview: &preview,
            resolved_tables: HashMap::new(),
            resolved_pdfs: HashMap::new(),
            resolved_navigation_groups: HashMap::new(),
            resolved_roles: HashMap::new(),
            resolved_fields: HashMap::new(),
            resolved_portal_accesses: HashMap::new(),
            resolved_dashboard_sheets: HashMap::new(),
            resolved_dashboard_rows: HashMap::new(),
            resolved_dashboard_widgets: HashMap::new(),
            attempted_action: None,
        };
        let mut results = Vec::with_capacity(definition.operations.len());

        for (index, operation) in definition.operations.iter().enumerate() {
            let savepoint = format!("module_import_test_{index}");
            transaction.execute(Statement::from_string(
                DatabaseBackend::Postgres,
                format!("SAVEPOINT {savepoint}"),
            )).await.map_err(AppError::from)?;

            let planned_action = operation.planned_action(&preview);
            context.attempted_action = None;
            let operation_result = operation.test(&mut context, index).await;

            match operation_result {
                Ok(action) => {
                    transaction.execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!("RELEASE SAVEPOINT {savepoint}"),
                    )).await.map_err(AppError::from)?;
                    results.push(ImportOperationTestResult {
                        operation_index: index + 1,
                        operation: operation.operation_name().to_string(),
                        action,
                        success: true,
                        error: None,
                    });
                }
                Err(error) => {
                    let attempted_action = context.attempted_action.take().unwrap_or(planned_action);
                    eprintln!(
                        "[module-import] operation={} type={} action={:?} error={:#?}",
                        index + 1,
                        operation.operation_name(),
                        attempted_action,
                        error,
                    );
                    transaction.execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!("ROLLBACK TO SAVEPOINT {savepoint}"),
                    )).await.map_err(AppError::from)?;
                    transaction.execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!("RELEASE SAVEPOINT {savepoint}"),
                    )).await.map_err(AppError::from)?;
                    results.push(ImportOperationTestResult {
                        operation_index: index + 1,
                        operation: operation.operation_name().to_string(),
                        action: attempted_action,
                        success: false,
                        error: Some(error.to_string()),
                    });
                }
            }
        }

        transaction.rollback().await.map_err(AppError::from)?;
        let success = results.iter().all(|result| result.success);
        Ok(ModuleImportTestResult { import_uuid: None, preview, success, operations: results })
    }

    pub async fn execute_import(
        &self,
        definition: &ModuleDefinitionDto,
    ) -> Result<ModuleImportTestResult, AppError> {
        let preview = self.preview_import(definition).await?;
        let transaction = self.table_service.begin_transaction().await?;
        let services = ImportTransactionServicesAdapter {
            table_service: &self.table_service,
            record_service: &self.record_service,
            role_service: &self.role_service,
            pdf_document_service: &self.pdf_document_service,
            pdf_projection_mapping_service: &self.pdf_projection_mapping_service,
            navigation_service: &self.navigation_service,
            portal_access_service: &self.portal_access_service,
            dashboard_sheet_service: &self.dashboard_sheet_service,
            dashboard_row_service: &self.dashboard_row_service,
            dashboard_widget_service: &self.dashboard_widget_service,
            saved_view_service: &self.saved_view_service,
            transaction: &transaction,
        };
        let mut context = ExecuteContext {
            services: &services,
            preview: &preview,
            state: ImportContext::new(),
        };
        let mut results = Vec::with_capacity(definition.operations.len());

        let execution: Result<(), AppError> = async {
            for (index, operation) in definition.operations.iter().enumerate() {
                let action = operation.execute(&mut context, index).await?;
                results.push(ImportOperationTestResult {
                    operation_index: index + 1,
                    operation: operation.operation_name().to_string(),
                    action,
                    success: true,
                    error: None,
                });
            }
            Ok(())
        }.await;

        if let Err(error) = execution {
            transaction.rollback().await.map_err(AppError::from)?;
            return Err(error);
        }

        let import_uuid = Uuid::new_v4();
        let import_result = ModuleImportTestResult {
            import_uuid: Some(import_uuid),
            preview: preview.clone(),
            success: true,
            operations: results,
        };
        let result_json = serde_json::to_value(&import_result)
            .map_err(|error| AppError::Validation(format!("failed to serialize import result: {error}")))?;
        let mappings = context.state.into_mappings();

        if let Err(error) = self.import_repository.save_import_mappings(
            &transaction,
            import_uuid,
            definition.module_uuid,
            result_json,
            &mappings,
        ).await {
            transaction.rollback().await.map_err(AppError::from)?;
            return Err(AppError::from(error));
        }

        transaction.commit().await.map_err(AppError::from)?;
        Ok(import_result)
    }
}

// Dedicated operation types and shared import state.
#[path = "import/action.rs"]
pub mod action;
#[path = "import/context.rs"]
pub mod context;
#[path = "import/actions/mod.rs"]
pub mod actions;
