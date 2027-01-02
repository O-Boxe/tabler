//! Provider-independent AI tool catalogue and dispatcher.
pub mod fields;
pub mod emails;
pub mod records;
pub mod tables;

use sea_orm::DatabaseConnection;
use serde_json::{json, Value};

use crate::{context::RequestContext, error::AppError};
use super::registry::AiToolDefinition;

pub fn definitions() -> Vec<AiToolDefinition> {
    let mut tools = tables::definitions();
    tools.extend(fields::definitions());
    tools.extend(records::definitions());
    tools.extend(emails::definitions());
    tools
}

pub async fn execute(
    db: &DatabaseConnection,
    context: &RequestContext,
    name: &str,
    arguments: &Value,
    mail: Option<&super::registry::MailToolContext>,
) -> Result<Value, AppError> {
    match name {
        "list_tables" | "get_table_schema" => tables::execute(db, context, name, arguments).await,
        "list_fields" => fields::execute(db, context, arguments).await,
        "list_records" | "get_record" | "create_record" | "update_record" | "delete_record" => {
            records::execute(db, context, name, arguments).await
        }
        "list_email_accounts" | "list_email_folders" | "search_emails" | "get_email" | "list_email_drafts" | "save_email_draft" | "send_email" | "reply_email" => {
            let mail = mail.ok_or(AppError::AccessRestricted)?;
            emails::execute(mail, context, name, arguments).await
        }
        _ => Err(AppError::Validation(format!("Unknown AI tool: {name}"))),
    }
}

pub(crate) fn can_read_table(context: &RequestContext, table_uuid: uuid::Uuid) -> bool {
    if let Some(portal_table_uuid) = context.portal_table_uuid {
        return portal_table_uuid == table_uuid;
    }
    match context.user_role.as_ref().and_then(|role| role.table_roles.as_ref()) {
        None => true,
        Some(permissions) => permissions.iter().any(|permission| {
            permission.table_uuid == table_uuid && permission.record_permissions.read
        }),
    }
}
