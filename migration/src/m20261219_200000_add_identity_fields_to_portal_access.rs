use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                r#"
                ALTER TABLE portal_access
                    ADD COLUMN firstname_field_uuid UUID NOT NULL,
                    ADD COLUMN lastname_field_uuid UUID NOT NULL,
                    ADD COLUMN email_field_uuid UUID NOT NULL;

                ALTER TABLE portal_access
                    ADD CONSTRAINT fk_portal_access_firstname_field
                        FOREIGN KEY (firstname_field_uuid)
                        REFERENCES custom_table_fields (uuid)
                        ON DELETE CASCADE ON UPDATE CASCADE,
                    ADD CONSTRAINT fk_portal_access_lastname_field
                        FOREIGN KEY (lastname_field_uuid)
                        REFERENCES custom_table_fields (uuid)
                        ON DELETE CASCADE ON UPDATE CASCADE,
                    ADD CONSTRAINT fk_portal_access_email_field
                        FOREIGN KEY (email_field_uuid)
                        REFERENCES custom_table_fields (uuid)
                        ON DELETE CASCADE ON UPDATE CASCADE;
                "#,
            )
            .await
            .map(|_| ())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                r#"
                ALTER TABLE portal_access
                    DROP CONSTRAINT fk_portal_access_firstname_field,
                    DROP CONSTRAINT fk_portal_access_lastname_field,
                    DROP CONSTRAINT fk_portal_access_email_field;

                ALTER TABLE portal_access
                    DROP COLUMN firstname_field_uuid,
                    DROP COLUMN lastname_field_uuid,
                    DROP COLUMN email_field_uuid;
                "#,
            )
            .await
            .map(|_| ())
    }
}
