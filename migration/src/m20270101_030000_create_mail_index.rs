use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared(r#"
            CREATE EXTENSION IF NOT EXISTS pg_trgm;

            CREATE TABLE mail_accounts (
                uuid UUID PRIMARY KEY,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                provider_id VARCHAR(80) NOT NULL,
                name VARCHAR(160) NOT NULL,
                email VARCHAR(320) NOT NULL,
                encrypted_credentials TEXT NOT NULL,
                config JSONB NOT NULL DEFAULT '{}'::jsonb,
                status VARCHAR(32) NOT NULL DEFAULT 'pending',
                last_error TEXT,
                last_synced_at TIMESTAMPTZ,
                created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            CREATE INDEX idx_mail_accounts_user ON mail_accounts(user_id, created_at DESC);
            CREATE INDEX idx_mail_accounts_provider ON mail_accounts(provider_id);

            CREATE TABLE mail_folders (
                uuid UUID PRIMARY KEY,
                account_uuid UUID NOT NULL REFERENCES mail_accounts(uuid) ON DELETE CASCADE,
                provider_folder_id TEXT NOT NULL,
                name TEXT NOT NULL,
                path TEXT,
                kind VARCHAR(40),
                unread_count BIGINT,
                total_count BIGINT,
                attributes JSONB NOT NULL DEFAULT '{}'::jsonb,
                created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
                UNIQUE(account_uuid, provider_folder_id)
            );
            CREATE INDEX idx_mail_folders_account ON mail_folders(account_uuid);

            CREATE TABLE mail_messages (
                uuid UUID PRIMARY KEY,
                account_uuid UUID NOT NULL REFERENCES mail_accounts(uuid) ON DELETE CASCADE,
                provider_message_id TEXT NOT NULL,
                provider_thread_id TEXT,
                internet_message_id TEXT,
                subject TEXT,
                from_name TEXT,
                from_address TEXT,
                body_text TEXT,
                body_html TEXT,
                snippet TEXT,
                received_at TIMESTAMPTZ,
                sent_at TIMESTAMPTZ,
                is_read BOOLEAN NOT NULL DEFAULT FALSE,
                is_starred BOOLEAN NOT NULL DEFAULT FALSE,
                is_important BOOLEAN NOT NULL DEFAULT FALSE,
                has_attachments BOOLEAN NOT NULL DEFAULT FALSE,
                headers JSONB NOT NULL DEFAULT '{}'::jsonb,
                search_vector TSVECTOR GENERATED ALWAYS AS (
                    setweight(to_tsvector('simple', coalesce(subject, '')), 'A') ||
                    setweight(to_tsvector('simple', coalesce(from_name, '') || ' ' || coalesce(from_address, '')), 'B') ||
                    setweight(to_tsvector('simple', coalesce(body_text, '')), 'C')
                ) STORED,
                indexed_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
                created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
                UNIQUE(account_uuid, provider_message_id)
            );
            CREATE INDEX idx_mail_messages_account_received ON mail_messages(account_uuid, received_at DESC, uuid DESC);
            CREATE INDEX idx_mail_messages_thread ON mail_messages(account_uuid, provider_thread_id);
            CREATE INDEX idx_mail_messages_unread ON mail_messages(account_uuid, is_read, received_at DESC);
            CREATE INDEX idx_mail_messages_search ON mail_messages USING GIN(search_vector);
            CREATE INDEX idx_mail_messages_internet_id ON mail_messages(internet_message_id);
            CREATE INDEX idx_mail_messages_subject_trgm ON mail_messages USING GIN (lower(coalesce(subject, '')) gin_trgm_ops);
            CREATE INDEX idx_mail_messages_from_address_trgm ON mail_messages USING GIN (lower(coalesce(from_address, '')) gin_trgm_ops);
            CREATE INDEX idx_mail_messages_from_name_trgm ON mail_messages USING GIN (lower(coalesce(from_name, '')) gin_trgm_ops);

            CREATE TABLE mail_message_folders (
                message_uuid UUID NOT NULL REFERENCES mail_messages(uuid) ON DELETE CASCADE,
                folder_uuid UUID NOT NULL REFERENCES mail_folders(uuid) ON DELETE CASCADE,
                PRIMARY KEY(message_uuid, folder_uuid)
            );
            CREATE INDEX idx_mail_message_folders_folder ON mail_message_folders(folder_uuid, message_uuid);

            CREATE TABLE mail_participants (
                uuid UUID PRIMARY KEY,
                message_uuid UUID NOT NULL REFERENCES mail_messages(uuid) ON DELETE CASCADE,
                role VARCHAR(16) NOT NULL,
                email VARCHAR(320) NOT NULL,
                name TEXT,
                normalized_email VARCHAR(320) NOT NULL,
                CHECK (role IN ('from', 'to', 'cc', 'bcc', 'reply_to'))
            );
            CREATE INDEX idx_mail_participants_email ON mail_participants(normalized_email, message_uuid);
            CREATE INDEX idx_mail_participants_email_trgm ON mail_participants USING GIN (normalized_email gin_trgm_ops);
            CREATE INDEX idx_mail_participants_name_trgm ON mail_participants USING GIN (lower(coalesce(name, '')) gin_trgm_ops);
            CREATE INDEX idx_mail_participants_message ON mail_participants(message_uuid);

            CREATE TABLE mail_attachments (
                uuid UUID PRIMARY KEY,
                message_uuid UUID NOT NULL REFERENCES mail_messages(uuid) ON DELETE CASCADE,
                provider_attachment_id TEXT,
                filename TEXT NOT NULL,
                mime_type VARCHAR(255),
                size_bytes BIGINT,
                storage_key TEXT,
                content_id TEXT,
                is_inline BOOLEAN NOT NULL DEFAULT FALSE,
                metadata JSONB NOT NULL DEFAULT '{}'::jsonb
            );
            CREATE INDEX idx_mail_attachments_message ON mail_attachments(message_uuid);

            CREATE TABLE mail_sync_states (
                uuid UUID PRIMARY KEY,
                account_uuid UUID NOT NULL REFERENCES mail_accounts(uuid) ON DELETE CASCADE,
                folder_uuid UUID REFERENCES mail_folders(uuid) ON DELETE CASCADE,
                cursor TEXT,
                history_cursor TEXT,
                uid_validity BIGINT,
                uid_next BIGINT,
                status VARCHAR(24) NOT NULL DEFAULT 'idle',
                last_started_at TIMESTAMPTZ,
                last_success_at TIMESTAMPTZ,
                last_error TEXT,
                updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
                UNIQUE(account_uuid, folder_uuid)
            );
            CREATE INDEX idx_mail_sync_states_account ON mail_sync_states(account_uuid);
        "#).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            DROP TABLE IF EXISTS mail_sync_states;
            DROP TABLE IF EXISTS mail_attachments;
            DROP TABLE IF EXISTS mail_participants;
            DROP TABLE IF EXISTS mail_message_folders;
            DROP TABLE IF EXISTS mail_messages;
            DROP TABLE IF EXISTS mail_folders;
            DROP TABLE IF EXISTS mail_accounts;
        "#).await?;
        Ok(())
    }
}
