use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::Client;
use futures_util::StreamExt;
use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{entities::integration_settings, error::AppError};
use crate::ai::{provider::AiProvider, registry::AiToolRegistry, types::{AiMessage, AiModel, AiRequest, AiResponse, AiToolCall, AiUsage}};

const INTEGRATION_ID: &str = "google-gemini";
const API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";
const DEFAULT_MODEL: &str = "gemini-2.5-flash";

#[derive(Clone)]
pub struct GoogleGeminiService {
    db: sea_orm::DatabaseConnection,
    http: Client,
}

#[derive(Debug, Clone, Serialize)]
pub struct GeminiModel {
    pub name: String,
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub input_token_limit: Option<u64>,
    pub output_token_limit: Option<u64>,
}

#[derive(Deserialize)]
struct GeminiModelsResponse {
    #[serde(default)]
    models: Vec<GeminiModelRaw>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiModelRaw {
    name: String,
    display_name: Option<String>,
    description: Option<String>,
    input_token_limit: Option<u64>,
    output_token_limit: Option<u64>,
    #[serde(default)]
    supported_generation_methods: Vec<String>,
}

impl GoogleGeminiService {
    pub fn new(db: sea_orm::DatabaseConnection) -> Self {
        Self {
            db,
            http: Client::new(),
        }
    }

    fn encryption_key() -> Result<[u8; 32], AppError> {
        let encoded = std::env::var("TABLER_ENCRYPTION_KEY").map_err(|_| {
            AppError::Integration(
                "TABLER_ENCRYPTION_KEY is required to store integration secrets".into(),
            )
        })?;
        let bytes = STANDARD.decode(encoded).map_err(|_| {
            AppError::Integration(
                "TABLER_ENCRYPTION_KEY must be a base64-encoded 32-byte key".into(),
            )
        })?;
        bytes.try_into().map_err(|_| {
            AppError::Integration("TABLER_ENCRYPTION_KEY must decode to exactly 32 bytes".into())
        })
    }

    fn encrypt_secret(secret: &str) -> Result<String, AppError> {
        let cipher = Aes256Gcm::new_from_slice(&Self::encryption_key()?)
            .map_err(|_| AppError::Integration("invalid encryption key".into()))?;
        let nonce_id = Uuid::new_v4();
        let nonce = Nonce::from_slice(&nonce_id.as_bytes()[..12]);
        let encrypted = cipher
            .encrypt(nonce, secret.as_bytes())
            .map_err(|_| AppError::Integration("could not encrypt integration secret".into()))?;
        let mut payload = nonce.to_vec();
        payload.extend(encrypted);
        Ok(STANDARD.encode(payload))
    }

    fn decrypt_secret(value: &str) -> Result<String, AppError> {
        let payload = STANDARD
            .decode(value)
            .map_err(|_| AppError::Integration("stored Gemini credential is invalid".into()))?;
        if payload.len() < 13 {
            return Err(AppError::Integration(
                "stored Gemini credential is invalid".into(),
            ));
        }
        let cipher = Aes256Gcm::new_from_slice(&Self::encryption_key()?)
            .map_err(|_| AppError::Integration("invalid encryption key".into()))?;
        let plaintext = cipher
            .decrypt(Nonce::from_slice(&payload[..12]), &payload[12..])
            .map_err(|_| {
                AppError::Integration(
                    "could not decrypt Gemini credential; check TABLER_ENCRYPTION_KEY".into(),
                )
            })?;
        String::from_utf8(plaintext).map_err(|_| {
            AppError::Integration("decrypted Gemini credential is not valid UTF-8".into())
        })
    }

    async fn setting(&self) -> Result<Option<integration_settings::Model>, AppError> {
        Ok(
            integration_settings::Entity::find_by_id(INTEGRATION_ID.to_string())
                .one(&self.db)
                .await?,
        )
    }

    async fn api_key(&self) -> Result<String, AppError> {
        let row = self
            .setting()
            .await?
            .ok_or_else(|| AppError::Validation("Google Gemini is not configured".into()))?;
        let encrypted = row.encrypted_secret.ok_or_else(|| {
            AppError::Validation("Google Gemini API key is not configured".into())
        })?;
        Self::decrypt_secret(&encrypted)
    }

