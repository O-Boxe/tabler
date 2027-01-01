//! Shared AI tool definitions and execution.
//!
//! Provider adapters translate these definitions to their native function-calling format.

use sea_orm::{DatabaseConnection, EntityTrait};
use serde_json::{json, Value};

use crate::{context::RequestContext, entities::custom_tables, error::AppError};

/// Gemini-compatible declaration for the first Tabler tool.
pub fn gemini_function_declarations() -> Value {
    json!([{
        "name": "list_tables",
        "description": "Lists the custom tables the current user can access in Tabler. Use this before answering questions about existing tables or when the user asks what data structures are available.",
        "parameters": {
            "type": "OBJECT",
            "properties": {},
            "required": []
        }
    }])
}

/// Execute a registered tool using the current request's database and security context.
pub async fn execute(
    db: &DatabaseConnection,
    context: &RequestContext,
    name: &str,
    _arguments: &Value,
) -> Result<Value, AppError> {
    match name {
        "list_tables" => {
            let mut tables = custom_tables::Entity::find().all(db).await?;

            // Portal sessions are scoped to the table they were granted access to.
            if let Some(allowed_table) = context.portal_table_uuid {
                tables.retain(|table| table.uuid == allowed_table);
            }

            let result = tables
                .into_iter()
                .map(|table| {
                    json!({
                        "uuid": table.uuid,
                        "name": table.plural_name,
                        "singular_name": table.singular_name,
                        "slug": table.slug,
                        "symbol": table.symbol
                    })
                })
                .collect::<Vec<_>>();

            Ok(json!({ "tables": result, "count": result.len() }))
        }
        _ => Err(AppError::Validation(format!("Unknown AI tool: {name}"))),
    }
}
