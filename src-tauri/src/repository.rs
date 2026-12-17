use sqlx::{SqlitePool, FromRow};
use serde::{Serialize, Deserialize};
use crate::spaced::{self, Grade, ReviewState};

#[derive(Serialize, Deserialize, Debug, FromRow)]
pub struct Session {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub init_page: Option<i64>,
    pub finish_page: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
    pub is_favorite: bool,
    pub finished_at: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, FromRow, Clone)]
pub struct Translation {
    pub id: i64,
    pub phrase_id: i64,
    pub language_code: String,
    pub translated_text: String,
    pub created_at: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PhraseWithTranslations {
    #[serde(flatten)]
    pub phrase: Phrase,
    pub translations: Vec<Translation>,
}

#[derive(Serialize, Deserialize, Debug, FromRow, Clone)]
pub struct Phrase {
    pub id: i64,
    pub session_id: i64,
    pub phrase: String,
    pub created_at: String,
    pub translation_error: Option<String>,
    pub context: Option<String>,
}

const PHRASE_COLUMNS: &str = "id, session_id, phrase, created_at, translation_error, context";

/// Longest context kept with a phrase: enough for a sentence or two. Keeping it short keeps
/// the app a study tool for brief quotes, not a way to copy a book.
pub const MAX_CONTEXT_CHARS: usize = 500;

/// Trims a context; empty becomes None, and one longer than MAX_CONTEXT_CHARS is rejected.
pub fn normalize_context(context: Option<&str>) -> Result<Option<String>, String> {
    let Some(text) = context.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    let chars = text.chars().count();
    if chars > MAX_CONTEXT_CHARS {
        return Err(format!(
            "The context is too long ({} characters). Keep it to a sentence or two, at most {} characters.",
            chars, MAX_CONTEXT_CHARS
        ));
    }
    Ok(Some(text.to_string()))
}

pub async fn create_session(
    pool: &SqlitePool, 
    name: &str, 
    description: Option<&str>, 
    init_page: Option<i64>, 
    finish_page: Option<i64>
) -> Result<i64, sqlx::Error> {
    // A new session starts with the languages of the most recently active session,
    // so a reader who always reads in the same languages doesn't have to pick them again.
    let result = sqlx::query(
        "INSERT INTO sessions (name, description, init_page, finish_page, source_lang, target_lang) \
         SELECT ?, ?, ?, ?, langs.source_lang, langs.target_lang \
         FROM (SELECT NULL) LEFT JOIN (\
             SELECT source_lang, target_lang FROM sessions \
             WHERE source_lang IS NOT NULL AND target_lang IS NOT NULL \
             ORDER BY updated_at DESC, id DESC LIMIT 1\
         ) AS langs"
    )
    .bind(name)
    .bind(description)
    .bind(init_page)
    .bind(finish_page)
    .execute(pool)
    .await?;

    Ok(result.last_insert_rowid())
}

pub async fn get_sessions(pool: &SqlitePool) -> Result<Vec<Session>, sqlx::Error> {
    let sessions = sqlx::query_as::<_, Session>(
        &format!("SELECT {} FROM sessions ORDER BY is_favorite DESC, updated_at DESC", SESSION_COLUMNS)
    )
    .fetch_all(pool)
    .await?;

    Ok(sessions)
}

const SESSION_COLUMNS: &str = "id, name, description, init_page, finish_page, created_at, updated_at, is_favorite, finished_at";

/// Settings key holding the id of the session last opened for capturing.
pub const LAST_SESSION_KEY: &str = "lastSessionId";

pub async fn get_session(pool: &SqlitePool, id: i64) -> Result<Option<Session>, sqlx::Error> {
    sqlx::query_as::<_, Session>(&format!("SELECT {} FROM sessions WHERE id = ?", SESSION_COLUMNS))
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn set_last_session(pool: &SqlitePool, session_id: i64) -> Result<(), sqlx::Error> {
    set_setting(pool, LAST_SESSION_KEY, &session_id.to_string()).await
}

/// The session last opened for capturing. If none was recorded, or it no longer exists,
/// falls back to the most recently active session. None only when there are no sessions.
pub async fn get_last_session(pool: &SqlitePool) -> Result<Option<Session>, sqlx::Error> {
    let stored: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(LAST_SESSION_KEY)
        .fetch_optional(pool)
        .await?;
    if let Some(id) = stored.and_then(|(v,)| v.parse::<i64>().ok()) {
        if let Some(session) = get_session(pool, id).await? {
            return Ok(Some(session));
        }
    }
    sqlx::query_as::<_, Session>(&format!(
        "SELECT {} FROM sessions ORDER BY updated_at DESC, id DESC LIMIT 1", SESSION_COLUMNS
    ))
    .fetch_optional(pool)
    .await
}

pub const DEFAULT_SOURCE_LANG: &str = "ES";
pub const DEFAULT_TARGET_LANG: &str = "EN-US";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionLanguages {
    pub source_lang: String,
    pub target_lang: String,
}

/// The languages to capture with in a session: its own, else those of the most recently
/// active session that has some, else the defaults (Spanish → English).
pub async fn get_session_languages(pool: &SqlitePool, session_id: i64) -> Result<SessionLanguages, sqlx::Error> {
    let own: Option<(Option<String>, Option<String>)> =
        sqlx::query_as("SELECT source_lang, target_lang FROM sessions WHERE id = ?")
            .bind(session_id)
            .fetch_optional(pool)
            .await?;
    if let Some((Some(source_lang), Some(target_lang))) = own {
        return Ok(SessionLanguages { source_lang, target_lang });
    }
    let recent: Option<(String, String)> = sqlx::query_as(
        "SELECT source_lang, target_lang FROM sessions \
         WHERE source_lang IS NOT NULL AND target_lang IS NOT NULL \
         ORDER BY updated_at DESC, id DESC LIMIT 1"
    )
    .fetch_optional(pool)
    .await?;
    Ok(match recent {
        Some((source_lang, target_lang)) => SessionLanguages { source_lang, target_lang },
        None => SessionLanguages {
            source_lang: DEFAULT_SOURCE_LANG.into(),
            target_lang: DEFAULT_TARGET_LANG.into(),
        },
    })
}

/// Remembers the languages chosen for a session. Returns false if it does not exist.
pub async fn set_session_languages(pool: &SqlitePool, session_id: i64, source_lang: &str, target_lang: &str) -> Result<bool, String> {
    let valid = |code: &str| !code.is_empty() && code.len() <= 10 && code.chars().all(|c| c.is_ascii_alphabetic() || c == '-');
    if !valid(source_lang) || !valid(target_lang) {
        return Err(format!("Invalid language code: {} → {}", source_lang, target_lang));
    }
    let result = sqlx::query("UPDATE sessions SET source_lang = ?, target_lang = ? WHERE id = ?")
        .bind(source_lang)
        .bind(target_lang)
        .bind(session_id)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(result.rows_affected() > 0)
}

/// Renames a session and changes its description. Returns false if it does not exist.
pub async fn update_session(pool: &SqlitePool, id: i64, name: &str, description: Option<&str>) -> Result<bool, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("The session name cannot be empty".into());
    }
    let description = description.map(str::trim).filter(|d| !d.is_empty());
    let result = sqlx::query("UPDATE sessions SET name = ?, description = ? WHERE id = ?")
        .bind(name)
        .bind(description)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(result.rows_affected() > 0)
}

