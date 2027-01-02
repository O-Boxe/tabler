//! Local search over the indexed mail store. All queries are scoped to one account.
use std::collections::HashMap;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{DateTime, FixedOffset};
use sea_orm::{
    sea_query::{Expr, Order},
    ColumnTrait, DatabaseConnection, DbBackend, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
    QueryTrait, Value,
};
use uuid::Uuid;

use crate::{
    entities::{mail_folders, mail_message_folders, mail_messages, mail_participants},
    mail::types::{MailAddress, MailMessagePage, MailMessageQuery, MailMessageSummary},
};

#[derive(Clone)]
pub struct MailSearchService {
    db: DatabaseConnection,
}

impl MailSearchService {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// Search local indexed messages. A mandatory account UUID prevents accidental
    /// cross-account results; callers must authorize account access before calling.
    pub async fn search(
        &self,
        account_uuid: Uuid,
        mut query: MailMessageQuery,
    ) -> Result<MailMessagePage, sea_orm::DbErr> {
        let limit = query.limit.unwrap_or(30).clamp(1, 100) as usize;
        let mut statement = mail_messages::Entity::find()
            .filter(mail_messages::Column::AccountUuid.eq(account_uuid));

        if query.unread_only {
            statement = statement.filter(mail_messages::Column::IsRead.eq(false));
        }
        if query.starred_only {
            statement = statement.filter(mail_messages::Column::IsStarred.eq(true));
        }
        if query.important_only {
            statement = statement.filter(mail_messages::Column::IsImportant.eq(true));
        }
        if let Some(has_attachments) = query.has_attachments {
            statement = statement.filter(mail_messages::Column::HasAttachments.eq(has_attachments));
        }

        if let Some(folder_id) = query.folder_id.take().filter(|v| !v.trim().is_empty()) {
            statement = statement.filter(Expr::cust_with_values(
                "(uuid IN (SELECT mmf.message_uuid FROM mail_message_folders mmf INNER JOIN mail_folders mf ON mf.uuid = mmf.folder_uuid WHERE mf.account_uuid = ? AND mf.provider_folder_id = ?))",
                [Value::from(account_uuid), Value::from(folder_id)],
            ));
        }

        if let Some(search) = query.search.take().filter(|v| !v.trim().is_empty()) {
            let term = search.trim().to_lowercase();
            let pattern = format!("%{term}%");
            statement = statement.filter(Expr::cust_with_values(
                "(search_vector @@ plainto_tsquery('simple', ?) OR lower(coalesce(subject, '')) LIKE ? OR lower(coalesce(from_address, '')) LIKE ? OR lower(coalesce(from_name, '')) LIKE ?)",
                [Value::from(term), Value::from(pattern.clone()), Value::from(pattern.clone()), Value::from(pattern)],
            ));
        }

        if let Some(from) = query.from.take().filter(|v| !v.trim().is_empty()) {
            let pattern = format!("%{}%", from.trim().to_lowercase());
            statement = statement.filter(Expr::cust_with_values(
                "(lower(coalesce(from_address, '')) LIKE ? OR lower(coalesce(from_name, '')) LIKE ?)",
                [Value::from(pattern.clone()), Value::from(pattern)],
            ));
        }

        if let Some(participant) = query.participant.take().filter(|v| !v.trim().is_empty()) {
            let pattern = format!("%{}%", participant.trim().to_lowercase());
            statement = statement.filter(Expr::cust_with_values(
                "uuid IN (SELECT mp.message_uuid FROM mail_participants mp WHERE mp.normalized_email LIKE ? OR lower(coalesce(mp.name, '')) LIKE ?)",
                [Value::from(pattern.clone()), Value::from(pattern)],
            ));
        }

        if let Some(to) = query.to.take().filter(|v| !v.trim().is_empty()) {
            let pattern = format!("%{}%", to.trim().to_lowercase());
            statement = statement.filter(Expr::cust_with_values(
                "uuid IN (SELECT mp.message_uuid FROM mail_participants mp WHERE mp.role IN ('to', 'cc', 'bcc') AND (mp.normalized_email LIKE ? OR lower(coalesce(mp.name, '')) LIKE ?))",
                [Value::from(pattern.clone()), Value::from(pattern)],
            ));
        }

        if let Some(after) = query.after.as_deref() {
            let date = parse_date(after)?;
            statement = statement.filter(Expr::cust_with_values(
                "COALESCE(received_at, created_at) >= ?",
                [Value::from(date)],
            ));
        }
        if let Some(before) = query.before.as_deref() {
            let date = parse_date(before)?;
            statement = statement.filter(Expr::cust_with_values(
                "COALESCE(received_at, created_at) <= ?",
                [Value::from(date)],
            ));
        }

        if let Some(token) = query.page_token.as_deref() {
            let (timestamp, uuid) = decode_cursor(token)?;
            // Keep the keyset cursor predicate explicit instead of comparing
            // anonymous SQL row constructors. This is equivalent to ordering by
            // (COALESCE(received_at, created_at), uuid) DESC.
            statement = statement.filter(Expr::cust_with_values(
                "(COALESCE(received_at, created_at) < ? OR (COALESCE(received_at, created_at) = ? AND uuid < ?))",
                [
                    Value::from(timestamp),
                    Value::from(timestamp),
                    Value::from(uuid),
                ],
            ));
        }

        let statement = statement
            .order_by(Expr::cust("COALESCE(received_at, created_at)"), Order::Desc)
            .order_by_desc(mail_messages::Column::Uuid)
            .limit((limit + 1) as u64);

        // Keep the generated SQL in logs so PostgreSQL syntax errors can be
        // diagnosed against the exact statement (bound values remain separate).
        let sql = statement.build(DbBackend::Postgres);
        tracing::debug!(target: "mail::search", sql = %sql.sql, "Executing local mail search");

        let mut rows = statement.all(&self.db).await?;

        let has_more = rows.len() > limit;
        if has_more {
            rows.truncate(limit);
        }
        let next_page_token = if has_more {
            rows.last().and_then(|row| encode_cursor(row.received_at.as_ref().unwrap_or(&row.created_at), row.uuid))
        } else {
            None
        };

        let ids: Vec<Uuid> = rows.iter().map(|row| row.uuid).collect();
        let participants = if ids.is_empty() {
            Vec::new()
        } else {
            mail_participants::Entity::find()
                .filter(mail_participants::Column::MessageUuid.is_in(ids.clone()))
                .all(&self.db)
                .await?
        };
        let mut recipients: HashMap<Uuid, Vec<MailAddress>> = HashMap::new();
        for participant in participants {
            if matches!(participant.role.as_str(), "to" | "cc" | "bcc") {
                recipients.entry(participant.message_uuid).or_default().push(MailAddress {
                    name: participant.name,
                    email: participant.email,
                });
            }
        }

        let message_folders = if ids.is_empty() {
            Vec::new()
        } else {
            mail_message_folders::Entity::find()
                .filter(mail_message_folders::Column::MessageUuid.is_in(ids.clone()))
                .all(&self.db)
                .await?
        };
        let folder_uuids: Vec<Uuid> = message_folders.iter().map(|link| link.folder_uuid).collect();
        let folders = if folder_uuids.is_empty() {
            Vec::new()
        } else {
            mail_folders::Entity::find()
                .filter(mail_folders::Column::Uuid.is_in(folder_uuids))
                .all(&self.db)
                .await?
        };
        let folder_ids: HashMap<Uuid, String> = folders.into_iter()
            .map(|folder| (folder.uuid, folder.provider_folder_id))
            .collect();
        let mut message_folder_ids: HashMap<Uuid, String> = HashMap::new();
        for link in message_folders {
            if let Some(folder_id) = folder_ids.get(&link.folder_uuid) {
                message_folder_ids.entry(link.message_uuid).or_insert_with(|| folder_id.clone());
            }
        }

        let items = rows.into_iter().map(|row| {
            let received_at = row.received_at.as_ref().map(|date| date.to_rfc3339());
            MailMessageSummary {
                id: row.provider_message_id,
                thread_id: row.provider_thread_id,
                folder_id: message_folder_ids.remove(&row.uuid),
                subject: row.subject,
                from: row.from_address.map(|email| MailAddress { name: row.from_name, email }),
                to: recipients.remove(&row.uuid).unwrap_or_default(),
                received_at,
                snippet: row.snippet,
                is_read: row.is_read,
                is_starred: row.is_starred,
                has_attachments: row.has_attachments,
            }
        }).collect();

        Ok(MailMessagePage {
            items,
            next_page_token,
            total_estimate: None,
        })
    }
}

