//! Connection list, form state, and async operations (storage + keyring +
//! MySQL probes). All blocking keyring/file work runs on `spawn_blocking`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use grid_core::{
    import_legacy, inspect_legacy_import, ConnectionProfile, LegacyImportReport, LegacySummary,
    PoolManager, ProfileStore, SecretStore,
};

#[derive(Debug, Clone)]
pub enum ConnectionsModal {
    ConfirmDelete { profile_id: String, name: String },
    LegacyImport { summary: LegacySummary },
}

#[derive(Debug, Default)]
pub struct ConnectionsState {
    pub loaded: bool,
    pub load_error: Option<String>,
    pub profiles: Vec<ConnectionProfile>,
    pub search: String,
    pub form: Option<ConnectionForm>,
    pub modal: Option<ConnectionsModal>,
    /// Profile id with an in-flight "TEST" action from a card.
    pub testing_saved: Option<String>,
    /// Profile whose card is currently hovered (Stage 4: reveals the `⋯`
    /// menu button, matching Flutter's hover-only `PopupMenuButton`).
    pub hovered_profile: Option<String>,
    /// Profile whose card `⋯` menu is open (Stage 4).
    pub open_menu_profile: Option<String>,
    /// Vertical scroll offset of the card list, tracked so the open menu
    /// overlay can anchor to its card without resizing the card (Stage 4).
    pub scroll_offset_y: f32,
    /// Profile id with an in-flight delete.
    pub deleting_profile: Option<String>,
    pub importing: bool,
    pub import_error: Option<String>,
}

impl ConnectionsState {
    pub fn filtered_profiles(&self) -> Vec<&ConnectionProfile> {
        let query = self.search.trim().to_lowercase();
        self.profiles
            .iter()
            .filter(|profile| {
                query.is_empty()
                    || profile.name.to_lowercase().contains(&query)
                    || profile.host.to_lowercase().contains(&query)
                    || profile.user.to_lowercase().contains(&query)
            })
            .collect()
    }

