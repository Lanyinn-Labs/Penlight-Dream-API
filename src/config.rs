use std::env;

use thiserror::Error;

/// JP server configuration.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Normalized base URL, always ending in `/api/` like `https://api.garupa.jp/api/`.
    pub base: String,
    /// Player UID embedded in ranking request paths.
    pub uid: String,
    /// Value of the `X-Signature` header, the device UUID.
    pub uuid: String,
    /// Static fallback client version, used until the App Store lookup succeeds.
    pub client_version: String,
    /// `X-Unity-Version` header value.
    pub unity_version: String,
    /// `User-Agent` header value.
    pub user_agent: String,
    /// `X-ClientPlatform` header value.
    pub client_platform: String,
    /// AES-128-CBC encryption key.
    pub encryption_key: [u8; 16],
    /// AES-128-CBC initialization vector.
    pub encryption_iv: [u8; 16],
    /// App Store lookup URL used to auto-detect the client version.
    pub package_url: String,
}

impl ServerConfig {
    /// The server is enabled when its base URL is configured.
    pub fn enabled(&self) -> bool {
        !self.base.is_empty()
    }

    /// A fully disabled config, used when the upstream server is not configured.
    fn disabled() -> Self {
        ServerConfig {
            base: String::new(),
            uid: String::new(),
            uuid: String::new(),
            client_version: String::new(),
            unity_version: String::new(),
            user_agent: String::new(),
            client_platform: String::new(),
            encryption_key: [0; 16],
            encryption_iv: [0; 16],
            package_url: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub server: ServerConfig,
    pub host: String,
    pub port: u16,
    pub api_prefix: String,
    pub log_level: String,
    pub http_timeout_ms: u64,
    pub cache_ttl_ranking_secs: u64,
    pub cache_ttl_master_secs: u64,
    pub cache_ttl_user_secs: u64,
    pub version_ttl_secs: u64,
    /// When non-empty, all `/api/*` requests must send it via
    /// `X-API-Key` or `Authorization: Bearer`.
    pub api_key: String,
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required field: {0}")]
    MissingField(&'static str),
    #[error("{field} must be exactly 16 bytes, got {length}")]
    CipherLength { field: &'static str, length: usize },
    #[error("invalid value for {field}: {value}")]
    InvalidValue { field: &'static str, value: String },
}

fn env_trimmed(key: &str) -> Option<String> {
    env::var(key).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn env_or(key: &str, fallback: &str) -> String {
    env_trimmed(key).unwrap_or_else(|| fallback.to_string())
}

fn parse_value<T: std::str::FromStr>(raw: Option<String>, field: &'static str, fallback: T) -> Result<T, ConfigError> {
    match raw {
        Some(v) => v.parse().map_err(|_| ConfigError::InvalidValue { field, value: v }),
        None => Ok(fallback),
    }
}

fn parse_env<T: std::str::FromStr>(key: &'static str, fallback: T) -> Result<T, ConfigError> {
    parse_value(env_trimmed(key), key, fallback)
}

/// Converts a raw server base into the canonical Garupa API base URL.
///
/// Accepts a full URL or a bare hostname. A bare hostname gets `https://` and
/// `/api/` prepended. An empty value yields an empty string, meaning the
/// server is disabled.
fn to_base_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        if trimmed.ends_with('/') {
            trimmed.to_string()
        } else {
            format!("{trimmed}/")
        }
    } else {
        format!("https://{}/api/", trimmed.trim_end_matches('/'))
    }
}

/// Converts a trimmed string to a 16-byte cipher key or IV.
fn to_cipher_bytes(raw: &str, field: &'static str) -> Result<[u8; 16], ConfigError> {
    let bytes = raw.as_bytes();
    bytes.try_into().map_err(|_| ConfigError::CipherLength {
        field,
        length: bytes.len(),
    })
}

impl Config {
    /// Builds the configuration from environment variables, including `.env`.
    pub fn from_env() -> Result<Self, ConfigError> {
        // `.env.local` takes precedence over `.env`.
        let _ = dotenvy::from_path(".env.local");
        let _ = dotenvy::from_path(".env");

        let base = to_base_url(&env_or("GARUPA_SERVER_BASES", ""));
        let uid = env_or("GARUPA_UIDS", "");
        let uuid = env_or("GARUPA_UUIDS", "");
        let key_raw = env_or("GARUPA_ENCRYPTION_KEYS", "");
        let iv_raw = env_or("GARUPA_ENCRYPTION_IVS", "");

        let server = if base.is_empty() {
            ServerConfig::disabled()
        } else if uid.is_empty() && uuid.is_empty() && key_raw.is_empty() && iv_raw.is_empty() {
            // Allow startup with /health when .env was copied from .env.example without credentials.
            eprintln!(
                "warning: GARUPA_SERVER_BASES is set but GARUPA_UIDS, GARUPA_UUIDS, \
                 GARUPA_ENCRYPTION_KEYS and GARUPA_ENCRYPTION_IVS are empty; \
                 the JP server is disabled"
            );
            ServerConfig::disabled()
        } else {
            if uid.is_empty() {
                return Err(ConfigError::MissingField("GARUPA_UIDS"));
            }
            if uuid.is_empty() {
                return Err(ConfigError::MissingField("GARUPA_UUIDS"));
            }
            if key_raw.is_empty() {
                return Err(ConfigError::MissingField("GARUPA_ENCRYPTION_KEYS"));
            }
            if iv_raw.is_empty() {
                return Err(ConfigError::MissingField("GARUPA_ENCRYPTION_IVS"));
            }
            let encryption_key = to_cipher_bytes(&key_raw, "GARUPA_ENCRYPTION_KEYS")?;
            let encryption_iv = to_cipher_bytes(&iv_raw, "GARUPA_ENCRYPTION_IVS")?;

            let client_version = env_or("GARUPA_CLIENT_VERSIONS", "10.1.3");
            let unity_version = env_or("GARUPA_UNITY_VERSIONS", "2021.3.45f2");
            let default_user_agent = format!("UnityPlayer/{unity_version} (UnityWebRequest/1.0, libcurl/8.5.0-DEV)");
            let user_agent = env_or("GARUPA_USER_AGENTS", &default_user_agent);

            ServerConfig {
                base,
                uid,
                uuid,
                client_version,
                unity_version,
                user_agent,
                client_platform: env_or("GARUPA_CLIENT_PLATFORMS", "iOS"),
                package_url: env_or(
                    "GARUPA_PACKAGE_URLS",
                    "https://itunes.apple.com/jp/lookup?bundleId=jp.co.craftegg.band",
                ),
                encryption_key,
                encryption_iv,
            }
        };

        Ok(Config {
            server,
            host: env_or("HOST", "127.0.0.1"),
            port: parse_env("PORT", 8080)?,
            api_prefix: env_or("API_PREFIX", "/api"),
            log_level: env_or("LOG_LEVEL", "info"),
            http_timeout_ms: parse_env("GARUPA_HTTP_TIMEOUT_MS", 10_000)?,
            cache_ttl_ranking_secs: parse_env("GARUPA_CACHE_TTL_RANKING", 30)?,
            cache_ttl_master_secs: parse_env("GARUPA_CACHE_TTL_MASTER", 3600)?,
            cache_ttl_user_secs: parse_env("GARUPA_CACHE_TTL_USER", 300)?,
            version_ttl_secs: parse_env("GARUPA_VERSION_TTL_SECONDS", 3600)?,
            api_key: env_or("API_KEY", ""),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_base_urls_and_cipher_bytes() {
        assert_eq!(to_base_url("api.garupa.jp"), "https://api.garupa.jp/api/");
        assert_eq!(to_base_url("https://example.com/api"), "https://example.com/api/");
        assert_eq!(to_base_url("  "), "");
        assert_eq!(to_cipher_bytes("0123456789abcdef", "KEY").unwrap(), *b"0123456789abcdef");
        assert!(matches!(
            to_cipher_bytes("short", "KEY"),
            Err(ConfigError::CipherLength { field: "KEY", length: 5 })
        ));
    }

    #[test]
    fn checked_numeric_parsing_rejects_invalid_values() {
        assert_eq!(parse_value(None, "PORT", 8080u16).unwrap(), 8080);
        assert_eq!(parse_value(Some("9090".into()), "PORT", 8080u16).unwrap(), 9090);
        assert!(matches!(
            parse_value(Some("abc".into()), "PORT", 8080u16),
            Err(ConfigError::InvalidValue { field: "PORT", .. })
        ));
    }
}
