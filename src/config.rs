use std::{env, net::IpAddr};

use thiserror::Error;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub database_max_connections: u32,
    pub host: IpAddr,
    pub port: u16,
    pub log_filter: String,
    pub seed_on_start: bool,
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("DATABASE_URL must be set")]
    MissingDatabaseUrl,
    #[error("APP_DATABASE_MAX_CONNECTIONS must be a valid u32")]
    InvalidDatabaseMaxConnections(#[source] std::num::ParseIntError),
    #[error("APP_HOST must be a valid IP address")]
    InvalidHost(#[source] std::net::AddrParseError),
    #[error("APP_PORT must be a valid u16")]
    InvalidPort(#[source] std::num::ParseIntError),
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        dotenvy::dotenv().ok();

        let database_url = env::var("DATABASE_URL").map_err(|_| ConfigError::MissingDatabaseUrl)?;
        let database_max_connections = env::var("APP_DATABASE_MAX_CONNECTIONS")
            .unwrap_or_else(|_| "10".to_string())
            .parse()
            .map_err(ConfigError::InvalidDatabaseMaxConnections)?;
        let host = env::var("APP_HOST")
            .unwrap_or_else(|_| "0.0.0.0".to_string())
            .parse()
            .map_err(ConfigError::InvalidHost)?;
        let port = env::var("APP_PORT")
            .unwrap_or_else(|_| "3000".to_string())
            .parse()
            .map_err(ConfigError::InvalidPort)?;
        let log_filter = env::var("RUST_LOG")
            .unwrap_or_else(|_| "info,unified_service_scheduler_2=debug".to_string());
        let seed_on_start = env::var("APP_SEED_ON_START")
            .map(|value| matches!(value.as_str(), "1" | "true" | "TRUE" | "yes" | "YES"))
            .unwrap_or(false);

        Ok(Self {
            database_url,
            database_max_connections,
            host,
            port,
            log_filter,
            seed_on_start,
        })
    }
}
