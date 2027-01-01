use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::model::{
    ConnectionConfig, DEFAULT_CONNECTION_TIMEOUT_MS, DEFAULT_QUERY_TIMEOUT_MS, Engine, Environment,
    SslMode,
};
use crate::features::connections::models::ParsedConnectionUrl;
use percent_encoding::percent_decode_str;
use url::{Host, Url};

const MIN_TIMEOUT_MS: u32 = 1_000;
const MAX_TIMEOUT_MS: u32 = 120_000;

pub struct ValidatedProfile {
    pub name: String,
    pub color: Option<String>,
    pub description: Option<String>,
}

pub fn validate_profile(
    name: &str,
    environment: Environment,
    config: &ConnectionConfig,
    color: Option<&str>,
    description: Option<&str>,
) -> AppResult<ValidatedProfile> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(AppError::validation(
            "Enter a connection name between 1 and 100 characters.",
        ));
    }

    let color = validate_color(color)?;
    let description = description.map(str::trim).filter(|value| !value.is_empty());
    if description.is_some_and(|value| value.chars().count() > 500) {
        return Err(AppError::validation(
            "The connection description must be 500 characters or fewer.",
        ));
    }

    if ![
        Environment::Development,
        Environment::Testing,
        Environment::Staging,
        Environment::Production,
        Environment::Other,
    ]
    .contains(&environment)
    {
        return Err(AppError::validation("Choose a supported environment."));
    }

    validate_config(config)?;

    Ok(ValidatedProfile {
        name: name.to_owned(),
        color,
        description: description.map(str::to_owned),
    })
}

pub fn validate_config(config: &ConnectionConfig) -> AppResult<()> {
    if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&config.connection_timeout_ms) {
        return Err(AppError::validation(
            "Choose a connection timeout between 1 and 120 seconds.",
        ));
    }
    if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&config.query_timeout_ms) {
        return Err(AppError::validation(
            "Choose a query timeout between 1 and 120 seconds.",
        ));
    }

    if config.engine == Engine::Sqlite {
        if config.file_path.trim().is_empty() {
            return Err(AppError::validation(
                "Choose an existing SQLite database file.",
            ));
        }
        return Ok(());
    }

    let host = config.host.trim();
    if host.is_empty() {
        return Err(AppError::validation("Enter a hostname or IP address."));
    }
    if host.chars().any(char::is_whitespace) || host.contains(['/', '@', '?', '#', '\\']) {
        return Err(AppError::validation(
            "Enter only a hostname or IP address, without a scheme or path.",
        ));
    }
    if host.starts_with('[') != host.ends_with(']') {
        return Err(AppError::validation(
            "Enter a valid IPv6 address including both brackets.",
        ));
    }
    if config.port == Some(0) {
        return Err(AppError::validation("Enter a port between 1 and 65535."));
    }
    if config.username.trim().is_empty() {
        return Err(AppError::validation("Enter a database username."));
    }
    if config.username.chars().count() > 128 || config.database.chars().count() > 128 {
        return Err(AppError::validation(
            "The username and database name must be 128 characters or fewer.",
        ));
    }
    if !config.engine.supports_ssl() && config.ssl_mode != SslMode::Disable {
        return Err(AppError::validation(
            "This database engine does not support SSL.",
        ));
    }
    Ok(())
}

fn validate_color(color: Option<&str>) -> AppResult<Option<String>> {
    match color.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(None),
        Some(value) => {
            if !is_hex_color(value) {
                return Err(AppError::validation(
                    "Choose a connection colour in #RRGGBB format.",
                ));
            }
            Ok(Some(value.to_ascii_uppercase()))
        }
    }
}