    pub fn profile(&self, id: &str) -> Option<&ConnectionProfile> {
        self.profiles.iter().find(|profile| profile.id == id)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormErrors {
    pub name: Option<String>,
    pub host: Option<String>,
    pub port: Option<String>,
    pub user: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ConnectionTest {
    #[default]
    Idle,
    Testing,
    Success(String),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormField {
    Name,
    Host,
    Port,
    User,
    Password,
    Database,
}

#[derive(Debug, Clone)]
pub struct ConnectionForm {
    /// `None` for a new connection, `Some(id)` while editing.
    pub original_id: Option<String>,
    pub name: String,
    pub host: String,
    pub port: String,
    pub user: String,
    pub password: String,
    pub database: String,
    pub clear_saved_password: bool,
    pub show_password: bool,
    pub errors: FormErrors,
    pub test: ConnectionTest,
    pub saving: bool,
    pub save_error: Option<String>,
}

impl ConnectionForm {
    pub fn new() -> Self {
        Self {
            original_id: None,
            name: String::new(),
            host: "127.0.0.1".to_string(),
            port: "3306".to_string(),
            user: "root".to_string(),
            password: String::new(),
            database: String::new(),
            clear_saved_password: false,
            show_password: false,
            errors: FormErrors::default(),
            test: ConnectionTest::Idle,
            saving: false,
            save_error: None,
        }
    }

    pub fn edit(profile: &ConnectionProfile) -> Self {
        Self {
            original_id: Some(profile.id.clone()),
            name: profile.name.clone(),
            host: profile.host.clone(),
            port: profile.port.to_string(),
            user: profile.user.clone(),
            password: String::new(),
            database: profile.database.clone().unwrap_or_default(),
            clear_saved_password: false,
            show_password: false,
            errors: FormErrors::default(),
            test: ConnectionTest::Idle,
            saving: false,
            save_error: None,
        }
    }

    pub fn is_edit(&self) -> bool {
        self.original_id.is_some()
    }

    pub fn title(&self) -> &'static str {
        if self.is_edit() {
            "EDIT CONNECTION"
        } else {
            "NEW CONNECTION"
        }
    }

    pub fn busy(&self) -> bool {
        self.saving || self.test == ConnectionTest::Testing
    }

    pub fn apply_field(&mut self, field: FormField, value: String) {
        match field {
            FormField::Name => {
                self.name = value;
                self.errors.name = None;
            }
            FormField::Host => {
                self.host = value;
                self.errors.host = None;
            }
            FormField::Port => {
                self.port = value;
                self.errors.port = None;
            }
            FormField::User => {
                self.user = value;
                self.errors.user = None;
            }
            FormField::Password => {
                self.password = value;
                if !self.password.is_empty() {
                    self.clear_saved_password = false;
                }
            }
            FormField::Database => self.database = value,
        }
        self.test = ConnectionTest::Idle;
        self.save_error = None;
    }

    pub fn toggle_show_password(&mut self) {
        self.show_password = !self.show_password;
    }

    pub fn toggle_clear_saved_password(&mut self) {
        self.clear_saved_password = !self.clear_saved_password;
        if self.clear_saved_password {
            self.password.clear();
        }
        self.test = ConnectionTest::Idle;
        self.save_error = None;
    }

    /// Validate the fields and build an owned draft for async work.
    pub fn validate(&mut self) -> Option<FormDraft> {
        self.validate_fields(true)
    }

    /// Test connection validation: host/port/user are required, name is not.
    pub fn validate_for_test(&mut self) -> Option<FormDraft> {
        self.validate_fields(false)
    }

    fn validate_fields(&mut self, require_name: bool) -> Option<FormDraft> {
        self.errors = FormErrors::default();

        let name = self.name.trim().to_string();
        if require_name && name.is_empty() {
            self.errors.name = Some("Name is required".to_string());
        }

        let host = self.host.trim().to_string();
        if host.is_empty() {
            self.errors.host = Some("Host is required".to_string());
        }

        let port_text = self.port.trim();
        let port = match port_text.parse::<u16>() {
            Ok(port) if port > 0 => Some(port),
            _ => {
                self.errors.port = Some("Enter a port from 1 to 65535".to_string());
                None
            }
        };
        if port_text.is_empty() {
            self.errors.port = Some("Port is required".to_string());
        }

        let user = self.user.trim().to_string();
        if user.is_empty() {
            self.errors.user = Some("Username is required".to_string());
        }

        let port = port?;
        if host.is_empty() || user.is_empty() || (require_name && name.is_empty()) {
            return None;
        }

        let database = self.database.trim();
        Some(FormDraft {
            original_id: self.original_id.clone(),
            name,
            host,
            port,
            user,
            password: self.password.clone(),
            database: (!database.is_empty()).then(|| database.to_string()),
            clear_saved_password: self.clear_saved_password,
        })
    }
}

/// Validated, owned form values passed to async save/test tasks.
#[derive(Debug, Clone)]
pub struct FormDraft {
    pub original_id: Option<String>,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub database: Option<String>,
    pub clear_saved_password: bool,
}

impl FormDraft {
    fn into_profile(self, id: String) -> ConnectionProfile {
        ConnectionProfile {
            id,
            name: self.name,
            host: self.host,
            port: self.port,
            user: self.user,
            database: self.database,
        }
    }
}

#[derive(Debug, Clone)]
pub struct InitialLoad {
    pub profiles: Vec<ConnectionProfile>,
    pub legacy_prompt: Option<LegacySummary>,
    pub warning: Option<String>,
    pub error: Option<String>,
}

fn spawn_error(error: tokio::task::JoinError, context: &str) -> String {
    format!("{context} task failed: {error}")
}

fn keyring_read_error(error: impl std::fmt::Display) -> String {
    format!("Could not read saved password: {error}")
}

pub async fn load_initial(store: Arc<ProfileStore>, legacy_path: Option<PathBuf>) -> InitialLoad {
    let result = tokio::task::spawn_blocking(move || {
        let mut warning = None;
        let profiles = match store.load_profiles() {
            Ok(profiles) => profiles,
            Err(error) => {
                return InitialLoad {
                    profiles: Vec::new(),
                    legacy_prompt: None,
                    warning: None,
                    error: Some(format!("Could not load saved connections: {error}")),
                };
            }
        };
        let legacy_prompt = match legacy_path {
            Some(path) => match inspect_legacy_import(&path, &store) {
                Ok(summary) => summary,
                Err(error) => {
                    warning = Some(format!(
                        "Could not inspect the legacy connections file: {error}"
                    ));
                    None
                }
            },
            None => None,
        };
        InitialLoad {
            profiles,
            legacy_prompt,
            warning,
            error: None,
        }
    })
    .await;

    match result {
        Ok(load) => load,
        Err(error) => InitialLoad {
            profiles: Vec::new(),
            legacy_prompt: None,
            warning: None,
            error: Some(spawn_error(error, "Load connections")),
        },
    }
}

fn generate_profile_id(existing: &[ConnectionProfile]) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let base = format!("conn-{millis}");
    if !existing.iter().any(|profile| profile.id == base) {
        return base;
    }
    for suffix in 1u32.. {
        let candidate = format!("{base}-{suffix}");
        if !existing.iter().any(|profile| profile.id == candidate) {
            return candidate;
        }
    }
    unreachable!("profile id suffix space exhausted")
}

fn restore_password(secrets: &dyn SecretStore, profile_id: &str, previous: Option<String>) {
    let result = match previous {
        Some(password) => secrets.set_password(profile_id, &password),
        None => secrets.delete_password(profile_id),
    };
    if let Err(error) = result {
        tracing::warn!("could not restore keyring password for {profile_id}: {error}");
    }
}

fn save_profile_blocking(
    store: &ProfileStore,
    secrets: &dyn SecretStore,
    draft: FormDraft,
) -> Result<(Vec<ConnectionProfile>, String), String> {
    let mut profiles = store.load_profiles().map_err(|error| error.to_string())?;

    match draft.original_id.clone() {
        None => {
            let id = generate_profile_id(&profiles);
            let profile = draft.clone().into_profile(id.clone());
            let stored_password = !draft.password.is_empty();
            if stored_password {
                secrets
                    .set_password(&id, &draft.password)
                    .map_err(|error| error.to_string())?;
            }
            profiles.push(profile);
            if let Err(error) = store.save_profiles(&profiles) {
                if stored_password {
                    let _ = secrets.delete_password(&id);
                }
                return Err(error.to_string());
            }
            Ok((profiles, id))
        }
        Some(original_id) => {
            let index = profiles
                .iter()
                .position(|profile| profile.id == original_id)
                .ok_or_else(|| "This connection no longer exists.".to_string())?;
            let profile = draft.clone().into_profile(original_id.clone());

            if !draft.password.is_empty() {
                let previous = secrets
                    .get_password(&original_id)
                    .map_err(|error| error.to_string())?;
                secrets
                    .set_password(&original_id, &draft.password)
                    .map_err(|error| error.to_string())?;
                profiles[index] = profile;
                if let Err(error) = store.save_profiles(&profiles) {
                    restore_password(secrets, &original_id, previous);
                    return Err(error.to_string());
                }
            } else if draft.clear_saved_password {
                let previous = secrets
                    .get_password(&original_id)
                    .map_err(|error| error.to_string())?;
                secrets
                    .delete_password(&original_id)
                    .map_err(|error| error.to_string())?;
                profiles[index] = profile;
                if let Err(error) = store.save_profiles(&profiles) {
                    restore_password(secrets, &original_id, previous);
                    return Err(error.to_string());
                }
            } else {
                profiles[index] = profile;
                store
                    .save_profiles(&profiles)
                    .map_err(|error| error.to_string())?;
            }

            Ok((profiles, original_id))
        }
    }
}

pub async fn save_profile(
    store: Arc<ProfileStore>,
    secrets: Arc<dyn SecretStore>,
    pool: Arc<PoolManager>,
    draft: FormDraft,
) -> Result<Vec<ConnectionProfile>, String> {
    let (profiles, profile_id) =
        tokio::task::spawn_blocking(move || save_profile_blocking(&store, secrets.as_ref(), draft))
            .await
            .map_err(|error| spawn_error(error, "Save connection"))??;

    // Profile edits can change host/user/password; drop cached pools so the
    // next connect uses the new settings.
    pool.close_profile(&profile_id).await;
    Ok(profiles)
}

fn delete_profile_blocking(
    store: &ProfileStore,
    secrets: &dyn SecretStore,
    profile_id: &str,
) -> Result<Vec<ConnectionProfile>, String> {
    let mut profiles = store.load_profiles().map_err(|error| error.to_string())?;
    let index = profiles
        .iter()
        .position(|profile| profile.id == profile_id)
        .ok_or_else(|| "This connection no longer exists.".to_string())?;

    let previous = secrets
        .get_password(profile_id)
        .map_err(|error| error.to_string())?;
    secrets
        .delete_password(profile_id)
        .map_err(|error| error.to_string())?;

    profiles.remove(index);
    if let Err(error) = store.save_profiles(&profiles) {
        restore_password(secrets, profile_id, previous);
        return Err(error.to_string());
    }
    Ok(profiles)
}

pub async fn delete_profile(
    store: Arc<ProfileStore>,
    secrets: Arc<dyn SecretStore>,
    pool: Arc<PoolManager>,
    profile_id: String,
) -> Result<Vec<ConnectionProfile>, String> {
    let profiles = {
        let profile_id = profile_id.clone();
        tokio::task::spawn_blocking(move || {
            delete_profile_blocking(&store, secrets.as_ref(), &profile_id)
        })
        .await
        .map_err(|error| spawn_error(error, "Delete connection"))?
    }?;

    pool.close_profile(&profile_id).await;
    Ok(profiles)
}

async fn read_secret(
    secrets: Arc<dyn SecretStore>,
    profile_id: String,
) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || secrets.get_password(&profile_id))
        .await
        .map_err(|error| spawn_error(error, "Keyring"))?
        .map_err(keyring_read_error)
}

