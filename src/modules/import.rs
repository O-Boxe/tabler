use std::collections::HashMap;

use sea_orm::{ConnectionTrait, DatabaseBackend, Statement};
use serde::Serialize;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{
    custom_tables::{
        dto::{CustomFieldResponse, CustomTableResponse, UpdateCustomTableRequest},
        records::CustomTableRecordService,
        repository::CustomTableRepository,
        service::CustomTableService,
    },
    error::AppError,
    modules::{
        dto::{ModuleDefinitionDto, ModuleImportOperationDto},
        import_repository::ModuleImportRepository,
    },
};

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
pub struct ModuleImportPreview {
    pub module_uuid: Uuid,
    pub tables: Vec<TableImportPreview>,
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
}

impl<I, R> ModuleImportService<I, R>
where
    I: ModuleImportRepository + Clone,
    R: CustomTableRepository + Clone,
{
    pub fn new(
        import_repository: I,
        table_service: CustomTableService<R>,
        record_service: CustomTableRecordService<R>,
    ) -> Self {
        Self {
            import_repository,
            table_service,
            record_service,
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
        let latest_import_uuid = self
            .import_repository
            .find_latest_import_uuid(definition.module_uuid)
            .await?;

        let mut preview = ModuleImportPreview {
            module_uuid: definition.module_uuid,
            tables: Vec::new(),
        };
        let mut table_indexes: HashMap<Uuid, usize> = HashMap::new();
        let mut resolved_tables: HashMap<Uuid, Uuid> = HashMap::new();

        for (index, operation) in definition.operations.iter().enumerate() {
            match operation {
                ModuleImportOperationDto::CreateCustomTable(data) => {
                    if table_indexes.contains_key(&data.uuid) {
                        return Err(procedure_error(index, "table is declared more than once"));
                    }

                    let mapped_uuid = match latest_import_uuid {
                        Some(import_uuid) => self.import_repository
                            .find_table_mapping(import_uuid, data.uuid).await?,
                        None => None,
                    };

                    // A mapping from the latest import takes precedence. If no mapping
                    // exists, matching UUIDs allow importing a module into its source DB.
                    let existing = if let Some(target_uuid) = mapped_uuid {
                        self.table_service.find_table_with_fields(target_uuid).await?
                    } else {
                        self.table_service.find_table_with_fields(data.uuid).await?
                    };

                    let (target_uuid, action) = if data.ignore {
                        (None, PreviewAction::Ignored)
                    } else {
                        match existing {
                            Some(table) => {
                                let action = if table_matches(&table, &data.table) {
                                    PreviewAction::Unchanged
                                } else {
                                    PreviewAction::Update
                                };
                                (Some(table.uuid), action)
                            }
                            None => (None, PreviewAction::Create),
                        }
                    };

                    if let Some(target_uuid) = target_uuid {
                        resolved_tables.insert(data.uuid, target_uuid);
                    }

                    table_indexes.insert(data.uuid, preview.tables.len());
                    preview.tables.push(TableImportPreview {
                        original_table_uuid: data.uuid,
                        target_table_uuid: target_uuid,
                        plural_name: data.table.plural_name.clone(),
                        action,
                        fields: Vec::new(),
                        records: RecordPreviewCounts::default(),
                    });
                }
                ModuleImportOperationDto::CreateCustomTableField(data) => {
                    let table_index = *table_indexes.get(&data.table_uuid).ok_or_else(|| {
                        procedure_error(index, "field references a table that must be declared first")
                    })?;

                    if data.ignore || preview.tables[table_index].action == PreviewAction::Ignored {
                        preview.tables[table_index].fields.push(FieldImportPreview {
                            original_field_uuid: data.uuid,
                            target_field_uuid: None,
                            name: data.field.name.clone(),
                            action: PreviewAction::Ignored,
                        });
                        continue;
                    }

                    data.field.validate()
                        .map_err(|error| procedure_error(index, &error.to_string()))?;

                    let mapped_uuid = match latest_import_uuid {
                        Some(import_uuid) => self.import_repository
                            .find_field_mapping(import_uuid, data.uuid).await?,
                        None => None,
                    };

                    let existing = if let Some(target_uuid) = mapped_uuid {
                        self.table_service.find_field(target_uuid).await?
                    } else {
                        self.table_service.find_field(data.uuid).await?
                    };

                    let target_table_uuid = resolved_tables.get(&data.table_uuid).copied();
                    let (target_field_uuid, action) = match existing {
                        Some(field) if Some(field.table_uuid) == target_table_uuid => {
                            let action = if field_matches(&field, &data.field) {
                                PreviewAction::Unchanged
                            } else {
                                PreviewAction::Update
                            };
                            (Some(field.uuid), action)
                        }
                        _ if target_table_uuid.is_none() && data.field.field_type.as_str() == "id" => {
                            (None, PreviewAction::Unchanged)
                        }
                        _ => (None, PreviewAction::Create),
                    };

                    preview.tables[table_index].fields.push(FieldImportPreview {
                        original_field_uuid: data.uuid,
                        target_field_uuid,
                        name: data.field.name.clone(),
                        action,
                    });
                }
                ModuleImportOperationDto::CreateCustomTableRecord(data) => {
                    let table_index = *table_indexes.get(&data.table_uuid).ok_or_else(|| {
                        procedure_error(index, "record references a table that must be declared first")
                    })?;

                    if data.ignore || preview.tables[table_index].action == PreviewAction::Ignored {
                        preview.tables[table_index].records.ignored += 1;
                        continue;
                    }

                    let Some(target_table_uuid) = resolved_tables.get(&data.table_uuid).copied() else {
                        // The target table does not exist yet; its records will be created.
                        preview.tables[table_index].records.create += 1;
                        continue;
                    };

                    let record_id = data.values.get("id").map(value_to_record_id).transpose()
                        .map_err(|message| procedure_error(index, &message))?;
                    let existing = match record_id {
                        Some(record_id) => self.record_service.find_record(target_table_uuid, &record_id).await?,
                        None => None,
                    };

                    match existing {
                        None => preview.tables[table_index].records.create += 1,
                        Some(record) => {
                            let incoming = without_id(&Value::Object(data.values.clone()));
                            let current = without_id(&record.values);
                            if incoming == current {
                                preview.tables[table_index].records.unchanged += 1;
                            } else {
                                preview.tables[table_index].records.update += 1;
                            }
                        }
                    }
                }
            }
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
        let mut results = Vec::with_capacity(definition.operations.len());
        let mut resolved_tables: HashMap<Uuid, Uuid> = HashMap::new();

        for (index, operation) in definition.operations.iter().enumerate() {
            let savepoint = format!("module_import_test_{index}");
            transaction.execute(Statement::from_string(
                DatabaseBackend::Postgres,
                format!("SAVEPOINT {savepoint}"),
            )).await.map_err(AppError::from)?;

            let mut attempted_action = preview_action_for_operation(&preview, operation);
            let operation_result: Result<PreviewAction, AppError> = async {
                match operation {
                    ModuleImportOperationDto::CreateCustomTable(data) => {
                        let table_preview = preview.tables.iter()
                            .find(|table| table.original_table_uuid == data.uuid)
                            .ok_or_else(|| procedure_error(index, "table is missing from preview"))?;

                        attempted_action = table_preview.action;
                        match table_preview.action {
                            PreviewAction::Ignored => Ok(PreviewAction::Ignored),
                            PreviewAction::Create => {
                                let table = self.table_service
                                    .create_table_in_transaction(data.table.clone(), &transaction)
                                    .await?;
                                resolved_tables.insert(data.uuid, table.uuid);
                                Ok(PreviewAction::Create)
                            }
                            PreviewAction::Update => {
                                let target_uuid = table_preview.target_table_uuid
                                    .ok_or_else(|| procedure_error(index, "preview has no target table UUID"))?;
                                let updated = self.table_service.update_table_with_transaction(
                                    target_uuid,
                                    UpdateCustomTableRequest {
                                        plural_name: Some(data.table.plural_name.clone()),
                                        singular_name: Some(data.table.singular_name.clone()),
                                        symbol: Some(data.table.symbol.clone()),
                                    },
                                    Some(&transaction),
                                ).await?;
                                resolved_tables.insert(data.uuid, updated.uuid);
                                Ok(PreviewAction::Update)
                            }
                            PreviewAction::Unchanged => {
                                let target_uuid = table_preview.target_table_uuid
                                    .ok_or_else(|| procedure_error(index, "preview has no target table UUID"))?;
                                resolved_tables.insert(data.uuid, target_uuid);
                                Ok(PreviewAction::Unchanged)
                            }
                        }
                    }
                    ModuleImportOperationDto::CreateCustomTableField(data) => {
                        let table_preview = preview.tables.iter()
                            .find(|table| table.original_table_uuid == data.table_uuid)
                            .ok_or_else(|| procedure_error(index, "field table is missing from preview"))?;
                        let field_preview = table_preview.fields.iter()
                            .find(|field| field.original_field_uuid == data.uuid)
                            .ok_or_else(|| procedure_error(index, "field is missing from preview"))?;

                        if field_preview.action == PreviewAction::Ignored {
                            return Ok(PreviewAction::Ignored);
                        }
                        let target_table_uuid = resolved_tables.get(&data.table_uuid).copied()
                            .or(table_preview.target_table_uuid)
                            .ok_or_else(|| procedure_error(index, "target table was not created or resolved"))?;

                        attempted_action = field_preview.action;
                        match field_preview.action {
                            PreviewAction::Ignored => Ok(PreviewAction::Ignored),
                            PreviewAction::Create => {
                                self.table_service.create_field_in_transaction(
                                    target_table_uuid, data.field.clone(), &transaction,
                                ).await?;
                                Ok(PreviewAction::Create)
                            }
                            PreviewAction::Update => {
                                let target_field_uuid = field_preview.target_field_uuid
                                    .ok_or_else(|| procedure_error(index, "preview has no target field UUID"))?;
                                self.table_service.update_field_with_transaction(
                                    target_field_uuid,
                                    Some(data.field.name.clone()),
                                    Some(data.field.field_type),
                                    Some(data.field.is_unique.unwrap_or(false)),
                                    Some(data.field.is_required.unwrap_or(false)),
                                    Some(data.field.props.clone().unwrap_or_else(|| serde_json::json!({}))),
                                    Some(&transaction),
                                ).await?;
                                Ok(PreviewAction::Update)
                            }
                            PreviewAction::Unchanged => {
                                if data.field.field_type.as_str() == "id" {
                                    let table = self.table_service
                                        .get_table_with_fields_in_transaction(target_table_uuid, &transaction)
                                        .await?;
                                    if !table.custom_fields.unwrap_or_default().iter()
                                        .any(|field| field.normalized_name == "id")
                                    {
                                        return Err(procedure_error(index, "created table has no id field"));
                                    }
                                }
                                Ok(PreviewAction::Unchanged)
                            }
                        }
                    }
                    ModuleImportOperationDto::CreateCustomTableRecord(data) => {
                        let table_preview = preview.tables.iter()
                            .find(|table| table.original_table_uuid == data.table_uuid)
                            .ok_or_else(|| procedure_error(index, "record table is missing from preview"))?;
                        if data.ignore || table_preview.action == PreviewAction::Ignored {
                            return Ok(PreviewAction::Ignored);
                        }
                        let target_table_uuid = resolved_tables.get(&data.table_uuid).copied()
                            .or(table_preview.target_table_uuid)
                            .ok_or_else(|| procedure_error(index, "target table was not created or resolved"))?;

                        let record_id = data.values.get("id")
                            .map(value_to_record_id)
                            .transpose()
                            .map_err(|message| procedure_error(index, &message))?;
                        let existing = match record_id.as_deref() {
                            Some(id) => self.record_service.find_record_in_transaction(
                                target_table_uuid, id, &transaction,
                            ).await?,
                            None => None,
                        };

                        match existing {
                            None => {
                                attempted_action = PreviewAction::Create;
                                self.record_service.create_record_in_transaction(
                                    target_table_uuid,
                                    Value::Object(data.values.clone()),
                                    &transaction,
                                ).await?;
                                Ok(PreviewAction::Create)
                            }
                            Some(existing) => {
                                attempted_action = PreviewAction::Update;
                                let incoming = without_id(&Value::Object(data.values.clone()));
                                let current = without_id(&existing.values);
                                if incoming == current {
                                    attempted_action = PreviewAction::Unchanged;
                                    Ok(PreviewAction::Unchanged)
                                } else {
                                    let id = record_id.ok_or_else(|| procedure_error(index, "existing record has no id"))?;
                                    self.record_service.update_record_in_transaction(
                                        target_table_uuid,
                                        id,
                                        incoming,
                                        &transaction,
                                    ).await?;
                                    Ok(PreviewAction::Update)
                                }
                            }
                        }
                    }
                }
            }.await;

            match operation_result {
                Ok(action) => {
                    transaction.execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!("RELEASE SAVEPOINT {savepoint}"),
                    )).await.map_err(AppError::from)?;
                    results.push(ImportOperationTestResult {
                        operation_index: index + 1,
                        operation: operation_name(operation),
                        action,
                        success: true,
                        error: None,
                    });
                }
                Err(error) => {
                    eprintln!(
                        "[module-import] operation={} type={} action={:?} error={:#?}",
                        index + 1,
                        operation_name(operation),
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
                        operation: operation_name(operation),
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
        let mut results = Vec::with_capacity(definition.operations.len());
        let mut resolved_tables: HashMap<Uuid, Uuid> = HashMap::new();
        let mut table_mappings: HashMap<Uuid, Uuid> = HashMap::new();
        let mut field_mappings: HashMap<Uuid, Uuid> = HashMap::new();

        let execution: Result<(), AppError> = async {
            for (index, operation) in definition.operations.iter().enumerate() {
                let action = match operation {
                    ModuleImportOperationDto::CreateCustomTable(data) => {
                        let table_preview = preview.tables.iter()
                            .find(|table| table.original_table_uuid == data.uuid)
                            .ok_or_else(|| procedure_error(index, "table is missing from preview"))?;

                        let (target_uuid, action) = match table_preview.action {
                            PreviewAction::Ignored => (None, PreviewAction::Ignored),
                            PreviewAction::Create => {
                                let table = self.table_service
                                    .create_table_in_transaction(data.table.clone(), &transaction)
                                    .await?;
                                (Some(table.uuid), PreviewAction::Create)
                            }
                            PreviewAction::Update => {
                                let target_uuid = table_preview.target_table_uuid
                                    .ok_or_else(|| procedure_error(index, "preview has no target table UUID"))?;
                                let table = self.table_service.update_table_with_transaction(
                                    target_uuid,
                                    UpdateCustomTableRequest {
                                        plural_name: Some(data.table.plural_name.clone()),
                                        singular_name: Some(data.table.singular_name.clone()),
                                        symbol: Some(data.table.symbol.clone()),
                                    },
                                    Some(&transaction),
                                ).await?;
                                (Some(table.uuid), PreviewAction::Update)
                            }
                            PreviewAction::Unchanged => (
                                Some(table_preview.target_table_uuid
                                    .ok_or_else(|| procedure_error(index, "preview has no target table UUID"))?),
                                PreviewAction::Unchanged,
                            ),
                        };

                        if let Some(target_uuid) = target_uuid {
                            resolved_tables.insert(data.uuid, target_uuid);
                            table_mappings.insert(data.uuid, target_uuid);
                        }
                        action
                    }
                    ModuleImportOperationDto::CreateCustomTableField(data) => {
                        let table_preview = preview.tables.iter()
                            .find(|table| table.original_table_uuid == data.table_uuid)
                            .ok_or_else(|| procedure_error(index, "field table is missing from preview"))?;
                        let field_preview = table_preview.fields.iter()
                            .find(|field| field.original_field_uuid == data.uuid)
                            .ok_or_else(|| procedure_error(index, "field is missing from preview"))?;

                        if field_preview.action == PreviewAction::Ignored {
                            PreviewAction::Ignored
                        } else {
                            let target_table_uuid = resolved_tables.get(&data.table_uuid).copied()
                                .or(table_preview.target_table_uuid)
                                .ok_or_else(|| procedure_error(index, "target table was not created or resolved"))?;

                            let target_field = if data.field.field_type.as_str() == "id" {
                                let table = self.table_service
                                    .get_table_with_fields_in_transaction(target_table_uuid, &transaction)
                                    .await?;
                                table.custom_fields.unwrap_or_default().into_iter()
                                    .find(|field| field.normalized_name == "id")
                                    .ok_or_else(|| procedure_error(index, "created table has no id field"))?
                            } else {
                                match field_preview.action {
                                    PreviewAction::Create => self.table_service.create_field_in_transaction(
                                        target_table_uuid, data.field.clone(), &transaction,
                                    ).await?,
                                    PreviewAction::Update => {
                                        let target_field_uuid = field_preview.target_field_uuid
                                            .ok_or_else(|| procedure_error(index, "preview has no target field UUID"))?;
                                        self.table_service.update_field_with_transaction(
                                            target_field_uuid,
                                            Some(data.field.name.clone()),
                                            Some(data.field.field_type),
                                            Some(data.field.is_unique.unwrap_or(false)),
                                            Some(data.field.is_required.unwrap_or(false)),
                                            Some(data.field.props.clone().unwrap_or_else(|| serde_json::json!({}))),
                                            Some(&transaction),
                                        ).await?
                                    }
                                    PreviewAction::Unchanged => {
                                        let target_field_uuid = field_preview.target_field_uuid
                                            .ok_or_else(|| procedure_error(index, "preview has no target field UUID"))?;
                                        self.table_service.find_field(target_field_uuid).await?
                                            .ok_or_else(|| procedure_error(index, "target field no longer exists"))?
                                    }
                                    PreviewAction::Ignored => unreachable!(),
                                }
                            };
                            field_mappings.insert(data.uuid, target_field.uuid);
                            if data.field.field_type.as_str() == "id" && field_preview.action == PreviewAction::Create {
                                PreviewAction::Unchanged
                            } else {
                                field_preview.action
                            }
                        }
                    }
                    ModuleImportOperationDto::CreateCustomTableRecord(data) => {
                        let table_preview = preview.tables.iter()
                            .find(|table| table.original_table_uuid == data.table_uuid)
                            .ok_or_else(|| procedure_error(index, "record table is missing from preview"))?;
                        if data.ignore || table_preview.action == PreviewAction::Ignored {
                            PreviewAction::Ignored
                        } else {
                            let target_table_uuid = resolved_tables.get(&data.table_uuid).copied()
                                .or(table_preview.target_table_uuid)
                                .ok_or_else(|| procedure_error(index, "target table was not created or resolved"))?;

                            let record_id = data.values.get("id")
                                .map(value_to_record_id)
                                .transpose()
                                .map_err(|message| procedure_error(index, &message))?;
                            let existing = match record_id.as_deref() {
                                Some(id) => self.record_service.find_record_in_transaction(
                                    target_table_uuid, id, &transaction,
                                ).await?,
                                None => None,
                            };

                            match existing {
                                None => {
                                    self.record_service.create_record_in_transaction(
                                        target_table_uuid,
                                        Value::Object(data.values.clone()),
                                        &transaction,
                                    ).await?;
                                    PreviewAction::Create
                                }
                                Some(existing) => {
                                    let incoming = without_id(&Value::Object(data.values.clone()));
                                    let current = without_id(&existing.values);
                                    if incoming == current {
                                        PreviewAction::Unchanged
                                    } else {
                                        let id = record_id.ok_or_else(|| procedure_error(index, "existing record has no id"))?;
                                        self.record_service.update_record_in_transaction(
                                            target_table_uuid, id, incoming, &transaction,
                                        ).await?;
                                        PreviewAction::Update
                                    }
                                }
                            }
                        }
                    }
                };

                results.push(ImportOperationTestResult {
                    operation_index: index + 1,
                    operation: operation_name(operation),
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
        let table_mappings = table_mappings.into_iter().collect::<Vec<_>>();
        let field_mappings = field_mappings.into_iter().collect::<Vec<_>>();

        if let Err(error) = self.import_repository.save_import_mappings(
            &transaction,
            import_uuid,
            definition.module_uuid,
            result_json,
            &table_mappings,
            &field_mappings,
        ).await {
            transaction.rollback().await.map_err(AppError::from)?;
            return Err(AppError::from(error));
        }

        transaction.commit().await.map_err(AppError::from)?;
        Ok(import_result)
    }
}

fn operation_name(operation: &ModuleImportOperationDto) -> String {
    match operation {
        ModuleImportOperationDto::CreateCustomTable(_) => "create_custom_table",
        ModuleImportOperationDto::CreateCustomTableField(_) => "create_custom_table_field",
        ModuleImportOperationDto::CreateCustomTableRecord(_) => "create_custom_table_record",
    }.to_string()
}

fn preview_action_for_operation(
    preview: &ModuleImportPreview,
    operation: &ModuleImportOperationDto,
) -> PreviewAction {
    match operation {
        ModuleImportOperationDto::CreateCustomTable(data) => preview.tables.iter()
            .find(|table| table.original_table_uuid == data.uuid)
            .map(|table| table.action)
            .unwrap_or(PreviewAction::Ignored),
        ModuleImportOperationDto::CreateCustomTableField(data) => preview.tables.iter()
            .find(|table| table.original_table_uuid == data.table_uuid)
            .and_then(|table| table.fields.iter().find(|field| field.original_field_uuid == data.uuid))
            .map(|field| field.action)
            .unwrap_or(PreviewAction::Ignored),
        ModuleImportOperationDto::CreateCustomTableRecord(data) => {
            if data.ignore { PreviewAction::Ignored } else { PreviewAction::Create }
        }
    }
}

fn procedure_error(index: usize, message: &str) -> AppError {
    AppError::Validation(format!("operation {}: {}", index + 1, message))
}

fn table_matches(existing: &CustomTableResponse, incoming: &crate::custom_tables::dto::CreateCustomTableRequest) -> bool {
    existing.plural_name == incoming.plural_name.trim()
        && existing.singular_name == incoming.singular_name.trim()
        && existing.symbol == incoming.symbol.trim()
}

fn field_matches(existing: &CustomFieldResponse, incoming: &crate::custom_tables::dto::CreateCustomFieldRequest) -> bool {
    existing.name == incoming.name.trim()
        && incoming.normalized_name.as_ref().is_none_or(|name| existing.normalized_name == *name)
        && existing.field_type == incoming.field_type.as_str()
        && existing.is_unique == incoming.is_unique.unwrap_or(false)
        && existing.is_required == incoming.is_required.unwrap_or(false)
        && existing.props == incoming.props.clone().unwrap_or_else(|| serde_json::json!({}))
}

fn value_to_record_id(value: &Value) -> Result<String, String> {
    match value {
        Value::String(value) => Ok(value.clone()),
        Value::Number(value) => Ok(value.to_string()),
        _ => Err("record id must be a string or number".into()),
    }
}

fn without_id(value: &Value) -> Value {
    let mut object: Map<String, Value> = value.as_object().cloned().unwrap_or_default();
    object.remove("id");
    Value::Object(object)
}

// Dedicated operation types and shared import state.
#[path = "import/action.rs"]
pub mod action;
#[path = "import/context.rs"]
pub mod context;
#[path = "import/actions/mod.rs"]
pub mod actions;