fn parse_date(value: &str) -> Result<DateTime<FixedOffset>, sea_orm::DbErr> {
    DateTime::parse_from_rfc3339(value).map_err(|_| {
        sea_orm::DbErr::Custom(format!("Invalid mail search date '{value}'; expected RFC3339"))
    })
}

fn encode_cursor(date: &DateTime<FixedOffset>, uuid: Uuid) -> Option<String> {
    Some(URL_SAFE_NO_PAD.encode(format!("{}\n{}", date.to_rfc3339(), uuid)))
}

fn decode_cursor(token: &str) -> Result<(DateTime<FixedOffset>, Uuid), sea_orm::DbErr> {
    let decoded = URL_SAFE_NO_PAD.decode(token).map_err(|_| {
        sea_orm::DbErr::Custom("Invalid mail pagination token".into())
    })?;
    let value = String::from_utf8(decoded).map_err(|_| {
        sea_orm::DbErr::Custom("Invalid mail pagination token".into())
    })?;
    let (date, uuid) = value.split_once('\n').ok_or_else(|| {
        sea_orm::DbErr::Custom("Invalid mail pagination token".into())
    })?;
    let date = parse_date(date)?;
    let uuid = Uuid::parse_str(uuid).map_err(|_| {
        sea_orm::DbErr::Custom("Invalid mail pagination token".into())
    })?;
    Ok((date, uuid))
}
