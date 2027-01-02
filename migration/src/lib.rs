pub use sea_orm_migration::prelude::*;

mod m20260908_100222_create_users;
mod m20260908_112921_add_password_hash_to_users;
mod m20260908_120927_create_sessions;
mod m20260908_141942_update_user_for_connexion_system;
mod m20261104_002005_create_table_system;
mod m20261104_145922_hash_session_tokens;
mod m20261201_232000_add_relation_metadata_to_custom_tables;
mod m20261202_021000_add_relation_multiple_values;
mod m20261202_214300_create_custom_table_views;
mod m20261216_145750_create_user_roles;
mod m20261216_145823_create_table_roles;
mod m20261216_150053_rename_user_roles_to_roles;
mod m20261216_151240_add_primary_key_to_relation_multiple_values;
mod m20261216_195448_set_table_roles_record_filters_as_nullable;
mod m20261219_171753_create_portal_access;
mod m20261219_180000_create_portal_sessions_and_observations;
mod m20261219_190000_create_portal_record_access;
mod m20261219_200000_add_identity_fields_to_portal_access;
mod m20261220_100000_create_constants;
mod m20261221_135002_add_table_uuid_to_role;
mod m20261222_210000_create_dashboard_sheets;
mod m20261223_100000_add_hidden_to_dashboard_searches;
mod m20261223_110000_move_hidden_to_dashboard_calculations;
mod m20261225_120000_create_imported_custom_tables;
mod m20261225_130000_refactor_module_imports;
mod m20261225_140000_add_created_at_to_module_imports;
mod m20261225_150000_add_result_to_module_imports;
mod m20261225_160000_create_navigation;
mod m20261225_170000_create_query_field_statistics;
mod m20261226_000000_fix_query_field_statistics_table_scope;
mod m20261226_010000_add_depth_and_cascades_to_query_field_statistics;
mod m20261227_120000_create_pdf_documents;
mod m20261228_000000_create_pdf_projection_mappings;
mod m20261228_010000_create_module_imported_assets;
mod m20261228_020000_create_module_imported_navigation_assets;
mod m20261228_030000_create_module_imported_portal_accesses;
mod m20261229_000000_create_custom_table_saved_views;
mod m20261229_010000_create_write_field_statistics;
mod m20270101_000001_create_integration_settings;
mod m20270101_010000_create_ai_conversations;
mod m20270101_010100_create_ai_messages;
mod m20270101_010200_create_ai_generations;
mod m20270101_010300_create_ai_tool_calls;
mod m20270101_010400_add_ai_prefix_to_tables;
mod m20270101_020000_create_ai_provider_connections;
mod m20270101_030000_create_mail_index;
mod m20270101_040000_add_mail_search_indexes;
mod m20270101_050000_add_mail_sync_account_lock;
mod m20270101_060000_create_mail_oauth_states;
mod m20270101_070000_create_files;
mod m20270102_000000_add_mail_sync_heartbeat;
mod m20270102_010000_add_mail_sync_estimates;
mod m20270102_020000_add_mail_content_progress;
mod m20270102_030000_create_mail_drafts;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20260908_100222_create_users::Migration),
            Box::new(m20260908_112921_add_password_hash_to_users::Migration),
            Box::new(m20260908_120927_create_sessions::Migration),
            Box::new(m20260908_141942_update_user_for_connexion_system::Migration),
            Box::new(m20261104_002005_create_table_system::Migration),
            Box::new(m20261104_145922_hash_session_tokens::Migration),
            Box::new(m20261201_232000_add_relation_metadata_to_custom_tables::Migration),
            Box::new(m20261202_021000_add_relation_multiple_values::Migration),
            Box::new(m20261202_214300_create_custom_table_views::Migration),
            Box::new(m20261216_145750_create_user_roles::Migration),
            Box::new(m20261216_145823_create_table_roles::Migration),
            Box::new(m20261216_150053_rename_user_roles_to_roles::Migration),
            Box::new(m20261216_151240_add_primary_key_to_relation_multiple_values::Migration),
            Box::new(m20261216_195448_set_table_roles_record_filters_as_nullable::Migration),
            Box::new(m20261219_171753_create_portal_access::Migration),
            Box::new(m20261219_180000_create_portal_sessions_and_observations::Migration),
            Box::new(m20261219_190000_create_portal_record_access::Migration),
            Box::new(m20261219_200000_add_identity_fields_to_portal_access::Migration),
            Box::new(m20261220_100000_create_constants::Migration),
            Box::new(m20261221_135002_add_table_uuid_to_role::Migration),
            Box::new(m20261222_210000_create_dashboard_sheets::Migration),
            Box::new(m20261223_100000_add_hidden_to_dashboard_searches::Migration),
            Box::new(m20261223_110000_move_hidden_to_dashboard_calculations::Migration),
            Box::new(m20261225_120000_create_imported_custom_tables::Migration),
            Box::new(m20261225_130000_refactor_module_imports::Migration),
            Box::new(m20261225_140000_add_created_at_to_module_imports::Migration),
            Box::new(m20261225_150000_add_result_to_module_imports::Migration),
            Box::new(m20261225_160000_create_navigation::Migration),
            Box::new(m20261225_170000_create_query_field_statistics::Migration),
            Box::new(m20261226_000000_fix_query_field_statistics_table_scope::Migration),
            Box::new(m20261226_010000_add_depth_and_cascades_to_query_field_statistics::Migration),
            Box::new(m20261227_120000_create_pdf_documents::Migration),
            Box::new(m20261228_000000_create_pdf_projection_mappings::Migration),
            Box::new(m20261228_010000_create_module_imported_assets::Migration),
            Box::new(m20261228_020000_create_module_imported_navigation_assets::Migration),
            Box::new(m20261228_030000_create_module_imported_portal_accesses::Migration),
            Box::new(m20261229_000000_create_custom_table_saved_views::Migration),
            Box::new(m20261229_010000_create_write_field_statistics::Migration),
            Box::new(m20270101_000001_create_integration_settings::Migration),
            Box::new(m20270101_010000_create_ai_conversations::Migration),
            Box::new(m20270101_010100_create_ai_messages::Migration),
            Box::new(m20270101_010200_create_ai_generations::Migration),
            Box::new(m20270101_010300_create_ai_tool_calls::Migration),
            Box::new(m20270101_010400_add_ai_prefix_to_tables::Migration),
            Box::new(m20270101_020000_create_ai_provider_connections::Migration),
            Box::new(m20270101_030000_create_mail_index::Migration),
            Box::new(m20270101_040000_add_mail_search_indexes::Migration),
            Box::new(m20270101_050000_add_mail_sync_account_lock::Migration),
            Box::new(m20270101_060000_create_mail_oauth_states::Migration),
            Box::new(m20270101_070000_create_files::Migration),
            Box::new(m20270102_000000_add_mail_sync_heartbeat::Migration),
            Box::new(m20270102_010000_add_mail_sync_estimates::Migration),
            Box::new(m20270102_020000_add_mail_content_progress::Migration),
            Box::new(m20270102_030000_create_mail_drafts::Migration),
        ]
    }
}