    pub async fn config(&self) -> Result<Value, AppError> {
        let row = self.setting().await?;
        let model = row
            .as_ref()
            .and_then(|r| r.config.get("model"))
            .and_then(Value::as_str)
            .unwrap_or(DEFAULT_MODEL);
        let configured = row
            .as_ref()
            .and_then(|r| r.encrypted_secret.as_ref())
            .is_some();
        Ok(
            json!({ "integration": INTEGRATION_ID, "api_key_configured": configured, "masked_api_key": if configured { Some("••••••••••••••••") } else { None::<&str> }, "model": model }),
        )
    }

    pub async fn save_api_key(&self, api_key: &str) -> Result<Value, AppError> {
        let api_key = api_key.trim();
        let existing = self.setting().await?;
        // A new credential is validated against Google's live model catalogue.
        // The backend selects a compatible default; the frontend never supplies model IDs.
        let (encrypted_secret, model) = if api_key.is_empty() {
            let encrypted = existing.as_ref().and_then(|row| row.encrypted_secret.clone())
                .ok_or_else(|| AppError::Validation("API key is required for the first configuration".into()))?;
            let model = existing.as_ref()
                .and_then(|row| row.config.get("model"))
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_MODEL)
                .to_string();
            (encrypted, model)
        } else {
            let available_models = self.fetch_models_with_key(api_key).await?;
            let model = select_default_model(&available_models)?;
            (Self::encrypt_secret(api_key)?, model)
        };
        if let Some(existing) = existing {
            let mut active: integration_settings::ActiveModel = existing.into();
            active.encrypted_secret = Set(Some(encrypted_secret));
            active.config = Set(json!({"model": model}));
            active.updated_at = Set(chrono::Utc::now().into());
            active.update(&self.db).await?;
        } else {
            integration_settings::ActiveModel {
                integration_id: Set(INTEGRATION_ID.to_string()),
                encrypted_secret: Set(Some(encrypted_secret)),
                config: Set(json!({"model": model})),
                ..Default::default()
            }
            .insert(&self.db)
            .await?;
        }
        self.config().await
    }

    pub async fn delete_api_key(&self) -> Result<(), AppError> {
        if let Some(existing) = self.setting().await? {
            let mut active: integration_settings::ActiveModel = existing.into();
            active.encrypted_secret = Set(None);
            active.updated_at = Set(chrono::Utc::now().into());
            active.update(&self.db).await?;
        }
        Ok(())
    }

    pub async fn list_connections(&self) -> Result<Vec<Value>, AppError> {
        use sea_orm::EntityTrait;
        let rows = crate::entities::ai_provider_connections::Entity::find().all(&self.db).await?;
        Ok(rows.into_iter().filter(|row| row.provider_id == INTEGRATION_ID).map(|row| json!({
            "uuid": row.uuid,
            "provider_id": row.provider_id,
            "name": row.name,
            "model": row.config.get("model").and_then(Value::as_str).unwrap_or(DEFAULT_MODEL),
            "is_default": row.is_default,
            "is_enabled": row.is_enabled,
            "created_at": row.created_at,
            "updated_at": row.updated_at,
            "api_key_configured": true,
            "masked_api_key": "••••••••••••"
        })).collect())
    }

