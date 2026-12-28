use async_trait::async_trait;

use crate::{
    error::AppError,
    modules::{
        dto::ModuleImportRoleDto,
        import::{
            action::ImportAction,
            actions::procedure_error,
            context::{ExecuteContext, PreviewContext, TestContext},
            ModuleImportPreview, PreviewAction,
        },
    },
    roles::dto::CreateRoleRequest,
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreateRole(pub ModuleImportRoleDto);

#[typetag::serde(name = "create_role")]
#[async_trait]
impl ImportAction for CreateRole {
    fn operation_name(&self) -> &'static str { "create_role" }

    fn planned_action(&self, _preview: &ModuleImportPreview) -> PreviewAction {
        PreviewAction::Create
    }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        validate_role_table_references(&self.0.role, &context.table_indexes, index)
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        let payload = resolve_role_tables(
            self.0.role.clone(),
            |source_uuid| context.table_uuid(source_uuid, index),
        )?;
        context.attempted_action = Some(PreviewAction::Create);
        let role = context.services.create_role(payload).await?;
        if let Some(source_uuid) = self.0.uuid {
            context.resolved_roles.insert(source_uuid, role.uuid);
        }
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        let payload = resolve_role_tables(
            self.0.role.clone(),
            |source_uuid| context.table_uuid(source_uuid, index),
        )?;
        let role = context.services.create_role(payload).await?;
        if let Some(source_uuid) = self.0.uuid {
            context.state.map_role(source_uuid, role.uuid);
        }
        Ok(PreviewAction::Create)
    }
}

fn validate_role_table_references(
    payload: &CreateRoleRequest,
    declared_tables: &std::collections::HashMap<uuid::Uuid, usize>,
    index: usize,
) -> Result<(), AppError> {
    if let Some(table_uuid) = payload.table_uuid {
        if !declared_tables.contains_key(&table_uuid) {
            return Err(procedure_error(index, "role references a table that must be declared first"));
        }
    }

    for table_role in &payload.table_roles {
        if !declared_tables.contains_key(&table_role.table_uuid) {
            return Err(procedure_error(index, "role permission references a table that must be declared first"));
        }
    }

    Ok(())
}

fn resolve_role_tables<F>(
    mut payload: CreateRoleRequest,
    mut resolve: F,
) -> Result<CreateRoleRequest, AppError>
where
    F: FnMut(uuid::Uuid) -> Result<uuid::Uuid, AppError>,
{
    if let Some(table_uuid) = payload.table_uuid {
        payload.table_uuid = Some(resolve(table_uuid)?);
    }

    for table_role in &mut payload.table_roles {
        table_role.table_uuid = resolve(table_role.table_uuid)?;
    }

    Ok(payload)
}
