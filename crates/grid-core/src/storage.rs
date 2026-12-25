//! Profile and credential storage.
//!
//! Profiles (host, port, user, optional database — never passwords) live in a
//! JSON file in the platform config directory (`directories`). Passwords live
//! in the OS keyring (`keyring`) keyed by profile id. The legacy Flutter file
//! `~/.grid_connections.json` is imported once: secrets move to the keyring,
//! the original is backed up, and the old file is rewritten without passwords.

use std::collections::HashSet;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use directories::{BaseDirs, ProjectDirs};
use keyring::Entry;
use serde::{Deserialize, Serialize};

use crate::connection::ConnectionProfile;
use crate::error::{CoreError, CoreResult};

pub const KEYRING_SERVICE: &str = "Grid";
const CONFIG_VERSION: u32 = 1;
const LEGACY_FILE_NAME: &str = ".grid_connections.json";

/// New-style config file, in the platform config directory.
pub fn default_config_path() -> CoreResult<PathBuf> {
    let dirs = ProjectDirs::from("", "Grid", "Grid").ok_or_else(|| {
        CoreError::Config("could not resolve the platform config directory".into())
    })?;
    Ok(dirs.config_dir().join("profiles.json"))
}

/// Legacy Flutter config file (`~/.grid_connections.json`).
pub fn default_legacy_path() -> Option<PathBuf> {
    BaseDirs::new().map(|dirs| dirs.home_dir().join(LEGACY_FILE_NAME))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ConfigFile {
    #[serde(default = "config_version")]
    version: u32,
    #[serde(default)]
    legacy_import_completed: bool,
    #[serde(default)]
    profiles: Vec<ConnectionProfile>,
}

fn config_version() -> u32 {
    CONFIG_VERSION
}

impl Default for ConfigFile {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            legacy_import_completed: false,
            profiles: Vec::new(),
        }
    }
}

/// JSON-backed profile store. Holds no secrets.
#[derive(Debug, Clone)]
pub struct ProfileStore {
    path: Option<PathBuf>,
}

impl ProfileStore {
    /// Store in the platform config directory (`directories`).
    pub fn new() -> CoreResult<Self> {
        Ok(Self {
            path: Some(default_config_path()?),
        })
    }

    /// Store at an explicit path (tests, future CLI flags).
    pub fn with_path(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Some(path.into()),
        }
    }

    /// Placeholder used when the platform config directory cannot be
    /// resolved. Every read/write returns a clear error instead of silently
    /// writing a config somewhere unexpected.
    pub fn unavailable() -> Self {
        Self { path: None }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    fn require_path(&self) -> CoreResult<&Path> {
        self.path
            .as_deref()
            .ok_or_else(|| CoreError::Config("platform config directory is unavailable".into()))
    }

    fn read_config(&self) -> CoreResult<ConfigFile> {
        let path = self.require_path()?;
        match fs::read_to_string(path) {
            Ok(text) => Ok(serde_json::from_str(&text)?),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(ConfigFile::default()),
            Err(error) => Err(error.into()),
        }
    }

    pub fn load_profiles(&self) -> CoreResult<Vec<ConnectionProfile>> {
        Ok(self.read_config()?.profiles)
    }

    pub fn legacy_import_completed(&self) -> CoreResult<bool> {
        Ok(self.read_config()?.legacy_import_completed)
    }

    /// Persist profiles atomically. Preserves the legacy-import flag. If the
    /// existing config is corrupt this returns an error rather than
    /// overwriting the user's file.
    pub fn save_profiles(&self, profiles: &[ConnectionProfile]) -> CoreResult<()> {
        let mut config = self.read_config()?;
        config.version = CONFIG_VERSION;
        config.profiles = profiles.to_vec();
        self.write_config(&config)
    }

    fn write_config(&self, config: &ConfigFile) -> CoreResult<()> {
        let path = self.require_path()?;
        let json = serde_json::to_string_pretty(config)?;
        write_private_file(path, json.as_bytes())
    }
}

