mod db;
mod repository;
mod secrets;
mod spaced;
mod study_guide;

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
    format!("You are a professional translator. Translate the text inside <phrase> from {} to {}. \
             Text inside <context>, when present, shows where the phrase appeared: use it only to choose the meaning and \
             part of speech the phrase has there, and never translate the context itself. \
             Reply with only the translation of the phrase: no quotation marks, notes, explanations or corrections.", source_lang, target_lang)
}

/// The user message for a translation: the phrase, preceded by its context when there is one.
/// Tags keep the two apart, so the model translates only the phrase.
fn translation_input(phrase: &str, context: Option<&str>) -> String {
    match context.map(str::trim).filter(|c| !c.is_empty()) {
        Some(context) => format!("<context>\n{}\n</context>\n<phrase>\n{}\n</phrase>", context, phrase),
        None => format!("<phrase>\n{}\n</phrase>", phrase),
    }
}

/// Sends one Gemini request. With `json_output`, Gemini is asked to answer in JSON.
async fn gemini_request(client: &Client, api_key: &str, system: &str, text: &str, json_output: bool) -> Result<String, String> {
    let mut generation_config = json!({ "temperature": 0.3 });
    if json_output {
        generation_config["responseMimeType"] = json!("application/json");
    }
    let body = json!({
        "system_instruction": { "parts": [{ "text": system }] },
        "contents": [{ "parts": [{ "text": text }] }],
        "generationConfig": generation_config
    });
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent", GEMINI_MODEL);
    let resp: serde_json::Value = client.post(&url)
        .header("x-goog-api-key", api_key)
        .json(&body)
        .send().await.map_err(|e| format!("Could not reach Gemini: {}", e))?
        .json().await.map_err(|e| format!("Gemini response was not JSON: {}", e))?;
    parse_gemini_response(&resp)
}

async fn translate_with_gemini(client: &Client, api_key: &str, system: &str, text: &str) -> Result<String, String> {
    gemini_request(client, api_key, system, text, false).await
}

/// Extracts the translated text from a Gemini generateContent response body.
fn parse_gemini_response(resp: &serde_json::Value) -> Result<String, String> {
    if let Some(err) = resp.get("error") {
        let message = err.get("message").and_then(|m| m.as_str()).unwrap_or("unknown error");
        return Err(format!("Gemini API error: {}", message));
    }
    resp.pointer("/candidates/0/content/parts/0/text")
        .and_then(|t| t.as_str())
        .map(|t| t.trim().to_string())
        .ok_or_else(|| format!("Gemini unexpected response: {}", resp))
}

/// The Messages API request body. With `schema`, Claude must answer with JSON matching it
/// (structured outputs).
fn claude_body(system: &str, text: &str, max_tokens: u32, schema: Option<serde_json::Value>) -> serde_json::Value {
    // Haiku 5.5 thinks by default; low effort keeps requests fast and cheap.
    let mut output_config = json!({ "effort": "low" });
    if let Some(schema) = schema {
        output_config["format"] = json!({ "type": "json_schema", "schema": schema });
    }
    json!({
        "model": CLAUDE_MODEL,
        "max_tokens": max_tokens,
        "system": system,
        "messages": [{ "role": "user", "content": text }],
        "output_config": output_config
    })
}

async fn claude_request(client: &Client, api_key: &str, body: &serde_json::Value) -> Result<String, String> {
    let resp = client.post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2026-10-21")
        .json(body)
        .send().await.map_err(|e| format!("Could not reach Claude: {}", e))?;
    let status = resp.status().as_u16();
    let json: serde_json::Value = resp.json().await.map_err(|e| format!("Claude response was not JSON: {}", e))?;
    parse_claude_response(status, &json)
}

async fn translate_with_claude(client: &Client, api_key: &str, system: &str, text: &str) -> Result<String, String> {
    claude_request(client, api_key, &claude_body(system, text, 4096, None)).await
}

