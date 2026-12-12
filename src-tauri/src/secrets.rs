//! API keys go to the operating system's keyring (Secret Service / KWallet / GNOME Keyring
//! on Linux, Keychain on macOS, Credential Manager on Windows). When no keyring is available,
//! they fall back to the settings table so the app still remembers them.

use std::collections::HashMap;

use log::{info, warn};
use sqlx::SqlitePool;

use crate::repository;

/// Settings the frontend may persist. Anything else is rejected.
pub const SETTING_KEYS: &[&str] = &["captureDelaySeconds", "translationProvider", "geminiToken", "claudeToken"];

/// The subset of SETTING_KEYS that are secrets and go to the keyring.
pub const SECRET_KEYS: &[&str] = &["geminiToken", "claudeToken"];

const KEYRING_SERVICE: &str = "capture-words";

/// Where secrets are stored. The real app uses the OS keyring; tests use memory.
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>, String>;
    fn set(&self, key: &str, value: &str) -> Result<(), String>;
    fn delete(&self, key: &str) -> Result<(), String>;
}

pub struct KeyringStore;

impl KeyringStore {
    fn entry(key: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(KEYRING_SERVICE, key).map_err(|e| format!("Keyring unavailable: {}", e))
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        match Self::entry(key)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("Could not read {} from the keyring: {}", key, e)),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        Self::entry(key)?.set_password(value)
            .map_err(|e| format!("Could not save {} to the keyring: {}", key, e))
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        match Self::entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("Could not delete {} from the keyring: {}", key, e)),
        }
    }
}

fn is_secret(key: &str) -> bool {
    SECRET_KEYS.contains(&key)
}