    pub async fn create_connection(&self, name: &str, api_key: &str) -> Result<Value, AppError> {
        use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};
        let name = name.trim();
        let api_key = api_key.trim();
        if name.is_empty() || name.len() > 100 {
            return Err(AppError::Validation("Le nom doit contenir entre 1 et 100 caractères.".into()));
        }
        if api_key.is_empty() {
            return Err(AppError::Validation("La clé API Gemini est obligatoire.".into()));
        }
        let models = self.fetch_models_with_key(api_key).await?;
        let model = select_default_model(&models)?;
        let existing = crate::entities::ai_provider_connections::Entity::find().all(&self.db).await?
            .into_iter().filter(|row| row.provider_id == INTEGRATION_ID).collect::<Vec<_>>();
        if existing.iter().any(|row| row.name.eq_ignore_ascii_case(name)) {
            return Err(AppError::Validation("Une connexion Gemini porte déjà ce nom.".into()));
        }
        let is_default = existing.is_empty();
        let row = crate::entities::ai_provider_connections::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            provider_id: Set(INTEGRATION_ID.to_string()),
            name: Set(name.to_string()),
            encrypted_secret: Set(Self::encrypt_secret(api_key)?),
            config: Set(json!({"model": model})),
            is_default: Set(is_default),
            is_enabled: Set(true),
            ..Default::default()
        }.insert(&self.db).await?;
        if is_default { self.apply_connection_as_default(&row).await?; }
        Ok(json!({"uuid":row.uuid,"provider_id":row.provider_id,"name":row.name,"model":model,"is_default":row.is_default,"is_enabled":row.is_enabled,"api_key_configured":true,"masked_api_key":"••••••••••••"}))
    }

    async fn apply_connection_as_default(&self, row: &crate::entities::ai_provider_connections::Model) -> Result<(), AppError> {
        use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};
        let api_key = Self::decrypt_secret(&row.encrypted_secret)?;
        let model = row.config.get("model").and_then(Value::as_str).unwrap_or(DEFAULT_MODEL);
        if let Some(existing) = self.setting().await? {
            let mut active: integration_settings::ActiveModel = existing.into();
            active.encrypted_secret = Set(Some(Self::encrypt_secret(&api_key)?));
            active.config = Set(json!({"model": model}));
            active.updated_at = Set(chrono::Utc::now().into());
            active.update(&self.db).await?;
        } else {
            integration_settings::ActiveModel {
                integration_id: Set(INTEGRATION_ID.to_string()),
                encrypted_secret: Set(Some(Self::encrypt_secret(&api_key)?)),
                config: Set(json!({"model": model})),
                ..Default::default()
            }.insert(&self.db).await?;
        }
        Ok(())
    }

    pub async fn set_default_connection(&self, uuid: Uuid) -> Result<(), AppError> {
        use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};
        let rows = crate::entities::ai_provider_connections::Entity::find().all(&self.db).await?;
        let row = rows.iter().find(|row| row.uuid == uuid && row.provider_id == INTEGRATION_ID)
            .ok_or_else(|| AppError::Validation("Connexion Gemini introuvable.".into()))?;
        if !row.is_enabled { return Err(AppError::Validation("Activez cette connexion avant de la définir par défaut.".into())); }
        let selected = row.clone();
        for item in rows.into_iter().filter(|item| item.provider_id == INTEGRATION_ID) {
            let is_default = item.uuid == uuid;
            let mut active: crate::entities::ai_provider_connections::ActiveModel = item.into();
            active.is_default = Set(is_default);
            active.updated_at = Set(chrono::Utc::now().into());
            active.update(&self.db).await?;
        }
        self.apply_connection_as_default(&selected).await
    }

    pub async fn test_connection_by_uuid(&self, uuid: Uuid) -> Result<Value, AppError> {
        use sea_orm::EntityTrait;
        let row = crate::entities::ai_provider_connections::Entity::find_by_id(uuid).one(&self.db).await?
            .filter(|row| row.provider_id == INTEGRATION_ID)
            .ok_or_else(|| AppError::Validation("Connexion Gemini introuvable.".into()))?;
        let key = Self::decrypt_secret(&row.encrypted_secret)?;
        let models = self.fetch_models_with_key(&key).await?;
        Ok(json!({"connected":true,"models_available":models.len(),"connection_uuid":uuid}))
    }

    pub async fn delete_connection(&self, uuid: Uuid) -> Result<(), AppError> {
        use sea_orm::EntityTrait;
        let row = crate::entities::ai_provider_connections::Entity::find_by_id(uuid).one(&self.db).await?
            .filter(|row| row.provider_id == INTEGRATION_ID)
            .ok_or_else(|| AppError::Validation("Connexion Gemini introuvable.".into()))?;
        crate::entities::ai_provider_connections::Entity::delete_by_id(uuid).exec(&self.db).await?;
        if row.is_default {
            let remaining = crate::entities::ai_provider_connections::Entity::find().all(&self.db).await?
                .into_iter().find(|item| item.provider_id == INTEGRATION_ID && item.is_enabled);
            if let Some(next) = remaining {
                self.set_default_connection(next.uuid).await?;
            } else {
                self.delete_api_key().await?;
            }
        }
        Ok(())
    }

    async fn fetch_models_with_key(&self, key: &str) -> Result<Vec<GeminiModel>, AppError> {
        let response = self
            .http
            .get(format!("{API_BASE}/models"))
            .query(&[("key", key)])
            .send()
            .await
            .map_err(|e| AppError::Integration(format!("Gemini request failed: {e}")))?;
        let status = response.status();
        let body: Value = response
            .json()
            .await
            .map_err(|e| AppError::Integration(format!("invalid Gemini response: {e}")))?;
        if !status.is_success() {
            return Err(AppError::Integration(provider_message(&body)));
        }
        let parsed: GeminiModelsResponse = serde_json::from_value(body)
            .map_err(|e| AppError::Integration(format!("invalid Gemini models response: {e}")))?;
        Ok(parsed
            .models
            .into_iter()
            .filter(|m| {
                m.supported_generation_methods
                    .iter()
                    .any(|method| method == "generateContent")
            })
            .map(|m| GeminiModel {
                name: m
                    .name
                    .strip_prefix("models/")
                    .unwrap_or(&m.name)
                    .to_string(),
                display_name: m.display_name,
                description: m.description,
                input_token_limit: m.input_token_limit,
                output_token_limit: m.output_token_limit,
            })
            .collect())
    }

    pub async fn list_models(&self) -> Result<Vec<GeminiModel>, AppError> {
        self.fetch_models_with_key(&self.api_key().await?).await
    }

    pub async fn test_connection(&self) -> Result<Value, AppError> {
        let models = self.list_models().await?;
        Ok(json!({ "connected": true, "models_available": models.len() }))
    }

    pub async fn generate_content(
        &self,
        payload: Value,
        context: &crate::context::RequestContext,
        tools: &AiToolRegistry,
    ) -> Result<Value, AppError> {
        self.generate_content_with_tools(payload, context, tools).await.map(|(body, _)| body)
    }

    async fn generate_content_with_tools(
        &self,
        payload: Value,
        context: &crate::context::RequestContext,
        tools: &AiToolRegistry,
    ) -> Result<(Value, Vec<AiToolCall>), AppError> {
        if !payload.get("contents").map(Value::is_array).unwrap_or(false) {
            return Err(AppError::Validation(
                "contents must be an array following the Gemini generateContent format".into(),
            ));
        }

        let key = self.api_key().await?;
        let row = self.setting().await?
            .ok_or_else(|| AppError::Validation("Google Gemini is not configured".into()))?;
        let configured_model = row.config.get("model").and_then(Value::as_str).unwrap_or(DEFAULT_MODEL);
        let requested_model = payload.get("model").and_then(Value::as_str)
            .unwrap_or(configured_model).to_owned();

        // Validate model availability against the credential, never trusting client input.
        let available_models = self.fetch_models_with_key(&key).await?;
        if !available_models.iter().any(|model| model.name == requested_model) {
            return Err(AppError::Validation(
                "The selected Gemini model is not available for this API key".into(),
            ));
        }

        let mut request_payload = payload;
        let tools_enabled = request_payload.get_mut("generationConfig")
            .and_then(Value::as_object_mut)
            .and_then(|config| config.remove("toolsEnabled"))
            .and_then(|value| value.as_bool())
            .unwrap_or(true);
        let contents = request_payload.get_mut("contents")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| AppError::Validation("contents must be an array".into()))?;
        let mut conversation = contents.clone();
        if let Some(object) = request_payload.as_object_mut() {
            object.remove("model");
            object.remove("tools");
            object.remove("toolConfig");
        }

        // Give Gemini the tools available in this request. The backend remains the
        // only component allowed to execute them.
        let declarations = gemini_function_declarations(tools);
        let max_tool_rounds = 6;
        let mut executed_tool_calls: Vec<AiToolCall> = Vec::new();

        for _ in 0..max_tool_rounds {
            let mut generation_payload = request_payload.clone();
            generation_payload["contents"] = Value::Array(conversation.clone());
            if tools_enabled {
                generation_payload["tools"] = json!([{ "function_declarations": declarations }]);
            } else {
                generation_payload.as_object_mut().map(|object| object.remove("tools"));
            }

            let response = self.http
                .post(format!("{API_BASE}/models/{requested_model}:generateContent"))
                .query(&[("key", key.as_str())])
                .json(&generation_payload)
                .send()
                .await
                .map_err(|e| AppError::Integration(format!("Gemini request failed: {e}")))?;

            let status = response.status();
            let body: Value = response.json().await
                .map_err(|e| AppError::Integration(format!("invalid Gemini response: {e}")))?;
            if !status.is_success() {
                return Err(AppError::Integration(provider_message(&body)));
            }

            let candidate_content = body.pointer("/candidates/0/content").cloned()
                .unwrap_or(Value::Null);
            let parts = candidate_content.get("parts").and_then(Value::as_array)
                .cloned().unwrap_or_default();
            let calls = parts.iter()
                .filter_map(|part| part.get("functionCall"))
                .collect::<Vec<_>>();

            if calls.is_empty() {
                return Ok((body, executed_tool_calls));
            }

            // Gemini requires its function-call turn to be echoed before responses.
            conversation.push(candidate_content);
            let mut response_parts = Vec::with_capacity(calls.len());

            for call in calls {
                let name = call.get("name").and_then(Value::as_str).unwrap_or_default();
                let arguments = call.get("args").cloned().unwrap_or_else(|| json!({}));
                let (tool_result, call_record) = match tools.execute(&self.db, context, name, &arguments).await {
                    Ok(result) => (
                        json!({ "result": result }),
                        AiToolCall { name: name.to_string(), arguments: arguments.clone(), result: Some(result), status: "completed".into(), error: None },
                    ),
                    Err(error) => {
                        let message = error.to_string();
                        (
                            json!({ "error": message }),
                            AiToolCall { name: name.to_string(), arguments: arguments.clone(), result: None, status: "failed".into(), error: Some(message) },
                        )
                    }
                };
                executed_tool_calls.push(call_record);
                response_parts.push(json!({
                    "functionResponse": {
                        "name": name,
                        "response": tool_result
                    }
                }));
            }

            conversation.push(json!({
                "role": "user",
                "parts": response_parts
            }));
        }

        Err(AppError::Integration(
            "Gemini exceeded the maximum number of tool-calling rounds".into(),
        ))
    }

    async fn generate_content_stream_with_tools(
        &self,
        payload: Value,
        context: &crate::context::RequestContext,
        tools: &AiToolRegistry,
        on_event: &mut (dyn FnMut(Value) + Send),
    ) -> Result<(Value, Vec<AiToolCall>), AppError> {
        if !payload.get("contents").map(Value::is_array).unwrap_or(false) {
            return Err(AppError::Validation("contents must be an array following the Gemini generateContent format".into()));
        }
        let key = self.api_key().await?;
        let row = self.setting().await?.ok_or_else(|| AppError::Validation("Google Gemini is not configured".into()))?;
        let configured_model = row.config.get("model").and_then(Value::as_str).unwrap_or(DEFAULT_MODEL);
        let requested_model = payload.get("model").and_then(Value::as_str).unwrap_or(configured_model).to_owned();
        let available_models = self.fetch_models_with_key(&key).await?;
        if !available_models.iter().any(|model| model.name == requested_model) {
            return Err(AppError::Validation("The selected Gemini model is not available for this API key".into()));
        }

        let mut request_payload = payload;
        let tools_enabled = request_payload.get_mut("generationConfig")
            .and_then(Value::as_object_mut)
            .and_then(|config| config.remove("toolsEnabled"))
            .and_then(|value| value.as_bool())
            .unwrap_or(true);
        let conversation = request_payload.get_mut("contents").and_then(Value::as_array_mut)
            .ok_or_else(|| AppError::Validation("contents must be an array".into()))?.clone();
        if let Some(object) = request_payload.as_object_mut() {
            object.remove("model");
            object.remove("tools");
            object.remove("toolConfig");
        }
        let declarations = gemini_function_declarations(tools);
        let mut conversation = conversation;
        let mut executed_tool_calls = Vec::new();
        let mut accumulated_thoughts = String::new();

        for _ in 0..6 {
            on_event(json!({"type":"status","phase":"thinking"}));
            let mut generation_payload = request_payload.clone();
            generation_payload["contents"] = Value::Array(conversation.clone());
            if tools_enabled {
                generation_payload["tools"] = json!([{ "function_declarations": declarations }]);
            } else {
                generation_payload.as_object_mut().map(|object| object.remove("tools"));
            }
            let response = self.http.post(format!("{API_BASE}/models/{requested_model}:streamGenerateContent"))
                .query(&[("key", key.as_str()), ("alt", "sse")])
                .json(&generation_payload).send().await
                .map_err(|e| AppError::Integration(format!("Gemini streaming request failed: {e}")))?;
            let status = response.status();
            if !status.is_success() {
                let body: Value = response.json().await.unwrap_or(Value::Null);
                return Err(AppError::Integration(provider_message(&body)));
            }

            let mut byte_stream = response.bytes_stream();
            let mut buffer = String::new();
            let mut response_parts: Vec<Value> = Vec::new();
            let mut function_calls: Vec<Value> = Vec::new();
            let mut finish_reason: Option<String> = None;
            let mut usage_metadata: Option<Value> = None;
            let mut model_version: Option<String> = None;

            while let Some(chunk) = byte_stream.next().await {
                let chunk = chunk.map_err(|e| AppError::Integration(format!("Gemini stream read failed: {e}")))?;
                buffer.push_str(&String::from_utf8_lossy(&chunk));
                while let Some(line_end) = buffer.find('\n') {
                    let line = buffer[..line_end].trim().to_string();
                    buffer.drain(..=line_end);
                    let Some(data) = line.strip_prefix("data:").map(str::trim) else { continue; };
                    if data.is_empty() || data == "[DONE]" { continue; }
                    let event: Value = match serde_json::from_str(data) { Ok(value) => value, Err(_) => continue };
                    let candidate = event.pointer("/candidates/0").cloned().unwrap_or(Value::Null);
                    if let Some(parts) = candidate.pointer("/content/parts").and_then(Value::as_array) {
                        for part in parts {
                            if let Some(text) = part.get("text").and_then(Value::as_str) {
                                if !text.is_empty() {
                                    if part.get("thought").and_then(Value::as_bool).unwrap_or(false) {
                                        accumulated_thoughts.push_str(text);
                                        on_event(json!({"type":"thought_delta","text":text}));
                                    } else {
                                        on_event(json!({"type":"delta","text":text}));
                                    }
                                    response_parts.push(part.clone());
                                }
                            }
                            if let Some(call) = part.get("functionCall") {
                                // Keep the complete streamed part: Gemini attaches the
                                // thoughtSignature to the part containing functionCall.
                                // Rebuilding it from functionCall alone makes the next
                                // request fail with "missing a thought_signature".
                                response_parts.push(part.clone());
                                function_calls.push(call.clone());
                            }
                        }
                    }
                    if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str) {
                        finish_reason = Some(reason.to_string());
                    }
                    if let Some(usage) = event.get("usageMetadata") { usage_metadata = Some(usage.clone()); }
                    if let Some(model) = event.get("modelVersion").and_then(Value::as_str) { model_version = Some(model.to_string()); }
                }
            }
            if !buffer.trim().is_empty() {
                for line in buffer.lines() {
                    if let Some(data) = line.trim().strip_prefix("data:").map(str::trim) {
                        if let Ok(event) = serde_json::from_str::<Value>(data) {
                            let candidate = event.pointer("/candidates/0").cloned().unwrap_or(Value::Null);
                            if let Some(parts) = candidate.pointer("/content/parts").and_then(Value::as_array) {
                                for part in parts {
                                    if let Some(text) = part.get("text").and_then(Value::as_str) {
                                        if !text.is_empty() {
                                            if part.get("thought").and_then(Value::as_bool).unwrap_or(false) {
                                                accumulated_thoughts.push_str(text);
                                                on_event(json!({"type":"thought_delta","text":text}));
                                            } else {
                                                on_event(json!({"type":"delta","text":text}));
                                            }
                                            response_parts.push(part.clone());
                                        }
                                    }
                                    if let Some(call) = part.get("functionCall") {
                                        // Preserve thoughtSignature and any other provider
                                        // metadata on the original streamed part.
                                        response_parts.push(part.clone());
                                        function_calls.push(call.clone());
                                    }
                                }
                            }
                            if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str) { finish_reason = Some(reason.to_string()); }
                            if let Some(usage) = event.get("usageMetadata") { usage_metadata = Some(usage.clone()); }
                            if let Some(model) = event.get("modelVersion").and_then(Value::as_str) { model_version = Some(model.to_string()); }
                        }
                    }
                }
            }

            let candidate_content = json!({"role":"model","parts":response_parts});
            if function_calls.is_empty() {
                let mut candidate = json!({"content": candidate_content});
                if let Some(reason) = finish_reason { candidate["finishReason"] = Value::String(reason); }
                let mut raw = json!({"candidates":[candidate]});
                if !accumulated_thoughts.is_empty() { raw["reasoning"] = Value::String(accumulated_thoughts.clone()); }
                if let Some(usage) = usage_metadata { raw["usageMetadata"] = usage; }
                if let Some(model) = model_version { raw["modelVersion"] = Value::String(model); }
                return Ok((raw, executed_tool_calls));
            }

            conversation.push(candidate_content);
            let mut function_responses = Vec::with_capacity(function_calls.len());
            for call in function_calls {
                let name = call.get("name").and_then(Value::as_str).unwrap_or_default();
                let arguments = call.get("args").cloned().unwrap_or_else(|| json!({}));
                on_event(json!({"type":"tool_call","name":name,"arguments":arguments.clone(),"status":"running"}));
                let (tool_result, call_record) = match tools.execute(&self.db, context, name, &arguments).await {
                    Ok(result) => (json!({"result": result}), AiToolCall { name: name.to_string(), arguments: arguments.clone(), result: Some(result.clone()), status: "completed".into(), error: None }),
                    Err(error) => {
                        let message = error.to_string();
                        (json!({"error": message}), AiToolCall { name: name.to_string(), arguments: arguments.clone(), result: None, status: "failed".into(), error: Some(message) })
                    }
                };
                on_event(json!({"type":"tool_result","name":name,"arguments":arguments.clone(),"result":call_record.result.clone(),"status":call_record.status.clone(),"error":call_record.error.clone()}));
                executed_tool_calls.push(call_record);
                function_responses.push(json!({"functionResponse":{"name":name,"response":tool_result.clone()}}));
            }
            conversation.push(json!({"role":"user","parts":function_responses}));
            on_event(json!({"type":"status","phase":"continuing"}));
        }
        Err(AppError::Integration("Gemini exceeded the maximum number of tool-calling rounds".into()))
    }
}