/// A short, readable message for a failed Claude request, with a hint for common causes.
fn claude_http_error(status: u16, json: &serde_json::Value) -> String {
    let message = json.pointer("/error/message").and_then(|m| m.as_str()).unwrap_or("unknown error");
    let hint = match status {
        401 => " Check your Claude API key in Settings.",
        402 => " Add credits in the Claude Console (Settings → Billing).",
        429 => " Too many requests; wait a moment and retry.",
        529 => " Claude is overloaded; retry in a moment.",
        _ if message.to_lowercase().contains("credit balance") => " Add credits in the Claude Console (Settings → Billing).",
        _ => "",
    };
    format!("Claude API error ({}): {}.{}", status, message.trim_end_matches('.'), hint)
}

fn provider_label(provider: &str) -> &str {
    match provider {
        "claude" => "Claude",
        "gemini" => "Gemini",
        other => other,
    }
}

/// Translates one phrase in the background and stores the outcome: the translation,
/// or the reason it failed. Always tells the UI when it is done.
fn spawn_translation(app: tauri::AppHandle, pool: SqlitePool, phrase_id: i64, phrase: String, context: Option<String>, source_lang: String, target_lang: String, provider: String, api_key: String) {
    tauri::async_runtime::spawn(async move {
        let result = if api_key.trim().is_empty() {
            Err(format!("No API key set for {}. Add it in Settings, then retry.", provider_label(&provider)))
        } else {
            let client = Client::new();
            let system = system_prompt(&source_lang, &target_lang);
            let input = translation_input(&phrase, context.as_deref());
            match provider.as_str() {
                "claude" => translate_with_claude(&client, api_key.trim(), &system, &input).await,
                "gemini" => translate_with_gemini(&client, api_key.trim(), &system, &input).await,
                other => Err(format!("Unknown translation provider '{}'", other)),
            }
        };

        // The phrase may have been edited or deleted while it was being translated; then
        // this result is stale, and the newer request (if any) will record its own outcome.
        match repository::get_phrase(&pool, phrase_id).await {
            Ok(Some(current)) if current.phrase == phrase && current.context == context => {}
            Ok(_) => {
                info!("Discarding a stale translation for phrase {}", phrase_id);
                return;
            }
            Err(e) => error!("Could not check phrase {} before saving its translation: {}", phrase_id, e),
        }

        let outcome = match result {
            Ok(translated) => repository::save_translation(&pool, phrase_id, &target_lang, &translated).await
                .map(|_| ())
                .map_err(|e| format!("Could not save the translation: {}", e)),
            Err(e) => Err(e),
        };
        let stored = match &outcome {
            Ok(()) => repository::set_translation_error(&pool, phrase_id, None).await,
            Err(e) => {
                error!("Translation failed for phrase {}: {}", phrase_id, e);
                repository::set_translation_error(&pool, phrase_id, Some(e)).await
            }
        };
        if let Err(e) = stored {
            error!("Could not record the translation status of phrase {}: {}", phrase_id, e);
        }

        // Always notify the UI, even on failure, so it can stop waiting.
        app.emit("translations-ready", phrase_id).unwrap_or_else(|e| {
            error!("Failed to emit translations-ready event: {}", e);
        });
    });
}

