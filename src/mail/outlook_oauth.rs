//! Microsoft identity platform OAuth2 authorization-code flow for Outlook.
use chrono::{Duration, Utc};
use reqwest::Client;
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{context::RequestContext, entities::mail_oauth_states, error::AppError};
use super::accounts::{CreateMailAccount, MailAccountService, MailAccountSummary};

const AUTHORIZE_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const SCOPES: &str = "openid profile email offline_access User.Read Mail.ReadWrite Mail.Send";

#[derive(Clone)]
pub struct OutlookOAuthService {
    db: DatabaseConnection,
    accounts: MailAccountService,
    http: Client,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: i64,
    token_type: Option<String>,
    scope: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Profile {
    mail: Option<String>,
    userPrincipalName: Option<String>,
    displayName: Option<String>,
}

impl OutlookOAuthService {
    pub fn new(db: DatabaseConnection, accounts: MailAccountService) -> Self {
        Self { db, accounts, http: Client::new() }
    }

    fn user_id(context: &RequestContext) -> Result<i32, AppError> {
        if context.portal_context.is_some() { return Err(AppError::AccessRestricted); }
        let session = context.user_session.as_ref().ok_or(AppError::AccessRestricted)?;
        i32::try_from(session.user.id).map_err(|_| AppError::AccessRestricted)
    }

    fn setting(name: &str) -> Result<String, AppError> {
        std::env::var(name).map_err(|_| AppError::Integration(format!("{name} is not configured.")))
    }

    fn encode(value: &str) -> String {
        let mut out = String::new();
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') { out.push(byte as char); }
            else { out.push_str(&format!("%{byte:02X}")); }
        }
        out
    }

    pub async fn authorization_url(&self, context: &RequestContext) -> Result<String, AppError> {
        let user_id = Self::user_id(context)?;
        let client_id = Self::setting("MICROSOFT_MAIL_CLIENT_ID")?;
        let redirect_uri = Self::setting("MICROSOFT_MAIL_REDIRECT_URI")?;
        let state = Uuid::new_v4().to_string();
        let now = Utc::now().fixed_offset();
        mail_oauth_states::Entity::delete_many()
            .filter(mail_oauth_states::Column::ExpiresAt.lt(now.clone()))
            .exec(&self.db).await?;
        mail_oauth_states::ActiveModel {
            state: Set(state.clone()), user_id: Set(user_id), provider_id: Set("outlook".into()),
            expires_at: Set((Utc::now() + Duration::minutes(10)).fixed_offset()), created_at: Set(now),
        }.insert(&self.db).await?;
        let params = [
            ("client_id", client_id), ("response_type", "code".into()),
            ("redirect_uri", redirect_uri), ("response_mode", "query".into()),
            ("scope", SCOPES.into()), ("state", state),
        ];
        let query = params.iter().map(|(k,v)| format!("{}={}", Self::encode(k), Self::encode(v)))
            .collect::<Vec<_>>().join("&");
        Ok(format!("{AUTHORIZE_URL}?{query}"))
    }

    pub async fn complete(&self, code: &str, state: &str, context: &RequestContext) -> Result<MailAccountSummary, AppError> {
        let user_id = Self::user_id(context)?;
        if code.is_empty() || state.is_empty() {
            return Err(AppError::Validation("Microsoft OAuth callback is missing code or state.".into()));
        }
        let consumed = mail_oauth_states::Entity::delete_many()
            .filter(mail_oauth_states::Column::State.eq(state))
            .filter(mail_oauth_states::Column::UserId.eq(user_id))
            .filter(mail_oauth_states::Column::ProviderId.eq("outlook"))
            .filter(mail_oauth_states::Column::ExpiresAt.gt(Utc::now().fixed_offset()))
            .exec(&self.db).await?;
        if consumed.rows_affected != 1 {
            return Err(AppError::Validation("Microsoft OAuth state is invalid or expired. Restart the connection.".into()));
        }

        let client_id = Self::setting("MICROSOFT_MAIL_CLIENT_ID")?;
        let client_secret = Self::setting("MICROSOFT_MAIL_CLIENT_SECRET")?;
        let redirect_uri = Self::setting("MICROSOFT_MAIL_REDIRECT_URI")?;
        let token: TokenResponse = self.http.post(TOKEN_URL)
            .form(&[
                ("client_id", client_id.as_str()), ("client_secret", client_secret.as_str()),
                ("code", code), ("redirect_uri", redirect_uri.as_str()),
                ("grant_type", "authorization_code"), ("scope", SCOPES),
            ]).send().await.map_err(|e| AppError::Integration(format!("Microsoft token exchange failed: {e}")))?
            .error_for_status().map_err(|e| AppError::Integration(format!("Microsoft token exchange rejected: {e}")))?
            .json().await.map_err(|e| AppError::Integration(format!("Invalid Microsoft token response: {e}")))?;

        let profile: Profile = self.http.get("https://graph.microsoft.com/v1.0/me?$select=displayName,mail,userPrincipalName")
            .bearer_auth(&token.access_token).send().await
            .map_err(|e| AppError::Integration(format!("Microsoft profile request failed: {e}")))?
            .error_for_status().map_err(|e| AppError::Integration(format!("Microsoft profile request rejected: {e}")))?
            .json().await.map_err(|e| AppError::Integration(format!("Invalid Microsoft profile response: {e}")))?;
        let email = profile.mail.or(profile.userPrincipalName)
            .ok_or_else(|| AppError::Integration("Microsoft did not return an email address for this account.".into()))?;
        let refresh_token = token.refresh_token.ok_or_else(|| AppError::Integration("Microsoft did not return a refresh token. Ensure offline_access is enabled.".into()))?;
        let credentials = json!({
            "access_token": token.access_token, "refresh_token": refresh_token,
            "expires_at": Utc::now().timestamp() + token.expires_in,
            "token_type": token.token_type.unwrap_or_else(|| "Bearer".into()),
            "scope": token.scope.unwrap_or_default(),
        });
        self.accounts.connect_oauth(CreateMailAccount {
            provider_id: "outlook".into(), name: profile.displayName.unwrap_or_else(|| email.clone()),
            email, credentials, config: json!({"auth":"oauth2","provider":"microsoft_graph"}),
        }, context).await
    }
}