pub async fn test_form(
    pool: Arc<PoolManager>,
    secrets: Arc<dyn SecretStore>,
    draft: FormDraft,
) -> Result<String, String> {
    let password = if !draft.password.is_empty() {
        Some(draft.password.clone())
    } else if let (Some(profile_id), false) = (&draft.original_id, draft.clear_saved_password) {
        read_secret(secrets, profile_id.clone()).await?
    } else {
        None
    };

    let profile = draft.into_profile("probe".to_string());
    pool.probe_connection(&profile, password.as_deref(), None)
        .await
        .map_err(|error| error.to_string())
}

pub async fn test_saved_profile(
    pool: Arc<PoolManager>,
    secrets: Arc<dyn SecretStore>,
    profile: ConnectionProfile,
) -> Result<String, String> {
    let password = read_secret(secrets, profile.id.clone()).await?;
    pool.probe_connection(&profile, password.as_deref(), None)
        .await
        .map_err(|error| error.to_string())
}

pub async fn import_legacy_async(
    store: Arc<ProfileStore>,
    secrets: Arc<dyn SecretStore>,
    summary: LegacySummary,
) -> Result<(Vec<ConnectionProfile>, LegacyImportReport), String> {
    tokio::task::spawn_blocking(move || {
        let report =
            import_legacy(&store, secrets.as_ref(), &summary).map_err(|error| error.to_string())?;
        let profiles = store.load_profiles().map_err(|error| error.to_string())?;
        Ok((profiles, report))
    })
    .await
    .map_err(|error| spawn_error(error, "Legacy import"))?
}

