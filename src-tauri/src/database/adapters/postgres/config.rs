use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::model::{ConnectionConfig, SslMode};

const MIN_TIMEOUT_MS: u32 = 1_000;
const MAX_TIMEOUT_MS: u32 = 120_000;
const MAX_IDENTIFIER: usize = 128;

pub fn validate(config: &ConnectionConfig) -> AppResult<()> {
    let host = config.host.trim();
    if host.is_empty() {
        return Err(invalid("Enter a PostgreSQL hostname or IP address."));
    }
    if host.chars().any(char::is_whitespace) || host.contains(['/', '@', '?', '#', '\\']) {
        return Err(invalid(
            "Enter only a hostname or IP address, without a scheme or path.",
        ));
    }
    if host.starts_with('[') != host.ends_with(']') {
        return Err(invalid(
            "Enter a valid IPv6 address including both brackets.",
        ));
    }

    if matches!(config.port, Some(0)) {
        return Err(invalid("Enter a port between 1 and 65535."));
    }
    if config.effective_port().is_none() {
        return Err(invalid("PostgreSQL requires a port."));
    }

    if config.username.trim().is_empty() {
        return Err(invalid("Enter a database username."));
    }
    if config.username.chars().count() > MAX_IDENTIFIER
        || config.database.chars().count() > MAX_IDENTIFIER
    {
        return Err(invalid(
            "The username and database name must be 128 characters or fewer.",
        ));
    }
    if config.database.contains('\0') || config.username.contains('\0') {
        return Err(invalid(
            "The username or database name contains invalid characters.",
        ));
    }

    if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&config.connection_timeout_ms) {
        return Err(invalid(
            "Choose a connection timeout between 1 and 120 seconds.",
        ));
    }
    if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&config.query_timeout_ms) {
        return Err(invalid("Choose a query timeout between 1 and 120 seconds."));
    }

    if !SslMode::ALL.contains(&config.ssl_mode) {
        return Err(invalid("Choose a supported SSL mode."));
    }

    if !config.file_path.trim().is_empty() {
        return Err(invalid(
            "PostgreSQL connections do not use a database file.",
        ));
    }

    Ok(())
}

fn invalid(message: &str) -> AppError {
    AppError::new(ErrorCode::InvalidConnectionConfiguration, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::model::Engine;

    fn config() -> ConnectionConfig {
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

    #[test]
    fn accepts_a_valid_configuration() {
        assert!(validate(&config()).is_ok());
    }

    #[test]
    fn rejects_empty_hosts_and_ports() {
        assert!(
            validate(&ConnectionConfig {
                host: "  ".into(),
                ..config()
            })
            .is_err()
        );
        assert!(
            validate(&ConnectionConfig {
                port: Some(0),
                ..config()
            })
            .is_err()
        );
    }

    #[test]
    fn rejects_hosts_that_look_like_urls() {
        assert!(
            validate(&ConnectionConfig {
                host: "postgres://db/app".into(),
                ..config()
            })
            .is_err()
        );
    }

    #[test]
    fn accepts_ipv6_and_rejects_unbalanced_brackets() {
        assert!(
            validate(&ConnectionConfig {
                host: "[::1]".into(),
                ..config()
            })
            .is_ok()
        );
        assert!(
            validate(&ConnectionConfig {
                host: "[::1".into(),
                ..config()
            })
            .is_err()
        );
    }

    #[test]
    fn rejects_out_of_range_timeouts() {
        assert!(
            validate(&ConnectionConfig {
                connection_timeout_ms: 0,
                ..config()
            })
            .is_err()
        );
        assert!(
            validate(&ConnectionConfig {
                query_timeout_ms: 500_000,
                ..config()
            })
            .is_err()
        );
    }
}
