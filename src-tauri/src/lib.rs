mod db;
mod repository;
mod secrets;

use sqlx::SqlitePool;
use tauri::Manager;
use tauri::Emitter;
use reqwest::Client;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use uuid::Uuid;

use log::{error, info};

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/

#[tauri::command]
async fn create_session(name: String, description: Option<String>, init_page: Option<i64>, finish_page: Option<i64>, pool: tauri::State<'_, SqlitePool>) -> Result<i64, String> {
    info!("Creating session: {}", name);
    repository::create_session(&pool, &name, description.as_deref(), init_page, finish_page).await.map_err(|e| {
        error!("Error creating session: {}", e);
        e.to_string()
    })
}

#[tauri::command]
async fn get_sessions(pool: tauri::State<'_, SqlitePool>) -> Result<Vec<repository::Session>, String> {
    repository::get_sessions(&pool).await.map_err(|e| {
        error!("Error getting sessions: {}", e);
        e.to_string()
    })
}

#[tauri::command]
async fn get_last_session(pool: tauri::State<'_, SqlitePool>) -> Result<Option<repository::Session>, String> {
    repository::get_last_session(&pool).await.map_err(|e| {
        error!("Error getting last session: {}", e);
        e.to_string()
    })
}

#[tauri::command]
async fn set_last_session(session_id: i64, pool: tauri::State<'_, SqlitePool>) -> Result<(), String> {
    repository::set_last_session(&pool, session_id).await.map_err(|e| {
        error!("Error saving last session: {}", e);
        e.to_string()
    })
}

#[tauri::command]
fn get_user_guid(guid: tauri::State<'_, String>) -> String {
    guid.inner().clone()
}

#[tauri::command]
async fn toggle_favorite(session_id: i64, is_favorite: bool, pool: tauri::State<'_, SqlitePool>) -> Result<(), String> {
    info!("Toggling favorite for session {} to {}", session_id, is_favorite);
    repository::toggle_favorite_session(&pool, session_id, is_favorite).await.map_err(|e| {
        error!("Error toggling favorite: {}", e);
        e.to_string()
    })
}

const CLAUDE_MODEL: &str = "claude-haiku-5-5";
const GEMINI_MODEL: &str = "gemini-2.5-flash";

fn system_prompt(source_lang: &str, target_lang: &str) -> String {
    format!("You are a professional translator. Translate the following text from {} to {}. Reply ONLY with the translated text, no quotation marks and no extra conversation.", source_lang, target_lang)
}

async fn translate_with_gemini(client: &Client, api_key: &str, system: &str, text: &str) -> Result<String, String> {
    let body = json!({
        "system_instruction": { "parts": [{ "text": system }] },
        "contents": [{ "parts": [{ "text": text }] }],
        "generationConfig": { "temperature": 0.3 }
    });
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent", GEMINI_MODEL);
    let resp: serde_json::Value = client.post(&url)
        .header("x-goog-api-key", api_key)
        .json(&body)
        .send().await.map_err(|e| format!("Gemini request error: {}", e))?
        .json().await.map_err(|e| format!("Gemini response was not JSON: {}", e))?;
    parse_gemini_response(&resp)
}

/// Extracts the translated text from a Gemini generateContent response body.
fn parse_gemini_response(resp: &serde_json::Value) -> Result<String, String> {
    if let Some(err) = resp.get("error") {
        return Err(format!("Gemini API error: {}", err));
    }
    resp.pointer("/candidates/0/content/parts/0/text")
        .and_then(|t| t.as_str())
        .map(|t| t.trim().to_string())
        .ok_or_else(|| format!("Gemini unexpected response: {}", resp))
}

