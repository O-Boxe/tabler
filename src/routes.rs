use axum::middleware;
use axum::routing::{delete, get, post, put};
use axum::{extract::State, Json, Router};

use crate::ai::conversations::handler as ai_conversations;
use crate::auth::handler::{get_session, login, logout, refresh};
use crate::constants::handler::{
    create_constant, create_group, delete_constant, delete_group, get_constants, get_groups,
    set_values, update_props,
};
use crate::custom_tables::saved_views_handler::{list_saved_views, get_saved_view, create_saved_view, update_saved_view, delete_saved_view};
use crate::custom_tables::handler::{
    clear_custom_field_values, clear_custom_table_records, create_custom_field, duplicate_custom_table,
    get_custom_table_filter_statistics, get_custom_table_write_statistics,
    create_custom_table, create_custom_table_record, create_custom_table_view, delete_custom_field,
    delete_custom_table, delete_custom_table_record, delete_custom_table_view,
    execute_custom_table_import, export_custom_table_csv, get_custom_table,
    get_custom_table_fields, get_custom_table_record, get_custom_table_records, project_custom_table_record,
    get_custom_table_view, get_custom_table_views, get_custom_tables, preview_custom_table_import,
    update_custom_field, update_custom_table, update_custom_table_record,
    update_custom_table_relation_metadata, update_custom_table_view,
};
use crate::dashboard::handler::{
    create_row, create_sheet, create_widget, delete_row, delete_sheet, delete_widget, get_sheet,
    count_dashboard_search, get_widget, list_rows, list_sheets, list_widgets, move_widget, test_widget, update_row, update_sheet, update_widget,
};
use crate::portal_access::handler::{
    create_portal_access, delete_portal_access, get_portal_access, get_portal_accesses,
    update_portal_access,
};
use crate::portal_auth::handler::{create_password, invite_record};
use crate::roles::handler::{create_role, delete_role, get_role, get_roles, update_role};
use crate::state::AppState;
use crate::pdf::handler::{
    preview_pdf_document, render_pdf_document, list_pdf_documents, get_pdf_document,
    create_pdf_document, update_pdf_document, delete_pdf_document,
};
use crate::pdf::projection_mapping_handler::{
    list_pdf_projection_mappings, get_pdf_projection_mapping, create_pdf_projection_mapping,
    update_pdf_projection_mapping, delete_pdf_projection_mapping,
};
use crate::modules::handler::{execute_module_import, get_module_import, get_module_imports, preview_module_import, test_module_import};
use crate::navigation::handler::{
    create_navigation_group, delete_navigation_group, hide_custom_table,
    list_hidden_custom_tables, list_navigation_group_sheets, list_navigation_group_tables,
    list_navigation_groups, move_custom_table_to_group, move_dashboard_sheet_to_group,
    show_custom_table, unlink_custom_table_from_group, unlink_dashboard_sheet_from_group,
    update_navigation_group,
};
use crate::users::handler::{create_user, delete_user, get_user, get_users, update_user};

