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
            let code = error.code();
            let (code_enum, message) = match code.as_deref() {
                Some("57P01" | "57P02" | "57P03" | "08000" | "08003" | "08006") => (
                    ErrorCode::ConnectionLost,
                    "The database connection was lost. Reconnect and try again.",
                ),
                Some("25006") => (
                    ErrorCode::ReadOnlyConnection,
                    "The connection is read-only and cannot execute this statement.",
                ),
                Some("57014") => (
                    ErrorCode::QueryCancelled,
                    "The database cancelled the query.",
                ),
                Some("22P02") => (
                    ErrorCode::ValidationError,
                    "A value is not valid for the column type.",
                ),
                Some("25P02") => (
                    ErrorCode::TransactionError,
                    "The current transaction is aborted. Roll back to continue.",
                ),
                Some("23505") => (ErrorCode::QueryFailed, "A unique constraint was violated."),
                Some("23503") => (
                    ErrorCode::QueryFailed,
                    "A foreign key constraint was violated.",
                ),
                Some("23502") => (
                    ErrorCode::QueryFailed,
                    "A required (NOT NULL) column was missing a value.",
                ),
                Some("23514") => (ErrorCode::QueryFailed, "A check constraint was violated."),
                Some("42601") => (
                    ErrorCode::QueryFailed,
                    "The database reported a SQL syntax error.",
                ),
                Some("42P01" | "42S02") => (
                    ErrorCode::DatabaseObjectNotFound,
                    "The referenced table or view does not exist.",
                ),
                Some("42703" | "42S22") => (
                    ErrorCode::QueryFailed,
                    "The referenced column does not exist.",
                ),
                Some("42501") => (
                    ErrorCode::QueryFailed,
                    "The database account does not have permission for this operation.",
                ),
                Some("40001" | "40P01") => (
                    ErrorCode::TransactionError,
                    "The transaction conflicted with another operation. Roll back and retry.",
                ),
                _ => (
                    ErrorCode::QueryFailed,
                    "The database could not execute this statement.",
                ),
            };
            let suffix = code
                .filter(|code| {
                    !code.is_empty()
                        && code.len() <= 10
                        && code.bytes().all(|byte| byte.is_ascii_alphanumeric())
                })
                .map(|code| format!(" (SQLSTATE {code})"))
                .unwrap_or_default();
            AppError::new(code_enum, format!("{message}{suffix}"))
        }
        sqlx::Error::Io(_) | sqlx::Error::PoolClosed | sqlx::Error::PoolTimedOut => AppError::new(
            ErrorCode::ConnectionLost,
            "The database connection was lost. Reconnect and try again.",
        ),
        _ => AppError::new(ErrorCode::QueryFailed, "The query could not be completed."),
    }
}