/// Deletes a session with its phrases, translations and study guide (ON DELETE CASCADE).
/// If it was the last session opened, that setting is cleared too.
pub async fn delete_session(pool: &SqlitePool, id: i64) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let result = sqlx::query("DELETE FROM sessions WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM settings WHERE key = ? AND value = ?")
        .bind(LAST_SESSION_KEY)
        .bind(id.to_string())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(result.rows_affected() > 0)
}

pub async fn toggle_favorite_session(pool: &SqlitePool, session_id: i64, is_favorite: bool) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sessions SET is_favorite = ? WHERE id = ?")
        .bind(is_favorite)
        .bind(session_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn save_phrase(pool: &SqlitePool, session_id: i64, phrase: &str, context: Option<&str>) -> Result<i64, String> {
    let context = normalize_context(context)?;
    let db = |e: sqlx::Error| e.to_string();
    let mut tx = pool.begin().await.map_err(db)?;
    let result = sqlx::query(
        "INSERT INTO phrases (session_id, phrase, context) VALUES (?, ?, ?)"
    )
    .bind(session_id)
    .bind(phrase)
    .bind(context)
    .execute(&mut *tx)
    .await
    .map_err(db)?;

    // Mark the session as active now, so "recent" ordering follows activity.
    // Capturing into a finished session reopens it.
    sqlx::query("UPDATE sessions SET updated_at = CURRENT_TIMESTAMP, finished_at = NULL WHERE id = ?")
        .bind(session_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;

    Ok(result.last_insert_rowid())
}

pub async fn get_phrases_with_translations(pool: &SqlitePool, session_id: i64) -> Result<Vec<PhraseWithTranslations>, sqlx::Error> {
    let phrases = sqlx::query_as::<_, Phrase>(
        &format!("SELECT {} FROM phrases WHERE session_id = ? ORDER BY created_at DESC", PHRASE_COLUMNS)
    )
    .bind(session_id)
    .fetch_all(pool)
    .await?;
    with_translations(pool, phrases).await
}

/// Phrases in reading order: the manual order set on the review screen, otherwise
/// the order they were captured in. Phrases added after a reorder go at the end.
pub async fn get_review_phrases(pool: &SqlitePool, session_id: i64) -> Result<Vec<PhraseWithTranslations>, sqlx::Error> {
    let phrases = sqlx::query_as::<_, Phrase>(
        &format!("SELECT {} FROM phrases WHERE session_id = ? ORDER BY position IS NULL, position, id", PHRASE_COLUMNS)
    )
    .bind(session_id)
    .fetch_all(pool)
    .await?;
    with_translations(pool, phrases).await
}

/// Saves a manual reading order. `ordered_ids` must be exactly the session's phrases.
pub async fn reorder_phrases(pool: &SqlitePool, session_id: i64, ordered_ids: &[i64]) -> Result<(), String> {
    let mut current: Vec<i64> = sqlx::query_as::<_, (i64,)>("SELECT id FROM phrases WHERE session_id = ?")
        .bind(session_id)
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(id,)| id)
        .collect();
    let mut requested = ordered_ids.to_vec();
    current.sort_unstable();
    requested.sort_unstable();
    if current != requested {
        return Err("The new order must list every phrase of the session exactly once".into());
    }

    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    for (position, id) in ordered_ids.iter().enumerate() {
        sqlx::query("UPDATE phrases SET position = ? WHERE id = ? AND session_id = ?")
            .bind(position as i64)
            .bind(id)
            .bind(session_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }
    tx.commit().await.map_err(|e| e.to_string())
}

pub async fn finish_session(pool: &SqlitePool, session_id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sessions SET finished_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(session_id)
        .execute(pool)
        .await?;
    Ok(())
}

#[derive(Serialize, Deserialize, Debug, FromRow, Clone)]
pub struct StoredStudyGuide {
    pub content: String,
    pub provider: String,
    pub created_at: String,
}

pub async fn get_study_guide(pool: &SqlitePool, session_id: i64) -> Result<Option<StoredStudyGuide>, sqlx::Error> {
    sqlx::query_as::<_, StoredStudyGuide>("SELECT content, provider, created_at FROM study_guides WHERE session_id = ?")
        .bind(session_id)
        .fetch_optional(pool)
        .await
}

/// Saves the study guide, replacing any earlier one for the session.
pub async fn save_study_guide(pool: &SqlitePool, session_id: i64, content: &str, provider: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO study_guides (session_id, content, provider) VALUES (?, ?, ?) \
         ON CONFLICT(session_id) DO UPDATE SET content = excluded.content, provider = excluded.provider, created_at = CURRENT_TIMESTAMP"
    )
    .bind(session_id)
    .bind(content)
    .bind(provider)
    .execute(pool)
    .await?;
    Ok(())
}

async fn with_translations(pool: &SqlitePool, phrases: Vec<Phrase>) -> Result<Vec<PhraseWithTranslations>, sqlx::Error> {
    let mut result = Vec::new();
    for phrase in phrases {
        let translations = sqlx::query_as::<_, Translation>(
            "SELECT id, phrase_id, language_code, translated_text, created_at FROM translations WHERE phrase_id = ?"
        )
        .bind(phrase.id)
        .fetch_all(pool)
        .await?;

        result.push(PhraseWithTranslations {
            phrase,
            translations,
        });
    }

    Ok(result)
}

/// Changes a phrase's text and context. Its old translations and error are removed, since
/// they no longer match; the caller translates it again. Returns the updated phrase, or
/// None if it does not exist.
pub async fn update_phrase(pool: &SqlitePool, id: i64, text: &str, context: Option<&str>) -> Result<Option<Phrase>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("The phrase cannot be empty".into());
    }
    let context = normalize_context(context)?;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let result = sqlx::query("UPDATE phrases SET phrase = ?, context = ?, translation_error = NULL WHERE id = ?")
        .bind(text)
        .bind(context)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    if result.rows_affected() == 0 {
        return Ok(None);
    }
    sqlx::query("DELETE FROM translations WHERE phrase_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    // An edited phrase is a different card: its spaced review starts over.
    sqlx::query("DELETE FROM reviews WHERE phrase_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("UPDATE sessions SET updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT session_id FROM phrases WHERE id = ?)")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    get_phrase(pool, id).await.map_err(|e| e.to_string())
}

