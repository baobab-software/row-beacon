use crate::core::errors::{AppError, ErrorCode};
use std::io::ErrorKind;

/// Map driver errors onto stable, sanitized application errors. Raw driver
/// messages are never forwarded because they can contain hostnames, usernames
/// or fragments of connection strings.
pub fn connect(error: sqlx::Error) -> AppError {
    match error {
        sqlx::Error::Tls(_) => AppError::new(
            ErrorCode::TlsError,
            "TLS verification failed. Check the server certificate, hostname and SSL mode.",
        ),
        sqlx::Error::Io(error) => match error.kind() {
            ErrorKind::ConnectionRefused => AppError::new(
                ErrorCode::ConnectionRefused,
                "The database refused the connection. Check the host, port and that PostgreSQL is running.",
            ),
            ErrorKind::TimedOut | ErrorKind::WouldBlock => AppError::new(
                ErrorCode::ConnectionTimeout,
                "The connection timed out. Check the host, port and network access.",
            ),
            _ => AppError::new(
                ErrorCode::HostResolutionFailed,
                "Could not reach the database host. Check the hostname and network access.",
            ),
        },
        sqlx::Error::PoolTimedOut => AppError::new(
            ErrorCode::ConnectionTimeout,
            "The connection timed out. Check the host, port and network access.",
        ),
        sqlx::Error::Configuration(_) => AppError::new(
            ErrorCode::InvalidConnectionConfiguration,
            "The PostgreSQL connection settings are invalid.",
        ),
        sqlx::Error::Database(error) => match error.code().as_deref() {
            Some("28P01" | "28000" | "42501") => AppError::new(
                ErrorCode::AuthenticationFailed,
                "The database rejected the supplied credentials or permissions.",
            ),
            Some("3D000") => AppError::new(
                ErrorCode::DatabaseNotFound,
                "The selected database does not exist or is not accessible.",
            ),
            Some("57P03" | "53300") => AppError::new(
                ErrorCode::ConnectionRefused,
                "The database is not accepting connections right now. Try again shortly.",
            ),
            _ => AppError::new(
                ErrorCode::ConnectionRefused,
                "The database could not accept the connection.",
            ),
        },
        _ => AppError::new(
            ErrorCode::ConnectionRefused,
            "The database could not accept the connection.",
        ),
    }
}

pub fn query(error: sqlx::Error) -> AppError {
    match error {
        sqlx::Error::Database(error) => {
            let message = match error.code().as_deref() {
                Some("42601" | "42000") => "Check the SQL syntax and database permissions.",
                Some("42P01" | "42S02") => "The referenced table or view does not exist.",
                Some("42501") => {
                    "The database account does not have permission for this operation."
                }
                Some("57014") => "The database cancelled the query.",
                _ => "The database could not execute this statement.",
            };
            AppError::new(ErrorCode::InternalError, message)
        }
        _ => AppError::new(
            ErrorCode::InternalError,
            "The query could not be completed.",
        ),
    }
}