pub fn is_hex_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn parse_connection_url(value: &str) -> AppResult<ParsedConnectionUrl> {
    let value = value.trim();
    if value.is_empty() {
        return Err(invalid_url(
            "Enter a PostgreSQL, MySQL or MariaDB connection URL.",
        ));
    }
    let url = Url::parse(value).map_err(|_| invalid_url("Enter a valid connection URL."))?;
    let engine = match url.scheme() {
        "postgres" | "postgresql" => Engine::Postgresql,
        "mysql" => Engine::Mysql,
        "mariadb" => Engine::Mariadb,
        _ => {
            return Err(invalid_url(
                "Use a PostgreSQL, MySQL or MariaDB connection URL.",
            ));
        }
    };
    if url.fragment().is_some() {
        return Err(invalid_url("Connection URLs cannot contain a fragment."));
    }

    let host = match url.host() {
        Some(Host::Domain(domain)) if !domain.is_empty() => domain.to_owned(),
        Some(Host::Ipv4(address)) => address.to_string(),
        Some(Host::Ipv6(address)) => format!("[{address}]"),
        _ => return Err(invalid_url("The URL must contain a database hostname.")),
    };

    let username = decode(url.username())?;
    if username.trim().is_empty() {
        return Err(invalid_url("The URL must contain a database username."));
    }

    let database = decode(url.path().trim_start_matches('/'))?;
    if database.trim().is_empty() {
        return Err(invalid_url("The URL must contain a database name."));
    }

    let password = url.password().map(decode).transpose()?;

    let mut ssl_mode = SslMode::VerifyFull;
    let mut connection_timeout_ms = DEFAULT_CONNECTION_TIMEOUT_MS;

    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "sslmode" | "ssl-mode" => {
                ssl_mode = match value.to_ascii_lowercase().as_str() {
                    "disable" | "disabled" => SslMode::Disable,
                    "prefer" | "preferred" => SslMode::Prefer,
                    "require" | "required" => SslMode::Require,
                    "verify-ca" => SslMode::VerifyCa,
                    "verify-full" | "verify-identity" => SslMode::VerifyFull,
                    "allow" => {
                        return Err(invalid_url(
                            "The \"allow\" SSL mode is not supported. Use disable or prefer.",
                        ));
                    }
                    _ => {
                        return Err(invalid_url(
                            "The URL contains an unsupported sslmode value.",
                        ));
                    }
                };
            }
            "connect_timeout" => {
                let seconds = value
                    .parse::<u32>()
                    .map_err(|_| invalid_url("connect_timeout must be a number of seconds."))?;
                connection_timeout_ms = seconds.saturating_mul(1_000);
                if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&connection_timeout_ms) {
                    return Err(invalid_url(
                        "connect_timeout must be between 1 and 120 seconds.",
                    ));
                }
            }
            "application_name" => {}
            _ => return Err(invalid_url("The URL contains an unsupported parameter.")),
        }
    }

    let config = ConnectionConfig {
        engine,
        host,
        port: url.port(),
        database: database.trim().to_owned(),
        username,
        file_path: String::new(),
        ssl_mode,
        connection_timeout_ms,
        query_timeout_ms: DEFAULT_QUERY_TIMEOUT_MS,
        read_only: false,
    };

    Ok(ParsedConnectionUrl {
        suggested_name: Some(config.database.chars().take(100).collect()),
        config,
        password,
    })
}

fn decode(value: &str) -> AppResult<String> {
    percent_decode_str(value)
        .decode_utf8()
        .map(|value| value.into_owned())
        .map_err(|_| invalid_url("The URL contains invalid percent-encoded characters."))
}