/// Moves any API key that an older version stored in plain text into the keyring,
/// then deletes it from the database. Keys stay in the database if the keyring fails.
pub async fn migrate_plaintext_secrets(pool: &SqlitePool, store: &dyn SecretStore) -> Result<(), String> {
    for (key, value) in repository::get_settings(pool).await.map_err(|e| e.to_string())? {
        if !is_secret(&key) {
            continue;
        }
        if !value.is_empty() {
            store.set(&key, &value)?;
            info!("Moved {} from the database to the keyring", key);
        }
        repository::delete_setting(pool, &key).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Where API keys are currently being stored, so the UI can warn about the fallback.
pub fn storage_kind(store: &dyn SecretStore) -> &'static str {
    match store.get(SECRET_KEYS[0]) {
        Ok(_) => "keyring",
        Err(_) => "database",
    }
}

/// Plain settings from the database plus API keys from the keyring.
/// A key missing from the keyring, or a keyring failure, falls back to the database copy.
pub async fn load_settings(pool: &SqlitePool, store: &dyn SecretStore) -> Result<HashMap<String, String>, String> {
    let mut values: HashMap<String, String> = repository::get_settings(pool).await
        .map_err(|e| e.to_string())?
        .into_iter()
        .collect();
    for key in SECRET_KEYS {
        match store.get(key) {
            Ok(Some(v)) => { values.insert(key.to_string(), v); }
            Ok(None) => {}
            Err(e) => warn!("{}; using the database copy", e),
        }
    }
    Ok(values)
}

/// Saves plain settings to the database and API keys to the keyring.
/// If the keyring fails, the key is saved in the database instead. An empty key removes it.
pub async fn save_settings(pool: &SqlitePool, store: &dyn SecretStore, values: &HashMap<String, String>) -> Result<(), String> {
    if let Some(key) = values.keys().find(|k| !SETTING_KEYS.contains(&k.as_str())) {
        return Err(format!("Unknown setting '{}'", key));
    }
    for (key, value) in values {
        if is_secret(key) {
            let in_keyring = if value.is_empty() { store.delete(key) } else { store.set(key, value) };
            match in_keyring {
                // The keyring has it now, so no copy should stay in the database.
                Ok(()) => repository::delete_setting(pool, key).await.map_err(|e| e.to_string())?,
                Err(e) => {
                    warn!("{}; saving it in the database instead", e);
                    repository::set_setting(pool, key, value).await.map_err(|e| e.to_string())?;
                }
            }
        } else {
            repository::set_setting(pool, key, value).await.map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MemoryStore {
        values: Mutex<HashMap<String, String>>,
        broken: bool,
    }

    impl SecretStore for MemoryStore {
        fn get(&self, key: &str) -> Result<Option<String>, String> {
            if self.broken { return Err("keyring locked".into()); }
            Ok(self.values.lock().unwrap().get(key).cloned())
        }
        fn set(&self, key: &str, value: &str) -> Result<(), String> {
            if self.broken { return Err("keyring locked".into()); }
            self.values.lock().unwrap().insert(key.into(), value.into());
            Ok(())
        }
        fn delete(&self, key: &str) -> Result<(), String> {
            if self.broken { return Err("keyring locked".into()); }
            self.values.lock().unwrap().remove(key);
            Ok(())
        }
    }

    async fn test_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        pool
    }

    fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    /// Talks to the real OS keyring, so it is skipped by default.
    /// Run it with: cargo test --no-default-features -- --ignored
    #[test]
    #[ignore]
    fn real_keyring_round_trip() {
        let store = KeyringStore;
        let key = "test-round-trip";
        store.set(key, "secret-value").unwrap();
        assert_eq!(store.get(key).unwrap().as_deref(), Some("secret-value"));
        store.delete(key).unwrap();
        assert_eq!(store.get(key).unwrap(), None);
    }

    #[tokio::test]
    async fn api_keys_go_to_the_keyring_not_the_database() {
        let pool = test_pool().await;
        let store = MemoryStore::default();
        save_settings(&pool, &store, &map(&[("claudeToken", "sk-ant-api-x"), ("translationProvider", "claude")])).await.unwrap();

        assert_eq!(store.get("claudeToken").unwrap().as_deref(), Some("sk-ant-api-x"));
        let db = repository::get_settings(&pool).await.unwrap();
        assert_eq!(db, vec![("translationProvider".to_string(), "claude".to_string())]);
    }

    #[tokio::test]
    async fn load_combines_database_and_keyring() {
        let pool = test_pool().await;
        let store = MemoryStore::default();
        save_settings(&pool, &store, &map(&[("geminiToken", "g"), ("captureDelaySeconds", "5")])).await.unwrap();

        let loaded = load_settings(&pool, &store).await.unwrap();
        assert_eq!(loaded, map(&[("geminiToken", "g"), ("captureDelaySeconds", "5")]));
    }

    #[tokio::test]
    async fn empty_api_key_is_removed_from_the_keyring() {
        let pool = test_pool().await;
        let store = MemoryStore::default();
        save_settings(&pool, &store, &map(&[("claudeToken", "k")])).await.unwrap();
        save_settings(&pool, &store, &map(&[("claudeToken", "")])).await.unwrap();
        assert_eq!(store.get("claudeToken").unwrap(), None);
    }

    #[tokio::test]
    async fn unknown_setting_is_rejected_and_nothing_is_saved() {
        let pool = test_pool().await;
        let store = MemoryStore::default();
        let err = save_settings(&pool, &store, &map(&[("evil", "1"), ("captureDelaySeconds", "3")])).await.unwrap_err();
        assert!(err.contains("Unknown setting"));
        assert!(repository::get_settings(&pool).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn plaintext_keys_are_migrated_and_deleted() {
        let pool = test_pool().await;
        let store = MemoryStore::default();
        repository::set_setting(&pool, "claudeToken", "old-key").await.unwrap();
        repository::set_setting(&pool, "geminiToken", "").await.unwrap();
        repository::set_setting(&pool, "translationProvider", "claude").await.unwrap();

        migrate_plaintext_secrets(&pool, &store).await.unwrap();

        assert_eq!(store.get("claudeToken").unwrap().as_deref(), Some("old-key"));
        assert_eq!(store.get("geminiToken").unwrap(), None);
        let db = repository::get_settings(&pool).await.unwrap();
        assert_eq!(db, vec![("translationProvider".to_string(), "claude".to_string())]);
    }

    #[tokio::test]
    async fn plaintext_keys_stay_put_when_the_keyring_fails() {
        let pool = test_pool().await;
        let store = MemoryStore { broken: true, ..Default::default() };
        repository::set_setting(&pool, "claudeToken", "old-key").await.unwrap();

        assert!(migrate_plaintext_secrets(&pool, &store).await.is_err());
        let db = repository::get_settings(&pool).await.unwrap();
        assert_eq!(db, vec![("claudeToken".to_string(), "old-key".to_string())]);
    }

    #[tokio::test]
    async fn without_a_keyring_keys_are_saved_and_loaded_from_the_database() {
        let pool = test_pool().await;
        let store = MemoryStore { broken: true, ..Default::default() };
        save_settings(&pool, &store, &map(&[("claudeToken", "k"), ("captureDelaySeconds", "7")])).await.unwrap();

        let loaded = load_settings(&pool, &store).await.unwrap();
        assert_eq!(loaded, map(&[("claudeToken", "k"), ("captureDelaySeconds", "7")]));
    }

    #[tokio::test]
    async fn saving_to_a_working_keyring_removes_the_database_copy() {
        let pool = test_pool().await;
        repository::set_setting(&pool, "claudeToken", "old").await.unwrap();
        let store = MemoryStore::default();
        save_settings(&pool, &store, &map(&[("claudeToken", "new")])).await.unwrap();

        assert_eq!(store.get("claudeToken").unwrap().as_deref(), Some("new"));
        assert!(repository::get_settings(&pool).await.unwrap().is_empty());
    }

    #[test]
    fn storage_kind_reports_keyring_or_database() {
        assert_eq!(storage_kind(&MemoryStore::default()), "keyring");
        assert_eq!(storage_kind(&MemoryStore { broken: true, ..Default::default() }), "database");
    }
}