async fn translate_with_claude(client: &Client, api_key: &str, system: &str, text: &str) -> Result<String, String> {
    // Haiku 5.5 thinks by default; low effort keeps a short translation fast and cheap.
    let body = json!({
        "model": CLAUDE_MODEL,
        "max_tokens": 4096,
        "system": system,
        "messages": [{ "role": "user", "content": text }],
        "output_config": { "effort": "low" }
    });
    let resp = client.post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2026-10-21")
        .json(&body)
        .send().await.map_err(|e| format!("Claude request error: {}", e))?;
    let status = resp.status().as_u16();
    let json: serde_json::Value = resp.json().await.map_err(|e| format!("Claude response was not JSON: {}", e))?;
    parse_claude_response(status, &json)
}

/// Extracts the translated text from a Claude Messages API response (HTTP status + body).
fn parse_claude_response(status: u16, json: &serde_json::Value) -> Result<String, String> {
    if !(200..300).contains(&status) {
        return Err(format!("Claude API error ({}): {}", status, json.get("error").unwrap_or(json)));
    }
    if json.get("stop_reason").and_then(|s| s.as_str()) == Some("refusal") {
        return Err(format!("Claude declined to translate: {}", json.get("stop_details").unwrap_or(&serde_json::Value::Null)));
    }
    // Content may include thinking blocks; keep only the text blocks.
    let translated: String = json.get("content").and_then(|c| c.as_array()).into_iter().flatten()
        .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
        .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
        .collect::<Vec<_>>().join("");
    if translated.trim().is_empty() {
        return Err(format!("Claude returned no text: {}", json));
    }
    Ok(translated.trim().to_string())
}

#[tauri::command]
async fn save_phrase(session_id: i64, phrase: String, source_lang: String, target_lang: String, provider: String, api_key: String, app: tauri::AppHandle, pool: tauri::State<'_, SqlitePool>) -> Result<i64, String> {
    info!("Saving phrase for session {}", session_id);
    let phrase_id = repository::save_phrase(&pool, session_id, &phrase).await.map_err(|e| {
        error!("Error saving phrase: {}", e);
        e.to_string()
    })?;

    let pool_clone = pool.inner().clone();

    tauri::async_runtime::spawn(async move {
        let result = if api_key.trim().is_empty() {
            Err(format!("No API key set for provider '{}'", provider))
        } else {
            let client = Client::new();
            let system = system_prompt(&source_lang, &target_lang);
            match provider.as_str() {
                "claude" => translate_with_claude(&client, api_key.trim(), &system, &phrase).await,
                "gemini" => translate_with_gemini(&client, api_key.trim(), &system, &phrase).await,
                other => Err(format!("Unknown translation provider '{}'", other)),
            }
        };

        match result {
            Ok(translated) => {
                if let Err(e) = repository::save_translation(&pool_clone, phrase_id, &target_lang, &translated).await {
                    error!("Failed to save translation {}: {}", target_lang, e);
                }
            }
            Err(e) => error!("Translation failed for phrase {}: {}", phrase_id, e),
        }

        // Always notify the UI, even on failure, so it can stop waiting.
        app.emit("translations-ready", phrase_id).unwrap_or_else(|e| {
            error!("Failed to emit translations-ready event: {}", e);
        });
    });

    Ok(phrase_id)
}

#[tauri::command]
async fn get_phrases(session_id: i64, pool: tauri::State<'_, SqlitePool>) -> Result<Vec<repository::PhraseWithTranslations>, String> {
    repository::get_phrases_with_translations(&pool, session_id).await.map_err(|e| {
        error!("Error getting phrases: {}", e);
        e.to_string()
    })
}

#[tauri::command]
async fn get_settings(pool: tauri::State<'_, SqlitePool>) -> Result<HashMap<String, String>, String> {
    secrets::load_settings(&pool, &secrets::KeyringStore).await.map_err(|e| {
        error!("Error loading settings: {}", e);
        e
    })
}

#[tauri::command]
async fn save_settings(values: HashMap<String, String>, pool: tauri::State<'_, SqlitePool>) -> Result<(), String> {
    secrets::save_settings(&pool, &secrets::KeyringStore, &values).await.map_err(|e| {
        error!("Error saving settings: {}", e);
        e
    })
}