fn invalid_url(message: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::InvalidConnectionUrl, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> ConnectionConfig {
        ConnectionConfig {
            engine: Engine::Postgresql,
            host: "localhost".into(),
            port: Some(5432),
            database: "app".into(),
            username: "app".into(),
            file_path: String::new(),
            ssl_mode: SslMode::VerifyFull,
            connection_timeout_ms: 10_000,
            query_timeout_ms: 30_000,
            read_only: false,
        }
    }

    fn connection_url(
        scheme: &str,
        username: &str,
        password: &str,
        host: &str,
        path: &str,
    ) -> String {
        format!("{scheme}://{username}:{password}@{host}{path}")
    }

    #[test]
    fn parses_a_standard_postgres_url() {
        let parsed = parse_connection_url(&connection_url(
            "postgresql",
            "alice",
            "p%40ss",
            "localhost:5432",
            "/example_db",
        ))
        .unwrap();
        assert_eq!(parsed.config.host, "localhost");
        assert_eq!(parsed.config.port, Some(5432));
        assert_eq!(parsed.config.username, "alice");
        assert_eq!(parsed.config.database, "example_db");
        assert_eq!(parsed.password.as_deref(), Some("p@ss"));
        assert_eq!(parsed.config.ssl_mode, SslMode::VerifyFull);
    }

    #[test]
    fn parses_ipv6_and_postgres_scheme() {
        let parsed = parse_connection_url(&connection_url(
            "postgres",
            "bob",
            "example",
            "[2001:db8::1]:5433",
            "/app",
        ))
        .unwrap();
        assert_eq!(parsed.config.host, "[2001:db8::1]");
        assert_eq!(parsed.config.port, Some(5433));
    }

    #[test]
    fn parses_mysql_url_with_verified_tls_and_encoded_components() {
        let parsed = parse_connection_url(&connection_url(
            "mysql",
            "fixture%20user",
            "p%40ss%3Avalue",
            "[2001:db8::2]",
            "/order%20data?ssl-mode=verify-identity&connect_timeout=5",
        ))
        .unwrap();
        assert_eq!(parsed.config.engine, Engine::Mysql);
        assert_eq!(parsed.config.host, "[2001:db8::2]");
        assert_eq!(parsed.config.effective_port(), Some(3306));
        assert_eq!(parsed.config.username, "fixture user");
        assert_eq!(parsed.config.database, "order data");
        assert_eq!(parsed.config.ssl_mode, SslMode::VerifyFull);
        assert_eq!(parsed.config.connection_timeout_ms, 5_000);
        assert_eq!(parsed.password.as_deref(), Some("p@ss:value"));
    }

    #[test]
    fn rejects_unsupported_url_schemes() {
        assert_eq!(
            parse_connection_url(&connection_url(
                "sqlserver",
                "user",
                "example",
                "localhost",
                "/app",
            ))
            .unwrap_err()
            .code,
            ErrorCode::InvalidConnectionUrl
        );
    }

    #[test]
    fn rejects_invalid_ports_and_missing_parts() {
        assert!(
            parse_connection_url(&connection_url(
                "postgresql",
                "user",
                "example",
                "localhost:99999",
                "/app",
            ))
            .is_err()
        );
        assert!(parse_connection_url("postgresql://localhost/app").is_err());
        assert!(parse_connection_url("postgresql://user@localhost").is_err());
        assert!(parse_connection_url("not a url").is_err());
    }

    #[test]
    fn maps_ssl_modes_and_timeouts() {
        let parsed = parse_connection_url(&connection_url(
            "postgresql",
            "user",
            "example",
            "localhost",
            "/app?sslmode=require&connect_timeout=5",
        ))
        .unwrap();
        assert_eq!(parsed.config.ssl_mode, SslMode::Require);
        assert_eq!(parsed.config.connection_timeout_ms, 5_000);
    }

    #[test]
    fn rejects_unsupported_security_parameters() {
        assert!(
            parse_connection_url(&connection_url(
                "postgresql",
                "user",
                "example",
                "localhost",
                "/app?sslmode=allow",
            ))
            .is_err()
        );
        assert!(
            parse_connection_url(&connection_url(
                "postgresql",
                "user",
                "example",
                "localhost",
                "/app?channel_binding=require",
            ))
            .is_err()
        );
        assert!(
            parse_connection_url(&connection_url(
                "postgresql",
                "user",
                "example",
                "localhost",
                "/app?connect_timeout=0",
            ))
            .is_err()
        );
    }

    #[test]
    fn credentials_are_never_part_of_the_config() {
        let password = "not-a-real-password";
        let parsed = parse_connection_url(&connection_url(
            "postgresql",
            "alice",
            password,
            "localhost",
            "/app",
        ))
        .unwrap();
        let config = serde_json::to_string(&parsed.config).unwrap();
        assert!(!config.contains(password));
        assert!(config.contains("alice"));
    }

    #[test]
    fn validates_names_colors_and_description() {
        let config = valid();
        assert!(
            validate_profile(
                "App",
                Environment::Development,
                &config,
                Some("#12abEF"),
                None
            )
            .is_ok()
        );
        assert!(validate_profile("", Environment::Development, &config, None, None).is_err());
        assert!(
            validate_profile("App", Environment::Development, &config, Some("red"), None).is_err()
        );
        assert!(
            validate_profile(
                "App",
                Environment::Development,
                &config,
                None,
                Some(&"x".repeat(501))
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_invalid_timeouts_and_hosts() {
        assert!(
            validate_config(&ConnectionConfig {
                connection_timeout_ms: 0,
                ..valid()
            })
            .is_err()
        );
        assert!(
            validate_config(&ConnectionConfig {
                port: Some(0),
                ..valid()
            })
            .is_err()
        );
        assert!(
            validate_config(&ConnectionConfig {
                host: "https://example.com".into(),
                ..valid()
            })
            .is_err()
        );
    }
}
