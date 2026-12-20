use std::collections::HashMap;

use sqlx::mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions};
use tokio::sync::Mutex;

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

    /// Return a pool for `database` (or the profile default). Creates it on
    /// first use; concurrent callers race safely.
    pub async fn pool(
        &self,
        profile: &ConnectionProfile,
        password: Option<&str>,
        database: Option<&str>,
    ) -> CoreResult<MySqlPool> {
        let key = profile.pool_key(database);
        {
            let pools = self.pools.lock().await;
            if let Some(pool) = pools.get(&key) {
                return Ok(pool.clone());
            }
        }

        let mut options = profile.connect_options(password);
        if let Some(database) = database.or(profile.database.as_deref()) {
            if !database.is_empty() {
                options = options.database(database);
            }
        }

        let pool = MySqlPoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await?;

        let mut pools = self.pools.lock().await;
        let pool = pools.entry(key).or_insert(pool).clone();
        Ok(pool)
    }

    /// Close and forget the pool for a profile (all databases when `database`
    /// is `None`).
    pub async fn close(&self, profile: &ConnectionProfile, database: Option<&str>) {
        let key = profile.pool_key(database);
        let pool = self.pools.lock().await.remove(&key);
        if let Some(pool) = pool {
            pool.close().await;
        }
    }

    pub async fn close_all(&self) {
        let pools: Vec<MySqlPool> = self.pools.lock().await.drain().map(|(_, p)| p).collect();
        for pool in pools {
            pool.close().await;
        }
    }
}