/// Adapt the provider-neutral tool catalogue to Gemini's function declaration schema.
fn gemini_function_declarations(tools: &AiToolRegistry) -> Value {
    Value::Array(tools.definitions().into_iter().map(|tool| json!({
        "name": tool.name,
        "description": tool.description,
        "parameters": gemini_schema(tool.parameters)
    })).collect())
}

fn gemini_schema(mut schema: Value) -> Value {
    if let Value::Object(object) = &mut schema {
        if let Some(Value::String(kind)) = object.get_mut("type") {
            *kind = kind.to_ascii_uppercase();
        }
        if let Some(Value::Object(properties)) = object.get_mut("properties") {
            for value in properties.values_mut() {
                *value = gemini_schema(value.take());
            }
        }
        if let Some(items) = object.get_mut("items") {
            *items = gemini_schema(items.take());
        }
    }
    schema
}

fn select_default_model(models: &[GeminiModel]) -> Result<String, AppError> {
    const PREFERRED_MODELS: &[&str] = &[
        "gemini-2.5-flash",
        "gemini-2.0-flash",
    ];

    for preferred in PREFERRED_MODELS {
        if let Some(model) = models.iter().find(|model| model.name == *preferred) {
            return Ok(model.name.clone());
        }
    }

    models.first()
        .map(|model| model.name.clone())
        .ok_or_else(|| AppError::Integration("Google Gemini ne propose aucun modèle compatible avec generateContent pour cette clé API.".into()))
}

