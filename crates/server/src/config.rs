//! Server configuration from the environment.

pub struct Config {
    pub bind: String,
    pub database_url: String,
    pub session_secret: String,
    pub node_timeout_ms: u64,
    pub migrations_dir: Option<String>,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            bind: var("XUI_BIND").unwrap_or_else(|| "0.0.0.0:2053".to_string()),
            database_url: var("XUI_DATABASE_URL")
                .unwrap_or_else(|| "sqlite:///data/xui-cloud.db?mode=rwc".to_string()),
            session_secret: var("SESSION_SECRET").unwrap_or_default(),
            node_timeout_ms: var("XUI_NODE_TIMEOUT_MS")
                .and_then(|v| v.parse().ok())
                .unwrap_or(10_000),
            migrations_dir: var("XUI_MIGRATIONS_DIR"),
        }
    }
}

fn var(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}
