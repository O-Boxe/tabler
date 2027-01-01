//! Tool catalogue and dispatcher shared by all AI providers.
pub mod fields;
pub mod tables;

use sea_orm::DatabaseConnection;
use serde_json::{json, Value};

use crate::{context::RequestContext, error::AppError};

/// Returns the provider-independent catalogue as Gemini function declarations.
pub fn gemini_function_declarations() -> Value {
    let mut declarations = Vec::new();
    declarations.extend(tables::declarations());
    declarations.extend(fields::declarations());
    Value::Array(declarations)
}

/// Dispatches a tool call to its dedicated domain module.
pub async fn execute(
    db: &DatabaseConnection,
    context: &RequestContext,
    name: &str,
    arguments: &Value,
) -> Result<Value, AppError> {
    match name {
        "list_tables" | "get_table_schema" => tables::execute(db, context, name, arguments).await,
        "list_fields" => fields::execute(db, context, arguments).await,
        _ => Err(AppError::Validation(format!("Unknown AI tool: {name}"))),
    }
}

/// Checks whether the current request may read a table.
pub(crate) fn can_read_table(context: &RequestContext, table_uuid: uuid::Uuid) -> bool {
    if let Some(portal_table_uuid) = context.portal_table_uuid {
        return portal_table_uuid == table_uuid;
    }

    match context.user_role.as_ref().and_then(|role| role.table_roles.as_ref()) {
        // An absent role table list is used by privileged/admin sessions.
        None => true,
        Some(permissions) => permissions.iter().any(|permission| {
            permission.table_uuid == table_uuid && permission.record_permissions.read
        }),
    }
}
