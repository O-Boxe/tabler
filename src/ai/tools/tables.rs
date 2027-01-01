//! AI tools for discovering and inspecting custom tables.
use sea_orm::{EntityTrait, QueryOrder};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{context::RequestContext, entities::custom_tables, error::AppError};

use super::can_read_table;

pub(super) fn declarations() -> Vec<Value> {
    vec![
        json!({
            "name": "list_tables",
            "description": "Lists the custom tables the current user can access. Use this to discover available data structures.",
            "parameters": {
                "type": "OBJECT",
                "properties": {},
                "required": []
            }
        }),
        json!({
            "name": "get_table_schema",
            "description": "Gets a table's metadata and complete field schema. Use it before creating or changing records so field names and types are correct.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "table_uuid": {
                        "type": "STRING",
                        "description": "UUID of the custom table"
                    }
                },
                "required": ["table_uuid"]
            }
        })
    ]
}

pub(super) async fn execute(
    db: &sea_orm::DatabaseConnection,
    context: &RequestContext,
    name: &str,
    arguments: &Value,
) -> Result<Value, AppError> {
    match name {
        "list_tables" => {
            let tables = custom_tables::Entity::find()
                .order_by_asc(custom_tables::Column::plural_name)
                .all(db)
                .await?;

            let visible = tables.into_iter()
                .filter(|table| can_read_table(context, table.uuid))
                .map(|table| json!({
                    "uuid": table.uuid,
                    "name": table.plural_name,
                    "singular_name": table.singular_name,
                    "slug": table.slug,
                    "symbol": table.symbol
                }))
                .collect::<Vec<_>>();
            let count = visible.len();
            Ok(json!({ "tables": visible, "count": count }))
        }
        "get_table_schema" => {
            let table_uuid = arguments.get("table_uuid")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::Validation("table_uuid is required".into()))?
                .parse::<Uuid>()
                .map_err(|_| AppError::Validation("table_uuid must be a valid UUID".into()))?;

            if !can_read_table(context, table_uuid) {
                return Err(AppError::Validation("You do not have permission to read this table".into()));
            }

            let table = custom_tables::Entity::find_by_id(table_uuid)
                .one(db)
                .await?
                .ok_or_else(|| AppError::Validation(format!("Table {table_uuid} not found")))?;

            let fields = crate::entities::custom_table_fields::Entity::find()
                .filter(crate::entities::custom_table_fields::Column::TableUuid.eq(table_uuid))
                .order_by_asc(crate::entities::custom_table_fields::Column::created_at)
                .all(db)
                .await?;

            let fields = fields.into_iter().map(|field| json!({
                "uuid": field.uuid,
                "name": field.name,
                "normalized_name": field.normalized_name,
                "type": field.r#type,
                "is_unique": field.is_unique,
                "is_required": field.is_required,
                "props": field.props
            })).collect::<Vec<_>>();

            Ok(json!({
                "table": {
                    "uuid": table.uuid,
                    "name": table.plural_name,
                    "singular_name": table.singular_name,
                    "slug": table.slug,
                    "symbol": table.symbol
                },
                "fields": fields
            }))
        }
        _ => Err(AppError::Validation(format!("Unknown table tool: {name}"))),
    }
}

use sea_orm::ColumnTrait;