/// Deletes a phrase and its translations (ON DELETE CASCADE).
pub async fn delete_phrase(pool: &SqlitePool, id: i64) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM phrases WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn get_phrase(pool: &SqlitePool, id: i64) -> Result<Option<Phrase>, sqlx::Error> {
    sqlx::query_as::<_, Phrase>(&format!("SELECT {} FROM phrases WHERE id = ?", PHRASE_COLUMNS))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// Records why translating a phrase failed, or clears it with None.
pub async fn set_translation_error(pool: &SqlitePool, phrase_id: i64, error: Option<&str>) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE phrases SET translation_error = ? WHERE id = ?")
        .bind(error)
        .bind(phrase_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Message stored for phrases whose translation never finished.
pub const INTERRUPTED_MESSAGE: &str = "Translation was interrupted. Retry to translate it.";

/// At startup no translation can be running, so any phrase with neither a translation
/// nor an error was interrupted (app closed mid-request, or saved by an older version).
/// Marks them so the UI offers Retry instead of showing "Translating..." forever.
pub async fn mark_interrupted_translations(pool: &SqlitePool) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE phrases SET translation_error = ? \
         WHERE translation_error IS NULL AND id NOT IN (SELECT phrase_id FROM translations)"
    )
    .bind(INTERRUPTED_MESSAGE)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

pub async fn save_translation(pool: &SqlitePool, phrase_id: i64, language_code: &str, translated_text: &str) -> Result<i64, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO translations (phrase_id, language_code, translated_text) VALUES (?, ?, ?)"
    )
    .bind(phrase_id)
    .bind(language_code)
    .bind(translated_text)
    .execute(pool)
    .await?;

    Ok(result.last_insert_rowid())
}

/// A phrase due for spaced review, with what each grade would schedule.
#[derive(Serialize, Debug, Clone)]
pub struct DueReview {
    #[serde(flatten)]
    pub phrase: PhraseWithTranslations,
    pub session_name: String,
    /// Never reviewed before.
    pub is_new: bool,
    /// Days until the next review for Again, Hard, Good and Easy.
    pub next_intervals: [i64; 4],
}

#[derive(FromRow)]
struct DueRow {
    id: i64,
    session_id: i64,
    phrase: String,
    created_at: String,
    translation_error: Option<String>,
    context: Option<String>,
    session_name: String,
    interval_days: Option<i64>,
    ease: Option<f64>,
    repetitions: Option<i64>,
    lapses: Option<i64>,
}

/// Phrases due today: translated (there is an answer to check) and either never reviewed
/// or scheduled for today or earlier. Optionally limited to one session (`?2`). `?1` is
/// today's local date. Uses aliases p (phrases) and r (reviews).
const DUE_CONDITION: &str = "EXISTS (SELECT 1 FROM translations t WHERE t.phrase_id = p.id) \
     AND (r.phrase_id IS NULL OR r.due_on <= ?1) \
     AND (?2 IS NULL OR p.session_id = ?2)";

async fn today(pool: &SqlitePool) -> Result<String, sqlx::Error> {
    sqlx::query_as::<_, (String,)>("SELECT date('now', 'localtime')").fetch_one(pool).await.map(|(d,)| d)
}

/// The phrases to review now: overdue ones first, then new ones in reading order.
/// `limit` None returns them all.
pub async fn get_due_reviews(pool: &SqlitePool, session_id: Option<i64>, limit: Option<i64>) -> Result<Vec<DueReview>, sqlx::Error> {
    let rows = sqlx::query_as::<_, DueRow>(&format!(
        "SELECT p.id, p.session_id, p.phrase, p.created_at, p.translation_error, p.context, s.name AS session_name, \
                r.interval_days, r.ease, r.repetitions, r.lapses \
         FROM phrases p JOIN sessions s ON s.id = p.session_id LEFT JOIN reviews r ON r.phrase_id = p.id \
         WHERE {} \
         ORDER BY r.phrase_id IS NULL, r.due_on, p.session_id, p.position IS NULL, p.position, p.id \
         LIMIT ?3",
        DUE_CONDITION
    ))
    .bind(today(pool).await?)
    .bind(session_id)
    .bind(limit.unwrap_or(-1))
    .fetch_all(pool)
    .await?;

    let mut due = Vec::with_capacity(rows.len());
    for row in rows {
        let state = match (row.interval_days, row.ease, row.repetitions, row.lapses) {
            (Some(interval_days), Some(ease), Some(repetitions), Some(lapses)) => Some(ReviewState { interval_days, ease, repetitions, lapses }),
            _ => None,
        };
        let phrase = Phrase {
            id: row.id,
            session_id: row.session_id,
            phrase: row.phrase,
            created_at: row.created_at,
            translation_error: row.translation_error,
            context: row.context,
        };
        let phrase = with_translations(pool, vec![phrase]).await?.remove(0);
        due.push(DueReview {
            phrase,
            session_name: row.session_name,
            is_new: state.is_none(),
            next_intervals: spaced::preview(state.unwrap_or_else(ReviewState::new_card)),
        });
    }
    Ok(due)
}