/// "keyring" when API keys are stored in the OS keyring, "database" when it is unavailable.
#[tauri::command]
fn get_secret_storage() -> &'static str {
    secrets::storage_kind(&secrets::KeyringStore)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_log::Builder::new().build())
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
            let pool = tauri::async_runtime::block_on(async {
                db::init(app_data_dir).await.expect("Failed to initialize database")
            });
            if let Err(e) = tauri::async_runtime::block_on(secrets::migrate_plaintext_secrets(&pool, &secrets::KeyringStore)) {
                error!("Could not move API keys to the keyring; they stay in the database for now: {}", e);
            }
            app.manage(pool);

            if let Ok(home) = app.path().home_dir() {
                let guid_path = home.join(".capture-words-guid");
                let guid: String;
                if guid_path.exists() {
                    guid = fs::read_to_string(&guid_path).unwrap_or_default().trim().to_string();
                    info!("Loaded user GUID: {}", guid);
                } else {
                    guid = Uuid::new_v4().to_string();
                    if let Err(e) = fs::write(&guid_path, &guid) {
                        error!("Failed to write GUID to {:?}: {}", guid_path, e);
                    } else {
                        info!("Generated new user GUID: {}", guid);
                    }
                }
                app.manage(guid);
            } else {
                error!("Could not resolve home directory for GUID storage.");
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![create_session, get_sessions, save_phrase, get_phrases, toggle_favorite, get_user_guid, get_settings, save_settings, get_secret_storage, get_last_session, set_last_session])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn system_prompt_names_both_languages() {
        let p = system_prompt("ES", "EN-US");
        assert!(p.contains("from ES to EN-US"));
    }

    #[test]
    fn gemini_returns_trimmed_text() {
        let resp = json!({"candidates": [{"content": {"parts": [{"text": "  Hello world \n"}]}}]});
        assert_eq!(parse_gemini_response(&resp).unwrap(), "Hello world");
    }

    #[test]
    fn gemini_reports_api_error() {
        let resp = json!({"error": {"code": 400, "message": "API key not valid"}});
        let err = parse_gemini_response(&resp).unwrap_err();
        assert!(err.starts_with("Gemini API error"), "{err}");
    }

    #[test]
    fn gemini_reports_unexpected_shape() {
        let err = parse_gemini_response(&json!({"candidates": []})).unwrap_err();
        assert!(err.starts_with("Gemini unexpected response"), "{err}");
    }

    #[test]
    fn claude_returns_text_and_skips_thinking_blocks() {
        let resp = json!({
            "stop_reason": "end_turn",
            "content": [
                {"type": "thinking", "thinking": ""},
                {"type": "text", "text": " Good morning "}
            ]
        });
        assert_eq!(parse_claude_response(200, &resp).unwrap(), "Good morning");
    }

    #[test]
    fn claude_joins_multiple_text_blocks() {
        let resp = json!({"content": [{"type": "text", "text": "Good "}, {"type": "text", "text": "night"}]});
        assert_eq!(parse_claude_response(200, &resp).unwrap(), "Good night");
    }

    #[test]
    fn claude_reports_http_error() {
        let resp = json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}});
        let err = parse_claude_response(401, &resp).unwrap_err();
        assert!(err.contains("401") && err.contains("authentication_error"), "{err}");
    }

    #[test]
    fn claude_reports_refusal() {
        let resp = json!({"stop_reason": "refusal", "stop_details": {"type": "refusal", "category": "cyber"}, "content": []});
        let err = parse_claude_response(200, &resp).unwrap_err();
        assert!(err.starts_with("Claude declined"), "{err}");
    }

    #[test]
    fn claude_reports_empty_text() {
        let resp = json!({"stop_reason": "end_turn", "content": [{"type": "thinking", "thinking": ""}]});
        let err = parse_claude_response(200, &resp).unwrap_err();
        assert!(err.starts_with("Claude returned no text"), "{err}");
    }

}
