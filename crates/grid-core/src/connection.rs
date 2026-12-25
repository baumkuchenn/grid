use std::collections::HashMap;

use std::sync::{Mutex, MutexGuard};

use sqlx::mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions};

use crate::error::CoreResult;

/// A saved connection, without the password (that lives in the OS keyring).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ConnectionProfile {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub database: Option<String>,
}

impl ConnectionProfile {
    /// Build typed connect options. Unlike the Flutter app we never concatenate
    /// a `mysql://` URL, so credentials are not silently mangled.
    pub fn connect_options(&self, password: Option<&str>) -> MySqlConnectOptions {
        let mut options = MySqlConnectOptions::new()
            .host(&self.host)
            .port(self.port)
            .username(&self.user);
        if let Some(password) = password {
            options = options.password(password);
        }
        options
    }

    fn options_for(&self, password: Option<&str>, database: Option<&str>) -> MySqlConnectOptions {
        let mut options = self.connect_options(password);
        if let Some(database) = database.or(self.database.as_deref()) {
            if !database.is_empty() {
                options = options.database(database);
            }
        }
        options
    }

    fn pool_key(&self, database: Option<&str>) -> String {
        let database = database
            .map(str::to_owned)
            .or_else(|| self.database.clone())
            .unwrap_or_default();
        format!("{}:{database}", self.id)
    }
}

/// Caches one pool per profile + database, mirroring the Flutter app's pool
/// cache but keyed by profile id instead of a full URL.
#[derive(Default)]
pub struct PoolManager {
    pools: Mutex<HashMap<String, MySqlPool>>,
}

impl PoolManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Map access is always short and never held across an `await`, so a
    /// standard mutex keeps pool removal synchronous for callers that need to
    /// detach pools before an async close (for example, leaving a workspace).
    fn lock_pools(&self) -> MutexGuard<'_, HashMap<String, MySqlPool>> {
        self.pools
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Return a pool for `database` (or the profile default). Creates it on
    /// first use; concurrent callers race safely and the loser is closed.
    pub async fn pool(
        &self,
        profile: &ConnectionProfile,
        password: Option<&str>,
        database: Option<&str>,
    ) -> CoreResult<MySqlPool> {
        let key = profile.pool_key(database);
        if let Some(pool) = self.lock_pools().get(&key).cloned() {
            return Ok(pool);
        }

        let options = profile.options_for(password, database);

        let pool = MySqlPoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await?;

        let existing = {
            let mut pools = self.lock_pools();
            match pools.get(&key).cloned() {
                Some(existing) => Some(existing),
                None => {
                    pools.insert(key, pool.clone());
                    None
                }
            }
        };

        if let Some(existing) = existing {
            pool.close().await;
            Ok(existing)
        } else {
            Ok(pool)
        }
    }

    /// Return the cached pool for `profile`/`database` without connecting.
    pub async fn cached_pool(
        &self,
        profile: &ConnectionProfile,
        database: Option<&str>,
    ) -> Option<MySqlPool> {
        let key = profile.pool_key(database);
        self.lock_pools().get(&key).cloned()
    }

    /// Check that the cached pool for this profile can answer `SELECT 1`.
    /// Never creates a pool and never reads credentials.
    pub async fn check_cached_connection(
        &self,
        profile: &ConnectionProfile,
        database: Option<&str>,
    ) -> bool {
        match self.cached_pool(profile, database).await {
            Some(pool) => test_connection(&pool).await,
            None => false,
        }
    }

    /// Mirror `test_mysql_connection`: `SELECT 1` on a cached/created pool.
    pub async fn test_connection(
        &self,
        profile: &ConnectionProfile,
        password: Option<&str>,
        database: Option<&str>,
    ) -> bool {
        match self.pool(profile, password, database).await {
            Ok(pool) => test_connection(&pool).await,
            Err(_) => false,
        }
    }

    /// Test an unsaved or edited profile on a throwaway single connection.
    /// The cached pools are neither read nor modified. Returns the server
    /// version so callers can show a useful success message.
    pub async fn probe_connection(
        &self,
        profile: &ConnectionProfile,
        password: Option<&str>,
        database: Option<&str>,
    ) -> CoreResult<String> {
        let options = profile.options_for(password, database);
        let pool = MySqlPoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        let result = crate::query::server_version(&pool).await;
        pool.close().await;
        result
    }

    /// Close and forget the pool for a profile (all databases when `database`
    /// is `None`).
    pub async fn close(&self, profile: &ConnectionProfile, database: Option<&str>) {
        let key = profile.pool_key(database);
        let pool = { self.lock_pools().remove(&key) };
        if let Some(pool) = pool {
            pool.close().await;
        }
    }

    /// Synchronously detach and return every pool that belongs to a profile
    /// id. Callers close the returned pools asynchronously; because the map
    /// entries are gone immediately, a freshly opened session never has its
    /// new pools closed by a previous session's close task.
    pub fn take_profile(&self, profile_id: &str) -> Vec<MySqlPool> {
        let prefix = format!("{profile_id}:");
        let mut pools = self.lock_pools();
        let keys: Vec<String> = pools
            .keys()
            .filter(|key| key.starts_with(&prefix))
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|key| pools.remove(&key))
            .collect()
    }

    /// Close and forget every pool that belongs to a profile id.
    pub async fn close_profile(&self, profile_id: &str) {
        for pool in self.take_profile(profile_id) {
            pool.close().await;
        }
    }

    pub async fn close_all(&self) {
        let pools: Vec<MySqlPool> = { self.lock_pools().drain().map(|(_, p)| p).collect() };
        for pool in pools {
            pool.close().await;
        }
    }
}

/// Check that a pool can answer `SELECT 1`.
pub async fn test_connection(pool: &MySqlPool) -> bool {
    sqlx::query("SELECT 1").fetch_one(pool).await.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> ConnectionProfile {
        ConnectionProfile {
            id: "no-pool".to_string(),
            name: "No pool".to_string(),
            host: "127.0.0.1".to_string(),
            port: 3306,
            user: "root".to_string(),
            database: None,
        }
    }

    #[tokio::test]
    async fn cached_pool_is_absent_before_connecting() {
        let manager = PoolManager::new();
        let profile = profile();
        assert!(manager.cached_pool(&profile, None).await.is_none());
        assert!(!manager.check_cached_connection(&profile, None).await);
    }
}