/// How many phrases are due today, in every session or in one.
pub async fn count_due_reviews(pool: &SqlitePool, session_id: Option<i64>) -> Result<i64, sqlx::Error> {
    sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT COUNT(*) FROM phrases p LEFT JOIN reviews r ON r.phrase_id = p.id WHERE {}",
        DUE_CONDITION
    ))
    .bind(today(pool).await?)
    .bind(session_id)
    .fetch_one(pool)
    .await
    .map(|(n,)| n)
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct GradeOutcome {
    pub interval_days: i64,
    /// Local date from which the phrase is due again.
    pub due_on: String,
}

/// Records a review of a phrase and schedules the next one. Errors if the phrase does not exist.
pub async fn grade_review(pool: &SqlitePool, phrase_id: i64, grade: Grade) -> Result<GradeOutcome, String> {
    let db = |e: sqlx::Error| e.to_string();
    let mut tx = pool.begin().await.map_err(db)?;
    let exists: Option<(i64,)> = sqlx::query_as("SELECT id FROM phrases WHERE id = ?")
        .bind(phrase_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
    if exists.is_none() {
        return Err(format!("Phrase {} not found", phrase_id));
    }
    let state = sqlx::query_as::<_, (i64, f64, i64, i64)>(
        "SELECT interval_days, ease, repetitions, lapses FROM reviews WHERE phrase_id = ?"
    )
    .bind(phrase_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .map(|(interval_days, ease, repetitions, lapses)| ReviewState { interval_days, ease, repetitions, lapses })
    .unwrap_or_else(ReviewState::new_card);

    let next = spaced::next_review(state, grade);
    let (due_on,): (String,) = sqlx::query_as(
        "INSERT INTO reviews (phrase_id, due_on, interval_days, ease, repetitions, lapses) \
         VALUES (?1, date('now', 'localtime', printf('+%d days', ?2)), ?2, ?3, ?4, ?5) \
         ON CONFLICT(phrase_id) DO UPDATE SET due_on = excluded.due_on, interval_days = excluded.interval_days, \
             ease = excluded.ease, repetitions = excluded.repetitions, lapses = excluded.lapses, \
             last_reviewed_at = CURRENT_TIMESTAMP \
         RETURNING due_on"
    )
    .bind(phrase_id)
    .bind(next.interval_days)
    .bind(next.ease)
    .bind(next.repetitions)
    .bind(next.lapses)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(GradeOutcome { interval_days: next.interval_days, due_on })
}

pub async fn get_settings(pool: &SqlitePool) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as::<_, (String, String)>("SELECT key, value FROM settings")
        .fetch_all(pool)
        .await
}

pub async fn set_setting(pool: &SqlitePool, key: &str, value: &str) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
        .bind(key)
        .bind(value)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn delete_setting(pool: &SqlitePool, key: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM settings WHERE key = ?")
        .bind(key)
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    /// A fresh in-memory database with every migration applied.
    async fn test_pool() -> SqlitePool {
        // One connection: each new connection to :memory: would be a separate, empty database.
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("open in-memory database");
        sqlx::migrate!("./migrations").run(&pool).await.expect("run migrations");
        pool
    }

    #[tokio::test]
    async fn migrations_create_default_session() {
        let pool = test_pool().await;
        let sessions = get_sessions(&pool).await.unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].name, "Default Session");
    }

    #[tokio::test]
    async fn create_session_stores_fields() {
        let pool = test_pool().await;
        let id = create_session(&pool, "Libro", Some("Capítulo 1"), Some(10), Some(25)).await.unwrap();
        let s = get_sessions(&pool).await.unwrap().into_iter().find(|s| s.id == id).unwrap();
        assert_eq!(s.name, "Libro");
        assert_eq!(s.description.as_deref(), Some("Capítulo 1"));
        assert_eq!((s.init_page, s.finish_page), (Some(10), Some(25)));
        assert!(!s.is_favorite);
    }

    #[tokio::test]
    async fn favorite_sessions_are_listed_first() {
        let pool = test_pool().await;
        let id = create_session(&pool, "Favorita", None, None, None).await.unwrap();
        toggle_favorite_session(&pool, id, true).await.unwrap();
        let sessions = get_sessions(&pool).await.unwrap();
        assert_eq!(sessions[0].id, id);
        assert!(sessions[0].is_favorite);

        toggle_favorite_session(&pool, id, false).await.unwrap();
        let s = get_sessions(&pool).await.unwrap().into_iter().find(|s| s.id == id).unwrap();
        assert!(!s.is_favorite);
    }

    #[tokio::test]
    async fn phrases_come_back_with_their_translations() {
        let pool = test_pool().await;
        let session = create_session(&pool, "S", None, None, None).await.unwrap();
        let phrase = save_phrase(&pool, session, "buenos días", None).await.unwrap();
        save_translation(&pool, phrase, "EN-US", "good morning").await.unwrap();

        let phrases = get_phrases_with_translations(&pool, session).await.unwrap();
        assert_eq!(phrases.len(), 1);
        assert_eq!(phrases[0].phrase.phrase, "buenos días");
        assert_eq!(phrases[0].translations.len(), 1);
        assert_eq!(phrases[0].translations[0].language_code, "EN-US");
        assert_eq!(phrases[0].translations[0].translated_text, "good morning");
    }

    #[tokio::test]
    async fn phrases_are_scoped_to_their_session() {
        let pool = test_pool().await;
        let a = create_session(&pool, "A", None, None, None).await.unwrap();
        let b = create_session(&pool, "B", None, None, None).await.unwrap();
        save_phrase(&pool, a, "uno", None).await.unwrap();
        assert_eq!(get_phrases_with_translations(&pool, a).await.unwrap().len(), 1);
        assert!(get_phrases_with_translations(&pool, b).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn saving_a_phrase_marks_the_session_as_recently_active() {
        let pool = test_pool().await;
        let old = create_session(&pool, "Old", None, None, None).await.unwrap();
        let new = create_session(&pool, "New", None, None, None).await.unwrap();
        sqlx::query("UPDATE sessions SET updated_at = '2000-01-01 00:00:00'")
            .execute(&pool).await.unwrap();

        save_phrase(&pool, old, "hola", None).await.unwrap();

        let sessions = get_sessions(&pool).await.unwrap();
        assert_eq!(sessions[0].id, old, "the session with the newest phrase comes first");
        assert_ne!(sessions[0].updated_at, "2000-01-01 00:00:00");
        let untouched = sessions.iter().find(|s| s.id == new).unwrap();
        assert_eq!(untouched.updated_at, "2000-01-01 00:00:00");
    }

    #[tokio::test]
    async fn last_session_is_the_one_last_opened() {
        let pool = test_pool().await;
        let a = create_session(&pool, "A", None, None, None).await.unwrap();
        let b = create_session(&pool, "B", None, None, None).await.unwrap();
        save_phrase(&pool, b, "más reciente", None).await.unwrap();

        set_last_session(&pool, a).await.unwrap();
        assert_eq!(get_last_session(&pool).await.unwrap().unwrap().id, a);
    }

    #[tokio::test]
    async fn last_session_falls_back_to_most_recently_active() {
        let pool = test_pool().await;
        let a = create_session(&pool, "A", None, None, None).await.unwrap();
        let b = create_session(&pool, "B", None, None, None).await.unwrap();
        sqlx::query("UPDATE sessions SET updated_at = '2000-01-01 00:00:00'").execute(&pool).await.unwrap();
        save_phrase(&pool, a, "hola", None).await.unwrap();

        // Nothing recorded yet.
        assert_eq!(get_last_session(&pool).await.unwrap().unwrap().id, a);

        // Recorded session no longer exists.
        set_last_session(&pool, 9999).await.unwrap();
        assert_eq!(get_last_session(&pool).await.unwrap().unwrap().id, a);

        // Garbage in the setting is ignored too.
        set_setting(&pool, LAST_SESSION_KEY, "not-a-number").await.unwrap();
        assert_eq!(get_last_session(&pool).await.unwrap().unwrap().id, a);
        let _ = b;
    }

    #[tokio::test]
    async fn last_session_is_none_without_sessions() {
        let pool = test_pool().await;
        sqlx::query("DELETE FROM sessions").execute(&pool).await.unwrap();
        assert!(get_last_session(&pool).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn translation_error_is_saved_and_cleared() {
        let pool = test_pool().await;
        let session = create_session(&pool, "S", None, None, None).await.unwrap();
        let id = save_phrase(&pool, session, "hola", None).await.unwrap();
        assert_eq!(get_phrase(&pool, id).await.unwrap().unwrap().translation_error, None);

        set_translation_error(&pool, id, Some("No API key")).await.unwrap();
        let phrases = get_phrases_with_translations(&pool, session).await.unwrap();
        assert_eq!(phrases[0].phrase.translation_error.as_deref(), Some("No API key"));

        set_translation_error(&pool, id, None).await.unwrap();
        assert_eq!(get_phrase(&pool, id).await.unwrap().unwrap().translation_error, None);
    }

    #[tokio::test]
    async fn only_unfinished_phrases_are_marked_interrupted() {
        let pool = test_pool().await;
        let session = create_session(&pool, "S", None, None, None).await.unwrap();
        let pending = save_phrase(&pool, session, "pendiente", None).await.unwrap();
        let translated = save_phrase(&pool, session, "traducida", None).await.unwrap();
        save_translation(&pool, translated, "EN-US", "translated").await.unwrap();
        let failed = save_phrase(&pool, session, "fallida", None).await.unwrap();
        set_translation_error(&pool, failed, Some("No API key")).await.unwrap();

        assert_eq!(mark_interrupted_translations(&pool).await.unwrap(), 1);

        let error_of = |id| { let pool = pool.clone(); async move { get_phrase(&pool, id).await.unwrap().unwrap().translation_error } };
        assert_eq!(error_of(pending).await.as_deref(), Some(INTERRUPTED_MESSAGE));
        assert_eq!(error_of(translated).await, None);
        assert_eq!(error_of(failed).await.as_deref(), Some("No API key"));
    }

    #[tokio::test]
    async fn get_phrase_returns_none_for_missing_id() {
        let pool = test_pool().await;
        assert!(get_phrase(&pool, 9999).await.unwrap().is_none());
    }

    #[test]
    fn normalize_context_trims_and_caps_length() {
        assert_eq!(normalize_context(None).unwrap(), None);
        assert_eq!(normalize_context(Some("   ")).unwrap(), None);
        assert_eq!(normalize_context(Some("  a sentence.  ")).unwrap(), Some("a sentence.".into()));
        // The limit counts characters, not bytes: accented text is not penalized.
        let at_limit = "é".repeat(MAX_CONTEXT_CHARS);
        assert_eq!(normalize_context(Some(&at_limit)).unwrap(), Some(at_limit.clone()));
        let too_long = "é".repeat(MAX_CONTEXT_CHARS + 1);
        assert!(normalize_context(Some(&too_long)).unwrap_err().contains("too long"));
    }

    #[tokio::test]
    async fn phrase_context_is_saved_edited_and_cleared() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let id = save_phrase(&pool, s, "plunges", Some("  The tower plunges into the earth.  ")).await.unwrap();
        assert_eq!(get_phrase(&pool, id).await.unwrap().unwrap().context.as_deref(), Some("The tower plunges into the earth."));

        let updated = update_phrase(&pool, id, "plunges into", Some("It plunges into the dark.")).await.unwrap().unwrap();
        assert_eq!(updated.context.as_deref(), Some("It plunges into the dark."));

        let cleared = update_phrase(&pool, id, "plunges into", Some("")).await.unwrap().unwrap();
        assert_eq!(cleared.context, None);
    }

    #[tokio::test]
    async fn too_long_context_is_rejected_and_nothing_is_saved() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let long = "x".repeat(MAX_CONTEXT_CHARS + 1);
        assert!(save_phrase(&pool, s, "phrase", Some(&long)).await.is_err());
        assert!(get_phrases_with_translations(&pool, s).await.unwrap().is_empty());

        let id = save_phrase(&pool, s, "phrase", Some("short")).await.unwrap();
        assert!(update_phrase(&pool, id, "phrase", Some(&long)).await.is_err());
        assert_eq!(get_phrase(&pool, id).await.unwrap().unwrap().context.as_deref(), Some("short"));
    }

    fn langs(source: &str, target: &str) -> SessionLanguages {
        SessionLanguages { source_lang: source.into(), target_lang: target.into() }
    }

    #[tokio::test]
    async fn session_languages_default_to_spanish_english() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        assert_eq!(get_session_languages(&pool, s).await.unwrap(), langs("ES", "EN-US"));
    }

    #[tokio::test]
    async fn session_languages_are_remembered_per_session() {
        let pool = test_pool().await;
        let a = create_session(&pool, "A", None, None, None).await.unwrap();
        let b = create_session(&pool, "B", None, None, None).await.unwrap();
        assert!(set_session_languages(&pool, a, "EN", "ES").await.unwrap());
        assert!(set_session_languages(&pool, b, "FR", "PT-BR").await.unwrap());

        assert_eq!(get_session_languages(&pool, a).await.unwrap(), langs("EN", "ES"));
        assert_eq!(get_session_languages(&pool, b).await.unwrap(), langs("FR", "PT-BR"));
    }

    #[tokio::test]
    async fn new_sessions_start_with_the_most_recent_languages() {
        let pool = test_pool().await;
        let old = create_session(&pool, "Old", None, None, None).await.unwrap();
        set_session_languages(&pool, old, "IT", "ES").await.unwrap();
        save_phrase(&pool, old, "ciao", None).await.unwrap(); // most recently active

        let new = create_session(&pool, "New", None, None, None).await.unwrap();
        assert_eq!(get_session_languages(&pool, new).await.unwrap(), langs("IT", "ES"));
        // Copied at creation: changing the old session later does not change the new one.
        set_session_languages(&pool, old, "FR", "ES").await.unwrap();
        assert_eq!(get_session_languages(&pool, new).await.unwrap(), langs("IT", "ES"));
    }

    #[tokio::test]
    async fn older_sessions_without_languages_use_the_most_recent_ones() {
        let pool = test_pool().await;
        let legacy = create_session(&pool, "Legacy", None, None, None).await.unwrap();
        let other = create_session(&pool, "Other", None, None, None).await.unwrap();
        set_session_languages(&pool, other, "EN", "ES").await.unwrap();
        assert_eq!(get_session_languages(&pool, legacy).await.unwrap(), langs("EN", "ES"));
    }

    #[tokio::test]
    async fn set_session_languages_validates_codes() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        assert!(set_session_languages(&pool, s, "", "ES").await.is_err());
        assert!(set_session_languages(&pool, s, "EN'; DROP", "ES").await.is_err());
        assert!(!set_session_languages(&pool, 9999, "EN", "ES").await.unwrap());
        assert_eq!(get_session_languages(&pool, s).await.unwrap(), langs("ES", "EN-US"));
    }

    async fn translation_count(pool: &SqlitePool) -> i64 {
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM translations").fetch_one(pool).await.unwrap().0
    }

    #[tokio::test]
    async fn update_phrase_changes_text_and_drops_old_translation_and_error() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let id = save_phrase(&pool, s, "helo world", None).await.unwrap();
        save_translation(&pool, id, "ES", "hola mundo").await.unwrap();
        set_translation_error(&pool, id, Some("old error")).await.unwrap();

        let updated = update_phrase(&pool, id, "  hello world  ", None).await.unwrap().unwrap();
        assert_eq!(updated.phrase, "hello world");
        assert_eq!(updated.translation_error, None);
        assert_eq!(translation_count(&pool).await, 0);
    }

    #[tokio::test]
    async fn update_phrase_rejects_empty_text_and_reports_missing_phrase() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let id = save_phrase(&pool, s, "texto", None).await.unwrap();

        assert!(update_phrase(&pool, id, "   ", None).await.is_err());
        assert_eq!(get_phrase(&pool, id).await.unwrap().unwrap().phrase, "texto");
        assert!(update_phrase(&pool, 9999, "x", None).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn delete_phrase_removes_its_translations_and_nothing_else() {
        let pool = test_pool().await;
        let a = create_session(&pool, "A", None, None, None).await.unwrap();
        let b = create_session(&pool, "B", None, None, None).await.unwrap();
        let pa = save_phrase(&pool, a, "en A", None).await.unwrap();
        let pb = save_phrase(&pool, b, "en B", None).await.unwrap();
        save_translation(&pool, pa, "ES", "traducción A").await.unwrap();
        save_translation(&pool, pb, "ES", "traducción B").await.unwrap();

        assert!(delete_phrase(&pool, pa).await.unwrap());
        assert!(get_phrase(&pool, pa).await.unwrap().is_none());
        assert_eq!(translation_count(&pool).await, 1);
        assert_eq!(get_phrases_with_translations(&pool, b).await.unwrap().len(), 1);
        assert!(!delete_phrase(&pool, pa).await.unwrap()); // already gone
    }

    #[tokio::test]
    async fn update_session_renames_and_validates() {
        let pool = test_pool().await;
        let s = create_session(&pool, "Old", Some("desc"), None, None).await.unwrap();

        assert!(update_session(&pool, s, " New name ", Some("  ")).await.unwrap());
        let session = get_session(&pool, s).await.unwrap().unwrap();
        assert_eq!(session.name, "New name");
        assert_eq!(session.description, None);

        assert!(update_session(&pool, s, "  ", None).await.is_err());
        assert!(!update_session(&pool, 9999, "x", None).await.unwrap());
    }

    #[tokio::test]
    async fn delete_session_cascades_and_clears_last_session() {
        let pool = test_pool().await;
        let keep = create_session(&pool, "Keep", None, None, None).await.unwrap();
        let gone = create_session(&pool, "Gone", None, None, None).await.unwrap();
        let p_keep = save_phrase(&pool, keep, "stays", None).await.unwrap();
        let p_gone = save_phrase(&pool, gone, "goes", None).await.unwrap();
        save_translation(&pool, p_keep, "ES", "se queda").await.unwrap();
        save_translation(&pool, p_gone, "ES", "se va").await.unwrap();
        save_study_guide(&pool, gone, "{}", "claude").await.unwrap();
        set_last_session(&pool, gone).await.unwrap();

        assert!(delete_session(&pool, gone).await.unwrap());
        assert!(get_session(&pool, gone).await.unwrap().is_none());
        assert!(get_phrase(&pool, p_gone).await.unwrap().is_none());
        assert!(get_study_guide(&pool, gone).await.unwrap().is_none());
        assert_eq!(translation_count(&pool).await, 1);
        assert!(get_phrase(&pool, p_keep).await.unwrap().is_some());
        assert!(!get_settings(&pool).await.unwrap().iter().any(|(k, _)| k == LAST_SESSION_KEY));
    }

    #[tokio::test]
    async fn delete_session_keeps_last_session_pointing_elsewhere() {
        let pool = test_pool().await;
        let a = create_session(&pool, "A", None, None, None).await.unwrap();
        let b = create_session(&pool, "B", None, None, None).await.unwrap();
        set_last_session(&pool, a).await.unwrap();

        delete_session(&pool, b).await.unwrap();
        assert_eq!(get_last_session(&pool).await.unwrap().unwrap().id, a);
    }

    #[tokio::test]
    async fn finishing_marks_the_session_and_capturing_reopens_it() {
        let pool = test_pool().await;
        let id = create_session(&pool, "S", None, None, None).await.unwrap();
        finish_session(&pool, id).await.unwrap();
        assert!(get_session(&pool, id).await.unwrap().unwrap().finished_at.is_some());

        save_phrase(&pool, id, "otra frase", None).await.unwrap();
        assert!(get_session(&pool, id).await.unwrap().unwrap().finished_at.is_none());
    }

    #[tokio::test]
    async fn review_phrases_follow_capture_order_then_manual_order() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let a = save_phrase(&pool, s, "uno", None).await.unwrap();
        let b = save_phrase(&pool, s, "dos", None).await.unwrap();
        let c = save_phrase(&pool, s, "tres", None).await.unwrap();
        let ids = |v: Vec<PhraseWithTranslations>| v.into_iter().map(|p| p.phrase.id).collect::<Vec<_>>();

        assert_eq!(ids(get_review_phrases(&pool, s).await.unwrap()), vec![a, b, c]);

        reorder_phrases(&pool, s, &[c, a, b]).await.unwrap();
        assert_eq!(ids(get_review_phrases(&pool, s).await.unwrap()), vec![c, a, b]);

        // A phrase captured after reordering goes at the end.
        let d = save_phrase(&pool, s, "cuatro", None).await.unwrap();
        assert_eq!(ids(get_review_phrases(&pool, s).await.unwrap()), vec![c, a, b, d]);
    }

    #[tokio::test]
    async fn reorder_rejects_missing_extra_or_foreign_phrases() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let other = create_session(&pool, "O", None, None, None).await.unwrap();
        let a = save_phrase(&pool, s, "uno", None).await.unwrap();
        let b = save_phrase(&pool, s, "dos", None).await.unwrap();
        let foreign = save_phrase(&pool, other, "ajena", None).await.unwrap();

        assert!(reorder_phrases(&pool, s, &[a]).await.is_err());
        assert!(reorder_phrases(&pool, s, &[a, b, b]).await.is_err());
        assert!(reorder_phrases(&pool, s, &[a, foreign]).await.is_err());
        // Nothing was changed by the rejected calls.
        let order: Vec<i64> = get_review_phrases(&pool, s).await.unwrap().into_iter().map(|p| p.phrase.id).collect();
        assert_eq!(order, vec![a, b]);
    }

    #[tokio::test]
    async fn study_guide_is_saved_and_replaced() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        assert!(get_study_guide(&pool, s).await.unwrap().is_none());

        save_study_guide(&pool, s, "{\"v\":1}", "claude").await.unwrap();
        save_study_guide(&pool, s, "{\"v\":2}", "gemini").await.unwrap();
        let guide = get_study_guide(&pool, s).await.unwrap().unwrap();
        assert_eq!(guide.content, "{\"v\":2}");
        assert_eq!(guide.provider, "gemini");
    }

    #[tokio::test]
    async fn phrase_without_translation_has_empty_list() {
        let pool = test_pool().await;
        let session = create_session(&pool, "S", None, None, None).await.unwrap();
        save_phrase(&pool, session, "hola", None).await.unwrap();
        let phrases = get_phrases_with_translations(&pool, session).await.unwrap();
        assert!(phrases[0].translations.is_empty());
    }

    /// A phrase with a translation, so it can be reviewed.
    async fn translated(pool: &SqlitePool, session: i64, text: &str) -> i64 {
        let id = save_phrase(pool, session, text, None).await.unwrap();
        save_translation(pool, id, "ES", &format!("{} (es)", text)).await.unwrap();
        id
    }

    async fn due_ids(pool: &SqlitePool, session: Option<i64>) -> Vec<i64> {
        get_due_reviews(pool, session, None).await.unwrap().into_iter().map(|d| d.phrase.phrase.id).collect()
    }

    async fn local_date(pool: &SqlitePool, days: i64) -> String {
        sqlx::query_as::<_, (String,)>("SELECT date('now', 'localtime', printf('+%d days', ?))")
            .bind(days).fetch_one(pool).await.unwrap().0
    }

    #[tokio::test]
    async fn new_translated_phrases_are_due_and_untranslated_ones_are_not() {
        let pool = test_pool().await;
        let s = create_session(&pool, "Book", None, None, None).await.unwrap();
        let a = translated(&pool, s, "plunges").await;
        save_phrase(&pool, s, "still translating", None).await.unwrap();

        let due = get_due_reviews(&pool, None, None).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].phrase.phrase.id, a);
        assert!(due[0].is_new);
        assert_eq!(due[0].session_name, "Book");
        assert_eq!(due[0].phrase.translations[0].translated_text, "plunges (es)");
        assert_eq!(due[0].next_intervals, [0, 1, 1, 4]);
        assert_eq!(count_due_reviews(&pool, None).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn due_reviews_can_be_limited_to_a_session_and_a_number() {
        let pool = test_pool().await;
        let a = create_session(&pool, "A", None, None, None).await.unwrap();
        let b = create_session(&pool, "B", None, None, None).await.unwrap();
        let a1 = translated(&pool, a, "a1").await;
        let a2 = translated(&pool, a, "a2").await;
        let b1 = translated(&pool, b, "b1").await;

        assert_eq!(due_ids(&pool, Some(a)).await, vec![a1, a2]);
        assert_eq!(due_ids(&pool, Some(b)).await, vec![b1]);
        assert_eq!(count_due_reviews(&pool, Some(a)).await.unwrap(), 2);
        assert_eq!(count_due_reviews(&pool, None).await.unwrap(), 3);
        assert_eq!(get_due_reviews(&pool, None, Some(2)).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn new_phrases_follow_the_reading_order() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let a = translated(&pool, s, "uno").await;
        let b = translated(&pool, s, "dos").await;
        reorder_phrases(&pool, s, &[b, a]).await.unwrap();
        assert_eq!(due_ids(&pool, Some(s)).await, vec![b, a]);
    }

    #[tokio::test]
    async fn grading_good_schedules_tomorrow_and_hides_it_today() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let id = translated(&pool, s, "hola").await;

        let outcome = grade_review(&pool, id, Grade::Good).await.unwrap();
        assert_eq!(outcome, GradeOutcome { interval_days: 1, due_on: local_date(&pool, 1).await });
        assert!(due_ids(&pool, None).await.is_empty());
        assert_eq!(count_due_reviews(&pool, None).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn again_keeps_the_phrase_due_today() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let id = translated(&pool, s, "hola").await;

        let outcome = grade_review(&pool, id, Grade::Again).await.unwrap();
        assert_eq!(outcome, GradeOutcome { interval_days: 0, due_on: local_date(&pool, 0).await });
        let due = get_due_reviews(&pool, None, None).await.unwrap();
        assert_eq!(due.len(), 1);
        assert!(!due[0].is_new);
        assert_eq!(due[0].next_intervals[2], 1, "relearning with Good waits one day");
    }

    #[tokio::test]
    async fn successive_reviews_build_on_the_stored_state() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let id = translated(&pool, s, "hola").await;
        grade_review(&pool, id, Grade::Good).await.unwrap();
        // Pretend the day came: the next Good waits 6 days.
        sqlx::query("UPDATE reviews SET due_on = '2000-01-01'").execute(&pool).await.unwrap();
        assert_eq!(get_due_reviews(&pool, None, None).await.unwrap()[0].next_intervals, [0, 2, 6, 8]);
        assert_eq!(grade_review(&pool, id, Grade::Good).await.unwrap().interval_days, 6);
    }

    #[tokio::test]
    async fn overdue_reviews_come_before_new_phrases() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let new = translated(&pool, s, "new").await;
        let late = translated(&pool, s, "late").await;
        let later = translated(&pool, s, "later").await;
        grade_review(&pool, late, Grade::Good).await.unwrap();
        grade_review(&pool, later, Grade::Good).await.unwrap();
        sqlx::query("UPDATE reviews SET due_on = '2000-01-05' WHERE phrase_id = ?").bind(late).execute(&pool).await.unwrap();
        sqlx::query("UPDATE reviews SET due_on = '2000-01-01' WHERE phrase_id = ?").bind(later).execute(&pool).await.unwrap();

        assert_eq!(due_ids(&pool, None).await, vec![later, late, new]);
    }

    #[tokio::test]
    async fn editing_a_phrase_restarts_its_review_and_deleting_removes_it() {
        let pool = test_pool().await;
        let s = create_session(&pool, "S", None, None, None).await.unwrap();
        let id = translated(&pool, s, "helo").await;
        grade_review(&pool, id, Grade::Easy).await.unwrap();

        update_phrase(&pool, id, "hello", None).await.unwrap();
        save_translation(&pool, id, "ES", "hola").await.unwrap();
        let due = get_due_reviews(&pool, None, None).await.unwrap();
        assert!(due[0].is_new, "the edited phrase is new again");

        grade_review(&pool, id, Grade::Good).await.unwrap();
        delete_phrase(&pool, id).await.unwrap();
        let rows = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM reviews").fetch_one(&pool).await.unwrap().0;
        assert_eq!(rows, 0);
    }

    #[tokio::test]
    async fn grading_a_missing_phrase_fails() {
        let pool = test_pool().await;
        assert!(grade_review(&pool, 9999, Grade::Good).await.unwrap_err().contains("not found"));
    }

    #[tokio::test]
    async fn settings_insert_then_update() {
        let pool = test_pool().await;
        assert!(get_settings(&pool).await.unwrap().is_empty());

        set_setting(&pool, "translationProvider", "gemini").await.unwrap();
        set_setting(&pool, "translationProvider", "claude").await.unwrap();
        set_setting(&pool, "captureDelaySeconds", "5").await.unwrap();

        let mut settings = get_settings(&pool).await.unwrap();
        settings.sort();
        assert_eq!(settings, vec![
            ("captureDelaySeconds".to_string(), "5".to_string()),
            ("translationProvider".to_string(), "claude".to_string()),
        ]);
    }
}