fn provider_message(body: &Value) -> String {
    body.pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap_or("Google Gemini API returned an error")
        .to_string()
}

#[async_trait::async_trait]
impl AiProvider for GoogleGeminiService {
    fn id(&self) -> &'static str { INTEGRATION_ID }

    async fn config(&self) -> Result<Value, AppError> {
        GoogleGeminiService::config(self).await
    }

    async fn save_credentials(&self, credentials: Value) -> Result<Value, AppError> {
        let api_key = credentials.get("api_key").and_then(Value::as_str).unwrap_or_default();
        self.save_api_key(api_key).await
    }

    async fn delete_credentials(&self) -> Result<(), AppError> {
        self.delete_api_key().await
    }

    async fn list_models(&self) -> Result<Vec<AiModel>, AppError> {
        Ok(GoogleGeminiService::list_models(self).await?.into_iter().map(|model| AiModel {
            id: model.name,
            name: model.display_name,
            description: model.description,
            input_token_limit: model.input_token_limit,
            output_token_limit: model.output_token_limit,
            capabilities: vec!["text".into(), "tools".into()],
        }).collect())
    }

    async fn test_connection(&self) -> Result<Value, AppError> {
        GoogleGeminiService::test_connection(self).await
    }


    async fn generate_stream(
        &self,
        request: AiRequest,
        context: &crate::context::RequestContext,
        tools: &AiToolRegistry,
        on_event: &mut (dyn FnMut(Value) + Send),
    ) -> Result<AiResponse, AppError> {
        let contents = request.messages.into_iter().map(|message| {
            let role = if message.role == "assistant" { "model" } else { message.role.as_str() };
            let parts = match message.content {
                Value::String(text) => json!([{"text":text}]),
                Value::Array(parts) => Value::Array(parts),
                other => json!([{"text":other.to_string()}]),
            };
            json!({"role":role,"parts":parts})
        }).collect::<Vec<_>>();
        let mut payload = json!({"contents":contents});
        if let Some(model) = request.model { payload["model"] = Value::String(model); }
        if let Some(instruction) = request.system_instruction { payload["systemInstruction"] = instruction; }
        if let Some(config) = request.generation_config { payload["generationConfig"] = config; }
        if let Value::Object(options) = request.provider_options { for (key,value) in options { payload[key] = value; } }

        let (raw, tool_calls) = self.generate_content_stream_with_tools(payload, context, tools, on_event).await?;
        let candidate = raw.pointer("/candidates/0").cloned().unwrap_or(Value::Null);
        let content = candidate.get("content").cloned().unwrap_or(Value::Null);
        let parts = content.get("parts").cloned().unwrap_or_else(|| json!([]));
        let usage = raw.get("usageMetadata").map(|metadata| AiUsage {
            input_tokens: metadata.get("promptTokenCount").and_then(Value::as_u64),
            output_tokens: metadata.get("candidatesTokenCount").and_then(Value::as_u64),
            total_tokens: metadata.get("totalTokenCount").and_then(Value::as_u64),
        });
        let messages = if content.is_object() { vec![AiMessage { role: "assistant".into(), content: parts }] } else { Vec::new() };
        Ok(AiResponse {
            messages,
            model: raw.get("modelVersion").and_then(Value::as_str).map(str::to_string),
            finish_reason: candidate.get("finishReason").and_then(Value::as_str).map(str::to_string),
            usage,
            provider_response: raw,
            tool_calls,
        })
    }