fn write_private_file(path: &Path, contents: &[u8]) -> CoreResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let temp_path = with_suffix(path, ".tmp");
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp_path)?;
        file.write_all(contents)?;
        file.sync_all()?;
    }
    set_private_permissions(&temp_path)?;

    match fs::rename(&temp_path, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            // Windows does not replace an existing destination with rename.
            if path.exists() {
                fs::remove_file(path)?;
                if let Err(rename_error) = fs::rename(&temp_path, path) {
                    let _ = fs::remove_file(&temp_path);
                    return Err(rename_error.into());
                }
                Ok(())
            } else {
                let _ = fs::remove_file(&temp_path);
                Err(error.into())
            }
        }
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn set_private_permissions(path: &Path) -> CoreResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

/// Password backend. Abstracted so tests never touch the real OS keyring.
pub trait SecretStore: Send + Sync {
    fn set_password(&self, profile_id: &str, password: &str) -> CoreResult<()>;
    fn get_password(&self, profile_id: &str) -> CoreResult<Option<String>>;
    fn delete_password(&self, profile_id: &str) -> CoreResult<()>;
}

/// OS keyring backend (macOS Keychain, Windows Credential Manager, Linux
/// Secret Service). Errors are surfaced; there is no plaintext fallback.
#[derive(Debug, Clone)]
pub struct KeyringStore {
    service: String,
}