/// Extracts the translated text from a Claude Messages API response (HTTP status + body).
fn parse_claude_response(status: u16, json: &serde_json::Value) -> Result<String, String> {
    if !(200..300).contains(&status) {
        return Err(claude_http_error(status, json));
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
async fn save_phrase(session_id: i64, phrase: String, context: Option<String>, source_lang: String, target_lang: String, provider: String, api_key: String, app: tauri::AppHandle, pool: tauri::State<'_, SqlitePool>) -> Result<i64, String> {
    info!("Saving phrase for session {}", session_id);
    let phrase_id = repository::save_phrase(&pool, session_id, &phrase, context.as_deref()).await.map_err(|e| {
        error!("Error saving phrase: {}", e);
        e
    })?;

    // Translate with the context as stored (trimmed), so the stale-result check matches.
    let context = repository::normalize_context(context.as_deref())?;
    spawn_translation(app, pool.inner().clone(), phrase_id, phrase, context, source_lang, target_lang, provider, api_key);

    Ok(phrase_id)
}

/// Tries again to translate a phrase whose translation failed.
#[tauri::command]
async fn retry_translation(phrase_id: i64, source_lang: String, target_lang: String, provider: String, api_key: String, app: tauri::AppHandle, pool: tauri::State<'_, SqlitePool>) -> Result<(), String> {
    let phrase = repository::get_phrase(&pool, phrase_id).await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Phrase {} not found", phrase_id))?;
    info!("Retrying translation for phrase {}", phrase_id);
    // Clear the old error so the UI shows "Translating..." again.
    repository::set_translation_error(&pool, phrase_id, None).await.map_err(|e| e.to_string())?;
    spawn_translation(app, pool.inner().clone(), phrase_id, phrase.phrase, phrase.context, source_lang, target_lang, provider, api_key);
    Ok(())
}

#[tauri::command]
async fn get_session_languages(session_id: i64, pool: tauri::State<'_, SqlitePool>) -> Result<repository::SessionLanguages, String> {
    repository::get_session_languages(&pool, session_id).await.map_err(|e| {
        error!("Error getting languages of session {}: {}", session_id, e);
        e.to_string()
    })
}

#[tauri::command]
async fn set_session_languages(session_id: i64, source_lang: String, target_lang: String, pool: tauri::State<'_, SqlitePool>) -> Result<(), String> {
    match repository::set_session_languages(&pool, session_id, &source_lang, &target_lang).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("Session {} not found", session_id)),
        Err(e) => {
            error!("Error saving languages of session {}: {}", session_id, e);
            Err(e)
        }
    }
}

/// Changes a phrase's text and translates it again.
#[tauri::command]
async fn update_phrase(phrase_id: i64, text: String, context: Option<String>, source_lang: String, target_lang: String, provider: String, api_key: String, app: tauri::AppHandle, pool: tauri::State<'_, SqlitePool>) -> Result<(), String> {
    info!("Updating phrase {}", phrase_id);
    let phrase = repository::update_phrase(&pool, phrase_id, &text, context.as_deref()).await
        .map_err(|e| {
            error!("Error updating phrase {}: {}", phrase_id, e);
            e
        })?
        .ok_or_else(|| format!("Phrase {} not found", phrase_id))?;
    spawn_translation(app, pool.inner().clone(), phrase_id, phrase.phrase, phrase.context, source_lang, target_lang, provider, api_key);
    Ok(())
}

#[tauri::command]
async fn delete_phrase(phrase_id: i64, pool: tauri::State<'_, SqlitePool>) -> Result<(), String> {
    info!("Deleting phrase {}", phrase_id);
    match repository::delete_phrase(&pool, phrase_id).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("Phrase {} not found", phrase_id)),
        Err(e) => {
            error!("Error deleting phrase {}: {}", phrase_id, e);
            Err(e.to_string())
        }
    }
}

#[tauri::command]
async fn update_session(session_id: i64, name: String, description: Option<String>, pool: tauri::State<'_, SqlitePool>) -> Result<(), String> {
    info!("Updating session {}", session_id);
    match repository::update_session(&pool, session_id, &name, description.as_deref()).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("Session {} not found", session_id)),
        Err(e) => {
            error!("Error updating session {}: {}", session_id, e);
            Err(e)
        }
    }
}

#[tauri::command]
async fn delete_session(session_id: i64, pool: tauri::State<'_, SqlitePool>) -> Result<(), String> {
    info!("Deleting session {}", session_id);
    match repository::delete_session(&pool, session_id).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("Session {} not found", session_id)),
        Err(e) => {
            error!("Error deleting session {}: {}", session_id, e);
            Err(e.to_string())
        }
    }
}