    async fn generate(
        &self,
        request: AiRequest,
        context: &crate::context::RequestContext,
        tools: &AiToolRegistry,
    ) -> Result<AiResponse, AppError> {
        let contents = request.messages.into_iter().map(|message| {
            let role = if message.role == "assistant" { "model" } else { message.role.as_str() };
            let parts = match message.content {
                Value::String(text) => json!([{ "text": text }]),
                Value::Array(parts) => Value::Array(parts),
                other => json!([{ "text": other.to_string() }]),
            };
            json!({ "role": role, "parts": parts })
        }).collect::<Vec<_>>();

        let mut payload = json!({ "contents": contents });
        if let Some(model) = request.model {
            payload["model"] = Value::String(model);
        }
        if let Some(instruction) = request.system_instruction {
            payload["systemInstruction"] = instruction;
        }
        if let Some(config) = request.generation_config {
            payload["generationConfig"] = config;
        }
        if let Value::Object(options) = request.provider_options {
            for (key, value) in options {
                payload[key] = value;
            }
        }

        let (raw, tool_calls) = self.generate_content_with_tools(payload, context, tools).await?;
        let candidate = raw.pointer("/candidates/0").cloned().unwrap_or(Value::Null);
        let content = candidate.get("content").cloned().unwrap_or(Value::Null);
        let parts = content.get("parts").cloned().unwrap_or_else(|| json!([]));
        let usage = raw.get("usageMetadata").map(|metadata| AiUsage {
            input_tokens: metadata.get("promptTokenCount").and_then(Value::as_u64),
            output_tokens: metadata.get("candidatesTokenCount").and_then(Value::as_u64),
            total_tokens: metadata.get("totalTokenCount").and_then(Value::as_u64),
        });
        let messages = if content.is_object() {
            vec![AiMessage { role: "assistant".into(), content: parts }]
        } else {
            Vec::new()
        };

        Ok(AiResponse {
            messages,
            model: raw.get("modelVersion").and_then(Value::as_str).map(str::to_string),
            finish_reason: candidate.get("finishReason").and_then(Value::as_str).map(str::to_string),
            usage,
            provider_response: raw,
            tool_calls,
        })
    }
}
