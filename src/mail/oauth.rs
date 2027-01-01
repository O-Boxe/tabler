//! Google OAuth2 authorization-code flow for connecting Gmail accounts.
use chrono::{Duration, Utc};
use reqwest::Client;
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{
    context::RequestContext,
    entities::mail_oauth_states,
    error::AppError,
};

use super::accounts::{CreateMailAccount, MailAccountService, MailAccountSummary};

const GOOGLE_AUTHORIZE_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://openidconnect.googleapis.com/v1/userinfo";
const GOOGLE_SCOPES: &str = "openid email profile https://www.googleapis.com/auth/gmail.modify https://www.googleapis.com/auth/gmail.send";

#[derive(Clone)]
pub struct MailOAuthService {
    db: DatabaseConnection,
    accounts: MailAccountService,
    http: Client,
}

#[derive(Debug, Deserialize)]
struct GoogleTokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: i64,
    token_type: Option<String>,
    scope: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleUserInfo {
    email: String,
    name: Option<String>,
}

impl MailOAuthService {
    pub fn new(db: DatabaseConnection, accounts: MailAccountService) -> Self {
        Self { db, accounts, http: Client::new() }
    }

    fn user_id(context: &RequestContext) -> Result<i32, AppError> {
        if context.portal_context.is_some() {
            return Err(AppError::AccessRestricted);
        }
        let session = context.user_session.as_ref().ok_or(AppError::AccessRestricted)?;
        i32::try_from(session.user.id).map_err(|_| AppError::AccessRestricted)
    }

    fn client_id() -> Result<String, AppError> {
        std::env::var("GOOGLE_MAIL_CLIENT_ID")
            .map_err(|_| AppError::Integration("GOOGLE_MAIL_CLIENT_ID is not configured.".into()))
    }

    fn client_secret() -> Result<String, AppError> {
        std::env::var("GOOGLE_MAIL_CLIENT_SECRET")
            .map_err(|_| AppError::Integration("GOOGLE_MAIL_CLIENT_SECRET is not configured.".into()))
    }

    fn redirect_uri() -> Result<String, AppError> {
        std::env::var("GOOGLE_MAIL_REDIRECT_URI")
            .map_err(|_| AppError::Integration("GOOGLE_MAIL_REDIRECT_URI is not configured.".into()))
    }

    fn encode_component(value: &str) -> String {
        let mut encoded = String::new();
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                encoded.push(byte as char);
            } else {
                encoded.push_str(&format!("%{byte:02X}"));
            }
        }
        encoded
    }

    pub async fn authorization_url(&self, context: &RequestContext) -> Result<String, AppError> {
        let user_id = Self::user_id(context)?;
        let client_id = Self::client_id()?;
        let redirect_uri = Self::redirect_uri()?;
        let state = Uuid::new_v4().to_string();
        let now = Utc::now().fixed_offset();

        // Remove expired challenges opportunistically.
        mail_oauth_states::Entity::delete_many()
            .filter(mail_oauth_states::Column::ExpiresAt.lt(now.clone()))
            .exec(&self.db).await?;

        mail_oauth_states::ActiveModel {
            state: Set(state.clone()),
            user_id: Set(user_id),
            provider_id: Set("gmail".into()),
            expires_at: Set((Utc::now() + Duration::minutes(10)).fixed_offset()),
            created_at: Set(now),
        }.insert(&self.db).await?;

        let params = [
            ("client_id", client_id),
            ("redirect_uri", redirect_uri),
            ("response_type", "code".into()),
            ("scope", GOOGLE_SCOPES.into()),
            ("access_type", "offline".into()),
            ("prompt", "consent".into()),
            ("include_granted_scopes", "true".into()),
            ("state", state),
        ];
        let query = params.iter()
            .map(|(key, value)| format!("{}={}", Self::encode_component(key), Self::encode_component(value)))
            .collect::<Vec<_>>()
            .join("&");
        Ok(format!("{GOOGLE_AUTHORIZE_URL}?{query}"))
    }

    pub async fn complete(
        &self,
        code: &str,
        state: &str,
        context: &RequestContext,
    ) -> Result<MailAccountSummary, AppError> {
        let user_id = Self::user_id(context)?;
        if code.is_empty() || state.is_empty() {
            return Err(AppError::Validation("Google OAuth callback is missing code or state.".into()));
        }

        // Consume atomically so two concurrent callbacks cannot exchange the same code.
        let consumed = mail_oauth_states::Entity::delete_many()
            .filter(mail_oauth_states::Column::State.eq(state))
            .filter(mail_oauth_states::Column::UserId.eq(user_id))
            .filter(mail_oauth_states::Column::ProviderId.eq("gmail"))
            .filter(mail_oauth_states::Column::ExpiresAt.gt(Utc::now().fixed_offset()))
            .exec(&self.db).await?;
        if consumed.rows_affected != 1 {
            return Err(AppError::Validation("Google OAuth state is invalid or expired. Restart the connection.".into()));
        }

        let client_id = Self::client_id()?;
        let client_secret = Self::client_secret()?;
        let redirect_uri = Self::redirect_uri()?;
        let form = [
            ("code", code.to_owned()),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code".to_owned()),
        ];
        let token: GoogleTokenResponse = self.http.post(GOOGLE_TOKEN_URL)
            .form(&form)
            .send().await
            .map_err(|error| AppError::Integration(format!("Google token exchange failed: {error}")))?
            .error_for_status()
            .map_err(|error| AppError::Integration(format!("Google token exchange rejected: {error}")))?
            .json().await
            .map_err(|error| AppError::Integration(format!("Invalid Google token response: {error}")))?;

        let user: GoogleUserInfo = self.http.get(GOOGLE_USERINFO_URL)
            .bearer_auth(&token.access_token)
            .send().await
            .map_err(|error| AppError::Integration(format!("Google user profile request failed: {error}")))?
            .error_for_status()
            .map_err(|error| AppError::Integration(format!("Google user profile rejected: {error}")))?
            .json().await
            .map_err(|error| AppError::Integration(format!("Invalid Google profile response: {error}")))?;

        let refresh_token = token.refresh_token.ok_or_else(|| {
            AppError::Integration("Google did not return a refresh token. Revoke Tabler's access in your Google account and retry.".into())
        })?;
        let credentials = json!({
            "access_token": token.access_token,
            "refresh_token": refresh_token,
            "expires_at": (Utc::now() + Duration::seconds(token.expires_in)).timestamp(),
            "token_type": token.token_type.unwrap_or_else(|| "Bearer".into()),
            "scope": token.scope.unwrap_or_default(),
        });

        self.accounts.connect_oauth(CreateMailAccount {
            provider_id: "gmail".into(),
            name: user.name.unwrap_or_else(|| user.email.clone()),
            email: user.email,
            credentials,
            config: json!({"auth": "oauth2"}),
        }, context).await
    }
}
