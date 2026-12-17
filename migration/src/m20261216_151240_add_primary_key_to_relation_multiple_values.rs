
use sea_orm_migration::prelude::*;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261216_151240_add_primary_key_to_relation_multiple_values"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                r#"
                ALTER TABLE relation_multiple_values
                ADD CONSTRAINT pk_relation_multiple_values
                PRIMARY KEY (
                    field_uuid,
                    source_record_id,
                    related_record_id
                );
                "#,
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                r#"
                ALTER TABLE relation_multiple_values
                DROP CONSTRAINT pk_relation_multiple_values;

                CREATE UNIQUE INDEX idx_relation_multiple_values_source
                ON relation_multiple_values (
                    field_uuid,
                    source_record_id,
                    related_record_id
                );
                "#,
            )
            .await?;

        Ok(())
    }
}