impl KeyringStore {
    pub fn new() -> Self {
        Self {
            service: KEYRING_SERVICE.to_string(),
        }
    }

    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, profile_id: &str) -> CoreResult<Entry> {
        Entry::new(&self.service, profile_id).map_err(keyring_error)
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

fn keyring_error(error: keyring::Error) -> CoreError {
    CoreError::Keyring(error.to_string())
}

impl SecretStore for KeyringStore {
    fn set_password(&self, profile_id: &str, password: &str) -> CoreResult<()> {
        self.entry(profile_id)?
            .set_password(password)
            .map_err(keyring_error)
    }

    fn get_password(&self, profile_id: &str) -> CoreResult<Option<String>> {
        match self.entry(profile_id)?.get_password() {
            Ok(password) => Ok(Some(password)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(keyring_error(error)),
        }
    }

    fn delete_password(&self, profile_id: &str) -> CoreResult<()> {
        match self.entry(profile_id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(keyring_error(error)),
        }
    }
}

/// What the UI shows before asking the user to confirm a legacy import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacySummary {
    pub path: PathBuf,
    pub connection_count: usize,
    pub backup_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyImportReport {
    pub imported: usize,
    pub skipped: usize,
    pub backup_path: PathBuf,
    pub legacy_path: PathBuf,
}

struct LegacyConnection {
    id: String,
    name: String,
    kind: String,
    host: String,
    port: u16,
    username: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct LegacyEntry {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(default)]
    host: Option<String>,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    password: Option<String>,
}

#[derive(Debug, Serialize)]
struct SanitizedLegacyEntry<'a> {
    id: &'a str,
    name: &'a str,
    #[serde(rename = "type")]
    kind: &'a str,
    host: &'a str,
    port: u16,
    username: &'a str,
    password: &'static str,
}

fn read_legacy_entries(path: &Path) -> CoreResult<Vec<LegacyConnection>> {
    let text = fs::read_to_string(path)?;
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let raw: Vec<LegacyEntry> = serde_json::from_str(&text)?;
    raw.into_iter()
        .enumerate()
        .map(|(index, entry)| normalize_legacy_entry(entry, index))
        .collect()
}

fn normalize_legacy_entry(entry: LegacyEntry, index: usize) -> CoreResult<LegacyConnection> {
    let host = non_empty(entry.host).ok_or_else(|| {
        CoreError::Config(format!("legacy connection #{} is missing host", index + 1))
    })?;
    let username = non_empty(entry.username).ok_or_else(|| {
        CoreError::Config(format!(
            "legacy connection #{} is missing username",
            index + 1
        ))
    })?;
    let id = non_empty(entry.id).unwrap_or_else(|| format!("legacy-{}", index + 1));
    let name = non_empty(entry.name).unwrap_or_else(|| host.clone());
    let kind = non_empty(entry.kind).unwrap_or_else(|| "mysql".to_string());
    let port = entry.port.filter(|port| *port > 0).unwrap_or(3306);
    let password = entry.password.unwrap_or_default();

    Ok(LegacyConnection {
        id,
        name,
        kind,
        host,
        port,
        username,
        password,
    })
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn legacy_backup_path(legacy_path: &Path) -> PathBuf {
    let first = with_suffix(legacy_path, ".bak");
    if !first.exists() {
        return first;
    }
    for index in 1u32.. {
        let candidate = with_suffix(legacy_path, &format!(".bak.{index}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!("backup suffix space exhausted")
}

/// Inspect the legacy Flutter file without modifying anything. Returns a
/// summary when there is something to import and the user has not completed
/// (or dismissed permanently) the migration yet.
pub fn inspect_legacy_import(
    legacy_path: &Path,
    store: &ProfileStore,
) -> CoreResult<Option<LegacySummary>> {
    if !legacy_path.is_file() {
        return Ok(None);
    }
    if store.legacy_import_completed()? {
        return Ok(None);
    }
    let entries = read_legacy_entries(legacy_path)?;
    if entries.is_empty() {
        return Ok(None);
    }
    Ok(Some(LegacySummary {
        path: legacy_path.to_path_buf(),
        connection_count: entries.len(),
        backup_path: legacy_backup_path(legacy_path),
    }))
}

/// Import legacy connections into the new profile store and keyring.
///
/// Order of operations: store passwords in the keyring → back up the original
/// file → write the new config (marked completed) → rewrite the legacy file
/// with blank passwords. Any failure before the final write rolls back the
/// secrets and config so the legacy file still holds the truth.
pub fn import_legacy(
    store: &ProfileStore,
    secrets: &dyn SecretStore,
    summary: &LegacySummary,
) -> CoreResult<LegacyImportReport> {
    let legacy_path = &summary.path;
    let original_text = fs::read_to_string(legacy_path)?;
    let entries = read_legacy_entries(legacy_path)?;
    let mut config = store.read_config()?;

    let mut seen: HashSet<String> = config.profiles.iter().map(|p| p.id.clone()).collect();
    let mut imported = 0usize;
    let mut skipped = 0usize;
    let mut new_profiles = Vec::new();
    let mut passwords = Vec::new();

    for entry in &entries {
        if !seen.insert(entry.id.clone()) {
            skipped += 1;
            continue;
        }
        imported += 1;
        if !entry.password.is_empty() {
            passwords.push((entry.id.clone(), entry.password.clone()));
        }
        new_profiles.push(ConnectionProfile {
            id: entry.id.clone(),
            name: entry.name.clone(),
            host: entry.host.clone(),
            port: entry.port,
            user: entry.username.clone(),
            database: None,
        });
    }

    let mut stored_secrets = Vec::new();
    for (profile_id, password) in &passwords {
        if let Err(error) = secrets.set_password(profile_id, password) {
            rollback_secrets(secrets, &stored_secrets);
            return Err(error);
        }
        stored_secrets.push(profile_id.clone());
    }

    if let Err(error) = write_private_file(&summary.backup_path, original_text.as_bytes()) {
        rollback_secrets(secrets, &stored_secrets);
        return Err(error);
    }

    let original_config = config.clone();
    config.version = CONFIG_VERSION;
    config.legacy_import_completed = true;
    config.profiles.extend(new_profiles);
    if let Err(error) = store.write_config(&config) {
        rollback_secrets(secrets, &stored_secrets);
        return Err(error);
    }

    let sanitized: Vec<SanitizedLegacyEntry<'_>> = entries
        .iter()
        .map(|entry| SanitizedLegacyEntry {
            id: &entry.id,
            name: &entry.name,
            kind: &entry.kind,
            host: &entry.host,
            port: entry.port,
            username: &entry.username,
            password: "",
        })
        .collect();
    let sanitized_json = serde_json::to_string(&sanitized)?;
    if let Err(error) = write_private_file(legacy_path, sanitized_json.as_bytes()) {
        if let Err(rollback_error) = store.write_config(&original_config) {
            tracing::warn!("could not restore config after legacy import failed: {rollback_error}");
        }
        rollback_secrets(secrets, &stored_secrets);
        return Err(error);
    }

    Ok(LegacyImportReport {
        imported,
        skipped,
        backup_path: summary.backup_path.clone(),
        legacy_path: legacy_path.clone(),
    })
}

fn rollback_secrets(secrets: &dyn SecretStore, stored: &[String]) {
    for profile_id in stored {
        if let Err(error) = secrets.delete_password(profile_id) {
            tracing::warn!("could not roll back keyring entry for {profile_id}: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use tempfile::tempdir;

    use super::*;

    #[derive(Default)]
    struct FakeSecrets {
        inner: Mutex<FakeSecretsInner>,
    }

    #[derive(Default)]
    struct FakeSecretsInner {
        values: HashMap<String, String>,
        set_calls: usize,
        fail_set_after: Option<usize>,
        unavailable: bool,
    }

    impl SecretStore for FakeSecrets {
        fn set_password(&self, profile_id: &str, password: &str) -> CoreResult<()> {
            let mut inner = self.inner.lock().unwrap();
            if inner.unavailable {
                return Err(CoreError::Keyring("keyring unavailable".into()));
            }
            if let Some(limit) = inner.fail_set_after {
                if inner.set_calls >= limit {
                    return Err(CoreError::Keyring("simulated keyring failure".into()));
                }
            }
            inner.set_calls += 1;
            inner
                .values
                .insert(profile_id.to_string(), password.to_string());
            Ok(())
        }

        fn get_password(&self, profile_id: &str) -> CoreResult<Option<String>> {
            let inner = self.inner.lock().unwrap();
            Ok(inner.values.get(profile_id).cloned())
        }

        fn delete_password(&self, profile_id: &str) -> CoreResult<()> {
            let mut inner = self.inner.lock().unwrap();
            inner.values.remove(profile_id);
            Ok(())
        }
    }

    fn profile(id: &str) -> ConnectionProfile {
        ConnectionProfile {
            id: id.to_string(),
            name: format!("Name {id}"),
            host: "127.0.0.1".to_string(),
            port: 3306,
            user: "root".to_string(),
            database: Some("grid".to_string()),
        }
    }

    fn legacy_file(dir: &Path, entries: &str) -> PathBuf {
        let path = dir.join(".grid_connections.json");
        fs::write(&path, entries).unwrap();
        path
    }

    #[test]
    fn profile_store_roundtrip_never_writes_passwords() {
        let dir = tempdir().unwrap();
        let store = ProfileStore::with_path(dir.path().join("config/profiles.json"));
        let profiles = vec![profile("one"), profile("two")];

        store.save_profiles(&profiles).unwrap();
        assert_eq!(store.load_profiles().unwrap(), profiles);
        assert!(!store.legacy_import_completed().unwrap());

        let text = fs::read_to_string(store.path().unwrap()).unwrap();
        assert!(!text.contains("password"));
        assert!(!text.to_lowercase().contains("secret"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(store.path().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[test]
    fn corrupt_config_is_not_overwritten() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        fs::write(&path, "{ not json").unwrap();
        let store = ProfileStore::with_path(&path);

        assert!(store.load_profiles().is_err());
        assert!(store.save_profiles(&[profile("one")]).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
    }

    #[test]
    fn legacy_import_moves_passwords_backs_up_and_sanitizes() {
        let dir = tempdir().unwrap();
        let legacy_path = legacy_file(
            dir.path(),
            r#"[
                {"id":"old-1","name":"Local","type":"mysql","host":"127.0.0.1","port":3306,"username":"root","password":"s3cret"},
                {"id":"old-2","name":"No Password","type":"mysql","host":"db.local","port":3307,"username":"grid","password":""}
            ]"#,
        );
        let store = ProfileStore::with_path(dir.path().join("config/profiles.json"));
        let secrets = FakeSecrets::default();

        let summary = inspect_legacy_import(&legacy_path, &store)
            .unwrap()
            .expect("legacy file should be detected");
        assert_eq!(summary.connection_count, 2);
        assert_eq!(summary.backup_path, with_suffix(&legacy_path, ".bak"));

        let report = import_legacy(&store, &secrets, &summary).unwrap();
        assert_eq!(report.imported, 2);
        assert_eq!(report.skipped, 0);

        let profiles = store.load_profiles().unwrap();
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].id, "old-1");
        assert_eq!(profiles[0].host, "127.0.0.1");
        assert_eq!(profiles[1].port, 3307);
        assert!(store.legacy_import_completed().unwrap());

        let config_text = fs::read_to_string(store.path().unwrap()).unwrap();
        assert!(!config_text.contains("s3cret"));

        let secrets_inner = secrets.inner.lock().unwrap();
        assert_eq!(
            secrets_inner.values.get("old-1").map(String::as_str),
            Some("s3cret")
        );
        assert!(!secrets_inner.values.contains_key("old-2"));

        let backup = fs::read_to_string(&summary.backup_path).unwrap();
        assert!(backup.contains("s3cret"));

        let rewritten = fs::read_to_string(&legacy_path).unwrap();
        assert!(!rewritten.contains("s3cret"));
        let rewritten_json: serde_json::Value = serde_json::from_str(&rewritten).unwrap();
        assert_eq!(rewritten_json.as_array().unwrap().len(), 2);
        assert_eq!(rewritten_json[0]["password"], "");

        // Migration is completed, so the legacy file is not offered again.
        assert!(inspect_legacy_import(&legacy_path, &store)
            .unwrap()
            .is_none());
    }

    #[test]
    fn legacy_backup_path_avoids_overwriting_existing_backups() {
        let dir = tempdir().unwrap();
        let legacy_path = legacy_file(dir.path(), "[]");
        let first = with_suffix(&legacy_path, ".bak");
        fs::write(&first, "existing").unwrap();

        assert_eq!(
            legacy_backup_path(&legacy_path),
            with_suffix(&legacy_path, ".bak.1")
        );
    }

    #[test]
    fn legacy_import_keyring_failure_rolls_back_and_leaves_legacy_untouched() {
        let dir = tempdir().unwrap();
        let original = r#"[
            {"id":"old-1","name":"One","host":"127.0.0.1","port":3306,"username":"root","password":"s1"},
            {"id":"old-2","name":"Two","host":"127.0.0.1","port":3306,"username":"root","password":"s2"}
        ]"#;
        let legacy_path = legacy_file(dir.path(), original);
        let store = ProfileStore::with_path(dir.path().join("config/profiles.json"));
        let secrets = FakeSecrets::default();
        secrets.inner.lock().unwrap().fail_set_after = Some(1);

        let summary = inspect_legacy_import(&legacy_path, &store)
            .unwrap()
            .unwrap();
        let error = import_legacy(&store, &secrets, &summary).unwrap_err();
        assert!(matches!(error, CoreError::Keyring(_)));

        assert!(store.load_profiles().unwrap().is_empty());
        assert!(!store.legacy_import_completed().unwrap());
        assert!(secrets.inner.lock().unwrap().values.is_empty());
        assert_eq!(fs::read_to_string(&legacy_path).unwrap(), original);
        assert!(!summary.backup_path.exists());
    }

    #[test]
    fn legacy_import_skips_profiles_already_in_new_config() {
        let dir = tempdir().unwrap();
        let legacy_path = legacy_file(
            dir.path(),
            r#"[
                {"id":"old-1","name":"One","host":"127.0.0.1","port":3306,"username":"root","password":"s1"},
                {"id":"old-2","name":"Two","host":"127.0.0.1","port":3306,"username":"root","password":"s2"}
            ]"#,
        );
        let store = ProfileStore::with_path(dir.path().join("config/profiles.json"));
        store.save_profiles(&[profile("old-1")]).unwrap();
        let secrets = FakeSecrets::default();

        let summary = inspect_legacy_import(&legacy_path, &store)
            .unwrap()
            .unwrap();
        let report = import_legacy(&store, &secrets, &summary).unwrap();
        assert_eq!(report.imported, 1);
        assert_eq!(report.skipped, 1);
        assert_eq!(store.load_profiles().unwrap().len(), 2);
        let inner = secrets.inner.lock().unwrap();
        assert!(!inner.values.contains_key("old-1"));
        assert_eq!(inner.values.get("old-2").map(String::as_str), Some("s2"));
    }
}
