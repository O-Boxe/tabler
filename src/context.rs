use uuid::Uuid;

use crate::{auth::dto::UserSessionResponse, custom_tables::records::CustomTableRecordResponse, roles::dto::RoleResponse};

#[derive(Clone, Debug)]
pub struct RequestContext {
    pub ip: String,
    pub user_agent: Option<String>,
    pub os: Option<String>,
    pub browser: Option<String>,
    pub device: Option<String>,
    pub device_type: Option<String>,
    pub portal_context: Option<String>,
    pub portal_access_uuid: Option<Uuid>,
    pub portal_table_uuid: Option<Uuid>,
    pub portal_record: Option<CustomTableRecordResponse>,

    pub user_session: Option<UserSessionResponse>,
    pub user_role: Option<RoleResponse>
}

impl RequestContext {
    pub fn new(
        ip: String,
        user_agent: Option<String>,
        os: Option<String>,
        browser: Option<String>,
        device: Option<String>,
        device_type: Option<String>,
        portal_context: Option<String>,
        portal_access_uuid: Option<Uuid>,
        portal_table_uuid: Option<Uuid>,
    ) -> Self {
        Self {
            ip,
            user_agent,
            os,
            browser,
            device,
            device_type,
            portal_context,
            portal_access_uuid,
            portal_table_uuid,
            portal_record:None,
            user_session: None,
            user_role: None,
        }
    }

    pub fn authenticate(&mut self, user_session: UserSessionResponse) {
        self.user_session = Some(user_session);
    }

    pub fn is_authenticated(&self) -> bool {
        self.user_session.is_some()
    }
}