/// Open a saved profile in the workspace: read the password from the keyring
/// and confirm the connection by reading the server version.
pub async fn connect_profile(
    pool: Arc<PoolManager>,
    secrets: Arc<dyn SecretStore>,
    profile: ConnectionProfile,
) -> Result<String, String> {
    let password = read_secret(secrets, profile.id.clone()).await?;
    let mysql_pool = match pool.pool(&profile, password.as_deref(), None).await {
        Ok(pool) => pool,
        Err(error) => {
            return Err(format!(
                "Could not connect to {}:{} — {error}",
                profile.host, profile.port
            ));
        }
    };

    match grid_core::server_version(&mysql_pool).await {
        Ok(version) => Ok(version),
        Err(error) => {
            pool.close_profile(&profile.id).await;
            Err(format!(
                "Connected to {}:{} but could not read the server version: {error}",
                profile.host, profile.port
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str) -> ConnectionProfile {
        ConnectionProfile {
            id: id.to_string(),
            name: "Local".to_string(),
            host: "127.0.0.1".to_string(),
            port: 3306,
            user: "root".to_string(),
            database: None,
        }
    }

    #[test]
    fn form_validation_reports_each_field() {
        let mut form = ConnectionForm::new();
        form.name = "  ".to_string();
        form.host = String::new();
        form.port = "70000".to_string();
        form.user = String::new();
        assert!(form.validate().is_none());
        assert_eq!(form.errors.name.as_deref(), Some("Name is required"));
        assert_eq!(form.errors.host.as_deref(), Some("Host is required"));
        assert_eq!(
            form.errors.port.as_deref(),
            Some("Enter a port from 1 to 65535")
        );
        assert_eq!(form.errors.user.as_deref(), Some("Username is required"));
    }

    #[test]
    fn form_validation_builds_trimmed_draft_and_optional_database() {
        let mut form = ConnectionForm::new();
        form.name = " Local ".to_string();
        form.host = " 127.0.0.1 ".to_string();
        form.port = "3307".to_string();
        form.user = " root ".to_string();
        form.database = "  ".to_string();
        let draft = form.validate().expect("form should validate");
        assert_eq!(draft.name, "Local");
        assert_eq!(draft.host, "127.0.0.1");
        assert_eq!(draft.port, 3307);
        assert_eq!(draft.user, "root");
        assert_eq!(draft.database, None);
    }

    #[test]
    fn typing_a_password_clears_clear_saved_flag() {
        let mut form = ConnectionForm::edit(&profile("p1"));
        form.toggle_clear_saved_password();
        assert!(form.clear_saved_password);
        form.apply_field(FormField::Password, "new-secret".to_string());
        assert!(!form.clear_saved_password);
        assert_eq!(form.password, "new-secret");
    }

    use std::collections::HashMap;
    use std::fs;
    use std::sync::Mutex;

    use grid_core::{CoreError, CoreResult, ProfileStore};

    #[derive(Default)]
    struct FakeSecrets {
        values: Mutex<HashMap<String, String>>,
    }

    impl FakeSecrets {
        fn password(&self, profile_id: &str) -> Option<String> {
            self.values.lock().unwrap().get(profile_id).cloned()
        }
    }

    impl SecretStore for FakeSecrets {
        fn set_password(&self, profile_id: &str, password: &str) -> CoreResult<()> {
            self.values
                .lock()
                .unwrap()
                .insert(profile_id.to_string(), password.to_string());
            Ok(())
        }

        fn get_password(&self, profile_id: &str) -> CoreResult<Option<String>> {
            Ok(self.password(profile_id))
        }

        fn delete_password(&self, profile_id: &str) -> CoreResult<()> {
            self.values.lock().unwrap().remove(profile_id);
            Ok(())
        }
    }

    fn draft(
        original_id: Option<&str>,
        name: &str,
        port: u16,
        password: &str,
        clear_saved_password: bool,
    ) -> FormDraft {
        FormDraft {
            original_id: original_id.map(str::to_string),
            name: name.to_string(),
            host: "127.0.0.1".to_string(),
            port,
            user: "root".to_string(),
            password: password.to_string(),
            database: None,
            clear_saved_password,
        }
    }

    #[tokio::test]
    async fn save_edit_and_delete_never_write_plaintext_passwords() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("profiles.json");
        let store = Arc::new(ProfileStore::with_path(&config_path));
        let fake = Arc::new(FakeSecrets::default());
        let secrets: Arc<dyn SecretStore> = fake.clone();
        let pool = Arc::new(PoolManager::new());

        let profiles = save_profile(
            store.clone(),
            secrets.clone(),
            pool.clone(),
            draft(None, "Local", 3306, "s3cret", false),
        )
        .await
        .unwrap();
        assert_eq!(profiles.len(), 1);
        let id = profiles[0].id.clone();
        assert_eq!(fake.password(&id).as_deref(), Some("s3cret"));
        let saved = fs::read_to_string(&config_path).unwrap();
        assert!(!saved.contains("s3cret"));
        assert!(!saved.contains("password"));
        assert!(saved.contains("Local"));

        // Editing with a blank password keeps the saved keyring secret.
        let profiles = save_profile(
            store.clone(),
            secrets.clone(),
            pool.clone(),
            draft(Some(&id), "Renamed", 3307, "", false),
        )
        .await
        .unwrap();
        assert_eq!(profiles[0].name, "Renamed");
        assert_eq!(profiles[0].port, 3307);
        assert_eq!(fake.password(&id).as_deref(), Some("s3cret"));

        // Typing a password replaces the secret.
        save_profile(
            store.clone(),
            secrets.clone(),
            pool.clone(),
            draft(Some(&id), "Renamed", 3307, "new-secret", false),
        )
        .await
        .unwrap();
        assert_eq!(fake.password(&id).as_deref(), Some("new-secret"));

        // Clearing the saved password removes the secret.
        save_profile(
            store.clone(),
            secrets.clone(),
            pool.clone(),
            draft(Some(&id), "Renamed", 3307, "", true),
        )
        .await
        .unwrap();
        assert_eq!(fake.password(&id), None);

        // Deleting removes the profile and its secret.
        fake.set_password(&id, "again").unwrap();
        let profiles = delete_profile(store.clone(), secrets.clone(), pool.clone(), id.clone())
            .await
            .unwrap();
        assert!(profiles.is_empty());
        assert_eq!(fake.password(&id), None);
        assert!(!fs::read_to_string(&config_path)
            .unwrap()
            .contains("Renamed"));
    }

    #[tokio::test]
    async fn initial_load_offers_legacy_import_without_touching_files() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("config/profiles.json");
        let legacy_path = dir.path().join(".grid_connections.json");
        let original = r#"[{"id":"legacy-1","name":"Legacy Local","type":"mysql","host":"127.0.0.1","port":3306,"username":"root","password":"legacy-secret"}]"#;
        fs::write(&legacy_path, original).unwrap();

        let store = Arc::new(ProfileStore::with_path(&config_path));
        let load = load_initial(store.clone(), Some(legacy_path.clone())).await;

        assert!(load.error.is_none());
        assert!(load.warning.is_none());
        assert!(load.profiles.is_empty());
        let summary = load.legacy_prompt.expect("legacy import prompt");
        assert_eq!(summary.connection_count, 1);
        assert_eq!(fs::read_to_string(&legacy_path).unwrap(), original);
        assert!(!config_path.exists());
    }

    #[tokio::test]
    async fn keyring_failure_does_not_save_the_profile() {
        struct UnavailableSecrets;
        impl SecretStore for UnavailableSecrets {
            fn set_password(&self, _: &str, _: &str) -> CoreResult<()> {
                Err(CoreError::Keyring("keyring unavailable".into()))
            }
            fn get_password(&self, _: &str) -> CoreResult<Option<String>> {
                Err(CoreError::Keyring("keyring unavailable".into()))
            }
            fn delete_password(&self, _: &str) -> CoreResult<()> {
                Err(CoreError::Keyring("keyring unavailable".into()))
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("profiles.json");
        let store = Arc::new(ProfileStore::with_path(&config_path));
        let secrets: Arc<dyn SecretStore> = Arc::new(UnavailableSecrets);

        let error = save_profile(
            store.clone(),
            secrets,
            Arc::new(PoolManager::new()),
            draft(None, "Local", 3306, "s3cret", false),
        )
        .await
        .unwrap_err();
        assert!(error.contains("keyring unavailable"));
        assert!(store.load_profiles().unwrap().is_empty());
        assert!(!config_path.exists());
    }

    #[test]
    fn filtering_matches_name_host_and_user() {
        let state = ConnectionsState {
            profiles: vec![
                ConnectionProfile {
                    name: "Local".to_string(),
                    ..profile("p1")
                },
                ConnectionProfile {
                    id: "p2".to_string(),
                    name: "Staging".to_string(),
                    host: "db.staging".to_string(),
                    port: 3306,
                    user: "deploy".to_string(),
                    database: None,
                },
            ],
            search: "STAGING".to_string(),
            ..ConnectionsState::default()
        };
        let filtered = state.filtered_profiles();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, "p2");
    }
}