pub fn create_routes(state: AppState) -> Router<AppState> {
    let public_routes = Router::new()
        .route("/", get(root))
        .route("/health", get(health))
        .route("/auth/login", post(login))
        .route("/auth/refresh", post(refresh))
        .route("/portal-auth/password", post(create_password))
        .route("/users", post(create_user));

    let private_routes = Router::new()
        .route("/files", post(crate::files::handler::upload_file).layer(axum::extract::DefaultBodyLimit::max(26 * 1024 * 1024)))
        .route("/files/{uuid}", get(crate::files::handler::get_file).delete(crate::files::handler::delete_file))
        .route("/files/{uuid}/download", get(crate::files::handler::download_file))
        .route("/mail/oauth/google/start", get(crate::mail::oauth_handler::start_google))
        .route("/mail/oauth/google/callback", get(crate::mail::oauth_handler::complete_google))
        .route("/mail/oauth/outlook/start", get(crate::mail::outlook_oauth_handler::start))
        .route("/mail/oauth/outlook/callback", get(crate::mail::outlook_oauth_handler::complete))
        .route("/mail/accounts", get(crate::mail::accounts_handler::list_accounts).post(crate::mail::accounts_handler::create_account))
        .route("/mail/accounts/{uuid}", get(crate::mail::accounts_handler::get_account).delete(crate::mail::accounts_handler::delete_account))
        .route("/mail/accounts/{uuid}/credentials", put(crate::mail::accounts_handler::update_credentials))
        .route("/mail/providers", get(crate::mail::accounts_handler::list_providers))
        .route("/mail/accounts/{uuid}/test", post(crate::mail::accounts_handler::test_account))
        .route("/mail/accounts/{uuid}/folders", get(crate::mail::accounts_handler::list_account_folders))
        .route("/mail/accounts/{uuid}/messages", get(crate::mail::accounts_handler::list_account_messages))
        .route("/mail/accounts/{uuid}/messages/send", post(crate::mail::accounts_handler::send_account_message))
        .route("/mail/accounts/{uuid}/drafts", get(crate::mail::accounts_handler::list_account_drafts).post(crate::mail::accounts_handler::create_account_draft))
        .route("/mail/accounts/{account_uuid}/drafts/{draft_uuid}", get(crate::mail::accounts_handler::get_account_draft).put(crate::mail::accounts_handler::update_account_draft).delete(crate::mail::accounts_handler::delete_account_draft))
        .route("/mail/accounts/{account_uuid}/drafts/{draft_uuid}/send", post(crate::mail::accounts_handler::send_account_draft))
        .route("/mail/accounts/{uuid}/messages/{message_id}", get(crate::mail::accounts_handler::get_account_message))
        .route("/mail/accounts/{uuid}/threads/{thread_id}", get(crate::mail::accounts_handler::get_account_thread))
        .route("/mail/accounts/{uuid}/messages/{message_id}/read", put(crate::mail::accounts_handler::set_account_message_read))
        .route("/mail/accounts/{uuid}/messages/{message_id}/starred", put(crate::mail::accounts_handler::set_account_message_starred))
        .route("/mail/accounts/{uuid}/messages/{message_id}/move", post(crate::mail::accounts_handler::move_account_message))
        .route("/mail/accounts/{uuid}/messages/{message_id}/trash", post(crate::mail::accounts_handler::trash_account_message))
        .route("/mail/accounts/{uuid}/messages/{message_id}/attachments/{attachment_id}", get(crate::mail::accounts_handler::download_account_attachment))
        .route("/mail/accounts/{uuid}/sync", get(crate::mail::accounts_handler::get_sync_status).post(crate::mail::accounts_handler::sync_account))
        .route("/ai/tools", get(ai_conversations::list_tools))
        .route("/ai/providers", get(ai_conversations::list_providers))
        .route("/ai/providers/{provider_id}/models", get(ai_conversations::list_provider_models))
        .route("/ai/conversations", get(ai_conversations::list).post(ai_conversations::create))
        .route("/ai/conversations/{uuid}", get(ai_conversations::get).patch(ai_conversations::update).delete(ai_conversations::delete))
        .route("/ai/conversations/{uuid}/messages/stream", post(ai_conversations::stream_message))
        .route("/ai/conversations/{uuid}/messages", get(ai_conversations::list_messages).post(ai_conversations::create_message))
        .route("/ai/conversations/{uuid}/messages/{message_uuid}/regenerate/stream", post(ai_conversations::stream_regenerate_message))
        .route("/ai/conversations/{uuid}/messages/{message_uuid}/regenerate", post(ai_conversations::regenerate_message))
        .route("/ai/conversations/{uuid}/approvals", get(ai_conversations::list_tool_approvals))
        .route("/ai/conversations/{uuid}/approvals/{approval_uuid}", post(ai_conversations::resolve_tool_approval))
        .route("/ai/conversations/{uuid}/cancel", post(ai_conversations::cancel_generation))
        .route("/ai/conversations/{uuid}/generations", get(ai_conversations::list_generations))
        .route("/pdf/documents", get(list_pdf_documents).post(create_pdf_document))
        .route("/pdf/documents/{uuid}", get(get_pdf_document).put(update_pdf_document).delete(delete_pdf_document))
        .route("/pdf/projection-mappings", get(list_pdf_projection_mappings).post(create_pdf_projection_mapping))
        .route("/pdf/projection-mappings/{uuid}", get(get_pdf_projection_mapping).put(update_pdf_projection_mapping).delete(delete_pdf_projection_mapping))
        .route("/pdf/preview", post(preview_pdf_document))
        .route("/pdf", post(render_pdf_document))
        .route("/navigation/groups", get(list_navigation_groups).post(create_navigation_group))
        .route("/navigation/groups/{group_uuid}", put(update_navigation_group).delete(delete_navigation_group))
        .route("/navigation/hidden-tables", get(list_hidden_custom_tables))
        .route("/navigation/tables/{table_uuid}/hide", post(hide_custom_table))
        .route("/navigation/tables/{table_uuid}/show", delete(show_custom_table))
        .route("/navigation/groups/{group_uuid}/tables", get(list_navigation_group_tables))
        .route("/navigation/tables/{table_uuid}/move", put(move_custom_table_to_group))
        .route("/navigation/groups/{group_uuid}/tables/{table_uuid}", delete(unlink_custom_table_from_group))
        .route("/navigation/groups/{group_uuid}/sheets", get(list_navigation_group_sheets))
        .route("/navigation/sheets/{sheet_uuid}/move", put(move_dashboard_sheet_to_group))
        .route("/navigation/groups/{group_uuid}/sheets/{sheet_uuid}", delete(unlink_dashboard_sheet_from_group))
        .route("/modules/imports", get(get_module_imports))
        .route("/modules/imports/{uuid}", get(get_module_import))
        .route("/modules/imports/preview", post(preview_module_import))
        .route("/modules/imports/test", post(test_module_import))
        .route("/modules/imports/execute", post(execute_module_import))
        .route("/constant-groups", get(get_groups).post(create_group))
        .route("/constant-groups/{uuid}", delete(delete_group))
        .route("/constants", get(get_constants).post(create_constant))
        .route("/constants/values", put(set_values))
        .route("/constants/{uuid}/props", put(update_props))
        .route("/constants/{uuid}", delete(delete_constant))
        .route("/users", get(get_users))
        .route(
            "/users/{id}",
            get(get_user).put(update_user).delete(delete_user),
        )
        .route("/auth/account", delete(delete_user))
        .route("/auth/session", get(get_session))
        .route("/auth/logout", post(logout))
        .route("/roles", get(get_roles).post(create_role))
        .route(
            "/roles/{uuid}",
            get(get_role).put(update_role).delete(delete_role),
        )
        .route("/dashboard/sheets", get(list_sheets).post(create_sheet))
        .route(
            "/dashboard/sheets/{sheet_id}",
            get(get_sheet).put(update_sheet).delete(delete_sheet),
        )
        .route(
            "/dashboard/sheets/{sheet_id}/rows",
            get(list_rows).post(create_row),
        )
        .route(
            "/dashboard/rows/{row_id}",
            put(update_row).delete(delete_row),
        )
        .route(
            "/dashboard/rows/{row_id}/widgets",
            get(list_widgets).post(create_widget),
        )
        .route(
            "/dashboard/searches/{search_id}/count",
            get(count_dashboard_search),
        )
        .route(
            "/dashboard/widgets/{widget_id}/move",
            post(move_widget),
        )
        .route(
            "/dashboard/widgets/{widget_id}/test",
            post(test_widget),
        )
        .route(
            "/dashboard/widgets/{widget_id}",
            get(get_widget).put(update_widget).delete(delete_widget),
        )
        .route(
            "/portal-access",
            get(get_portal_accesses).post(create_portal_access),
        )
        .route(
            "/portal-access/{uuid}",
            get(get_portal_access)
                .put(update_portal_access)
                .delete(delete_portal_access),
        )
        .route(
            "/portal-access/{portal_access_uuid}/records/{record_id}/invite",
            post(invite_record),
        )
        .route(
            "/custom-tables",
            get(get_custom_tables).post(create_custom_table),
        )
        .route("/custom-tables/duplicate", post(duplicate_custom_table))
        .route("/custom-tables/{table_uuid}/filter-statistics", get(get_custom_table_filter_statistics))
        .route("/custom-tables/{table_uuid}/write-statistics", get(get_custom_table_write_statistics))
        .route(
            "/custom-tables/{uuid}",
            get(get_custom_table)
                .put(update_custom_table)
                .delete(delete_custom_table),
        )
        .route(
            "/custom-tables/{uuid}/relation-metadata",
            put(update_custom_table_relation_metadata),
        )
        .route(
            "/custom-tables/{table_uuid}/saved-views",
            get(list_saved_views).post(create_saved_view),
        )
        .route(
            "/custom-tables/{table_uuid}/saved-views/{uuid}",
            get(get_saved_view).put(update_saved_view).delete(delete_saved_view),
        )
        .route(
            "/custom-tables/{table_uuid}/views",
            get(get_custom_table_views).post(create_custom_table_view),
        )
        .route(
            "/custom-tables/{table_uuid}/views/{view_uuid}",
            get(get_custom_table_view)
                .put(update_custom_table_view)
                .delete(delete_custom_table_view),
        )
        .route(
            "/custom-tables/{uuid}/fields",
            get(get_custom_table_fields).post(create_custom_field),
        )
        .route(
            "/custom-tables/{table_uuid}/fields/{field_uuid}/values",
            delete(clear_custom_field_values),
        )
        .route(
            "/custom-fields/{field_uuid}",
            put(update_custom_field).delete(delete_custom_field),
        )
        .route(
            "/custom-tables/{table_uuid}/imports/preview",
            post(preview_custom_table_import),
        )
        .route(
            "/custom-tables/{table_uuid}/imports/execute",
            post(execute_custom_table_import),
        )
        .route(
            "/custom-tables/{table_uuid}/export.csv",
            get(export_custom_table_csv),
        )
        .route(
            "/custom-tables/{uuid}/records",
            get(get_custom_table_records)
                .post(create_custom_table_record)
                .delete(clear_custom_table_records),
        )
        .route(
            "/custom-tables/{table_uuid}/records/{record_id}/projection",
            post(project_custom_table_record),
        )
        .route(
            "/custom-tables/{uuid}/records/{record_id}",
            get(get_custom_table_record)
                .put(update_custom_table_record)
                .delete(delete_custom_table_record),
        )
        .merge(crate::integrations::routes())
        .layer(middleware::from_fn(crate::middleware::require_auth));

    Router::new()
        .merge(public_routes)
        .merge(private_routes)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            crate::middleware::session,
        ))
        .layer(middleware::from_fn(crate::middleware::request_context))
}

async fn root() -> &'static str {
    "Hello from Axum!"
}
async fn health() -> &'static str {
    "OK"
}