#[tauri::command]
async fn finish_session(session_id: i64, pool: tauri::State<'_, SqlitePool>) -> Result<(), String> {
    info!("Finishing session {}", session_id);
    repository::finish_session(&pool, session_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_review_phrases(session_id: i64, pool: tauri::State<'_, SqlitePool>) -> Result<Vec<repository::PhraseWithTranslations>, String> {
    repository::get_review_phrases(&pool, session_id).await.map_err(|e| {
        error!("Error getting review phrases: {}", e);
        e.to_string()
    })
}

#[tauri::command]
async fn reorder_phrases(session_id: i64, ordered_ids: Vec<i64>, pool: tauri::State<'_, SqlitePool>) -> Result<(), String> {
    repository::reorder_phrases(&pool, session_id, &ordered_ids).await.map_err(|e| {
        error!("Error reordering phrases: {}", e);
        e
    })
}

/// Phrases due for spaced review today, in every session (session_id None) or in one.
#[tauri::command]
async fn get_due_reviews(session_id: Option<i64>, limit: Option<i64>, pool: tauri::State<'_, SqlitePool>) -> Result<Vec<repository::DueReview>, String> {
    repository::get_due_reviews(&pool, session_id, limit).await.map_err(|e| {
        error!("Error getting due reviews: {}", e);
        e.to_string()
    })
}

#[tauri::command]
async fn count_due_reviews(session_id: Option<i64>, pool: tauri::State<'_, SqlitePool>) -> Result<i64, String> {
    repository::count_due_reviews(&pool, session_id).await.map_err(|e| {
        error!("Error counting due reviews: {}", e);
        e.to_string()
    })
}

/// Records a spaced review: grade 0 Again, 1 Hard, 2 Good, 3 Easy.
#[tauri::command]
async fn grade_review(phrase_id: i64, grade: u8, pool: tauri::State<'_, SqlitePool>) -> Result<repository::GradeOutcome, String> {
    let grade = spaced::Grade::from_number(grade)?;
    repository::grade_review(&pool, phrase_id, grade).await.map_err(|e| {
        error!("Error grading review of phrase {}: {}", phrase_id, e);
        e
    })
}

#[derive(serde::Serialize)]
struct StudyGuideResponse {
    guide: study_guide::StudyGuide,
    provider: String,
    created_at: String,
}

/// The saved study guide for a session, if one was generated.
#[tauri::command]
async fn get_study_guide(session_id: i64, pool: tauri::State<'_, SqlitePool>) -> Result<Option<StudyGuideResponse>, String> {
    let Some(stored) = repository::get_study_guide(&pool, session_id).await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let guide = study_guide::parse(&stored.content)?;
    Ok(Some(StudyGuideResponse { guide, provider: stored.provider, created_at: stored.created_at }))
}

/// Asks the selected AI provider for a study guide, saves it, and returns it.
#[tauri::command]
async fn generate_study_guide(session_id: i64, explain_language: String, provider: String, api_key: String, pool: tauri::State<'_, SqlitePool>) -> Result<StudyGuideResponse, String> {
    if api_key.trim().is_empty() {
        return Err(format!("No API key set for {}. Add it in Settings.", provider_label(&provider)));
    }
    let phrases = repository::get_review_phrases(&pool, session_id).await.map_err(|e| e.to_string())?;
    if phrases.is_empty() {
        return Err("This session has no phrases yet.".into());
    }
    info!("Generating study guide for session {} with {}", session_id, provider);

    let client = Client::new();
    let system = study_guide::system_prompt(&explain_language);
    let user = study_guide::user_prompt(&phrases);
    let text = match provider.as_str() {
        "claude" => claude_request(&client, api_key.trim(), &claude_body(&system, &user, 16000, Some(study_guide::schema()))).await,
        "gemini" => gemini_request(&client, api_key.trim(), &system, &user, true).await,
        other => Err(format!("Unknown provider '{}'", other)),
    }
    .map_err(|e| {
        error!("Study guide failed for session {}: {}", session_id, e);
        e
    })?;

    let guide = study_guide::parse(&text).map_err(|e| {
        error!("Study guide for session {} could not be read: {}", session_id, e);
        e
    })?;
    let content = serde_json::to_string(&guide).map_err(|e| e.to_string())?;
    repository::save_study_guide(&pool, session_id, &content, &provider).await.map_err(|e| e.to_string())?;
    let stored = repository::get_study_guide(&pool, session_id).await.map_err(|e| e.to_string())?
        .ok_or("The study guide was not saved")?;
    Ok(StudyGuideResponse { guide, provider, created_at: stored.created_at })
}

/// Opens the folder that holds the app's log file and returns its path.
#[tauri::command]
fn open_logs_folder(app: tauri::AppHandle) -> Result<String, String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = app.path().app_log_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.to_string_lossy().to_string();
    app.opener().open_path(path.clone(), None::<&str>).map_err(|e| e.to_string())?;
    Ok(path)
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
        // Info and above only: the database and HTTP libraries are very chatty at debug level.
        .plugin(tauri_plugin_log::Builder::new().level(log::LevelFilter::Info).build())
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
            let pool = tauri::async_runtime::block_on(async {
                db::init(app_data_dir).await.expect("Failed to initialize database")
            });
            if let Err(e) = tauri::async_runtime::block_on(secrets::migrate_plaintext_secrets(&pool, &secrets::KeyringStore)) {
                error!("Could not move API keys to the keyring; they stay in the database for now: {}", e);
            }
            match tauri::async_runtime::block_on(repository::mark_interrupted_translations(&pool)) {
                Ok(0) => {}
                Ok(n) => info!("Marked {} unfinished translation(s) as interrupted", n),
                Err(e) => error!("Could not check for unfinished translations: {}", e),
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
        .invoke_handler(tauri::generate_handler![create_session, get_sessions, save_phrase, get_phrases, toggle_favorite, get_user_guid, get_settings, save_settings, get_secret_storage, get_last_session, set_last_session, retry_translation, open_logs_folder, finish_session, get_review_phrases, reorder_phrases, get_study_guide, generate_study_guide, update_phrase, delete_phrase, update_session, delete_session, get_session_languages, set_session_languages, get_due_reviews, count_due_reviews, grade_review])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn claude_body_without_schema_is_plain_text() {
        let body = claude_body("sys", "hola", 4096, None);
        assert_eq!(body["model"], CLAUDE_MODEL);
        assert_eq!(body["output_config"], json!({"effort": "low"}));
        assert_eq!(body["messages"][0]["content"], "hola");
    }

    #[test]
    fn claude_body_with_schema_requests_structured_output() {
        let body = claude_body("sys", "phrases", 16000, Some(json!({"type": "object"})));
        assert_eq!(body["max_tokens"], 16000);
        assert_eq!(body["output_config"]["format"], json!({"type": "json_schema", "schema": {"type": "object"}}));
        assert_eq!(body["output_config"]["effort"], "low");
    }

    #[test]
    fn translation_input_without_context_is_the_tagged_phrase() {
        assert_eq!(translation_input("plunges", None), "<phrase>\nplunges\n</phrase>");
        assert_eq!(translation_input("plunges", Some("   ")), "<phrase>\nplunges\n</phrase>");
    }

    #[test]
    fn translation_input_with_context_puts_it_before_the_phrase() {
        assert_eq!(
            translation_input("plunges", Some(" The tower plunges into the earth. ")),
            "<context>\nThe tower plunges into the earth.\n</context>\n<phrase>\nplunges\n</phrase>"
        );
    }

    #[test]
    fn system_prompt_says_to_translate_only_the_phrase() {
        let p = system_prompt("EN", "ES");
        assert!(p.contains("never translate the context"));
        assert!(p.contains("no quotation marks, notes, explanations or corrections"));
    }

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
        assert_eq!(err, "Gemini API error: API key not valid");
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
        assert_eq!(err, "Claude API error (401): invalid x-api-key. Check your Claude API key in Settings.");
    }

    #[test]
    fn claude_low_credit_gets_a_billing_hint() {
        let resp = json!({"type": "error", "error": {"type": "invalid_request_error", "message": "Your credit balance is too low to access the Anthropic API."}});
        let err = parse_claude_response(400, &resp).unwrap_err();
        assert!(err.contains("credit balance is too low") && err.contains("Billing"), "{err}");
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
