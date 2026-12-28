use async_trait::async_trait;

use crate::{
    error::AppError,
    modules::{
        dto::{ModuleImportPortalAccessDto},
        import::{
            action::ImportAction,
            actions::procedure_error,
            context::{ExecuteContext, PreviewContext, TestContext},
            ModuleImportPreview, PreviewAction,
        },
    },
    portal_access::dto::SavePortalAccessRequest,
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreatePortalAccess(pub ModuleImportPortalAccessDto);

#[typetag::serde(name = "create_portal_access")]
#[async_trait]
impl ImportAction for CreatePortalAccess {
    fn operation_name(&self) -> &'static str { "create_portal_access" }

    fn planned_action(&self, _preview: &ModuleImportPreview) -> PreviewAction {
        if self.0.ignore { PreviewAction::Ignored } else { PreviewAction::Create }
    }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        let data = &self.0;
        if data.ignore { return Ok(()); }

        let table_index = context.table_index(data.table_uuid, index, "portal access references a table that must be declared first")?;
        if context.table_action(table_index) == PreviewAction::Ignored {
            return Err(procedure_error(index, "portal access cannot be created for an ignored table"));
        }

        let field_uuids = [
            data.login_field_uuid,
            data.firstname_field_uuid,
            data.lastname_field_uuid,
            data.email_field_uuid,
            data.role_field_uuid,
            data.access_field_uuid,
        ];
        for field_uuid in field_uuids {
            let declared = context.preview.tables[table_index].fields.iter()
                .any(|field| field.original_field_uuid == field_uuid && field.action != PreviewAction::Ignored);
            if !declared {
                return Err(procedure_error(index, "portal access references a field that must be declared for its table first"));
            }
        }
        Ok(())
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore {
            context.attempted_action = Some(PreviewAction::Ignored);
            return Ok(PreviewAction::Ignored);
        }

        let payload = resolve_payload(&self.0, |uuid| context.table_uuid(uuid, index), |uuid| context.field_uuid(uuid, index))?;
        context.attempted_action = Some(PreviewAction::Create);
        let portal_access = context.services.create_portal_access(payload).await?;
        context.resolved_portal_accesses.insert(self.0.uuid, portal_access.uuid);
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { return Ok(PreviewAction::Ignored); }

        let payload = resolve_payload(&self.0, |uuid| context.table_uuid(uuid, index), |uuid| context.field_uuid(uuid, index))?;
        let portal_access = context.services.create_portal_access(payload).await?;
        context.state.map_portal_access(self.0.uuid, portal_access.uuid);
        Ok(PreviewAction::Create)
    }
}

fn resolve_payload<T, F>(
    data: &ModuleImportPortalAccessDto,
    mut resolve_table: T,
    mut resolve_field: F,
) -> Result<SavePortalAccessRequest, AppError>
where
    T: FnMut(uuid::Uuid) -> Result<uuid::Uuid, AppError>,
    F: FnMut(uuid::Uuid) -> Result<uuid::Uuid, AppError>,
{
    Ok(SavePortalAccessRequest {
        table_uuid: resolve_table(data.table_uuid)?,
        login_field_uuid: resolve_field(data.login_field_uuid)?,
        firstname_field_uuid: resolve_field(data.firstname_field_uuid)?,
        lastname_field_uuid: resolve_field(data.lastname_field_uuid)?,
        email_field_uuid: resolve_field(data.email_field_uuid)?,
        role_field_uuid: resolve_field(data.role_field_uuid)?,
        access_field_uuid: resolve_field(data.access_field_uuid)?,
    })
}
