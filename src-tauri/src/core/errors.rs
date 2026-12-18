use serde::Serialize;
use std::fmt;

/// Stable, machine-readable error categories returned across Tauri IPC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    ValidationError,
    StorageError,
    MigrationError,
    WorkspaceNotFound,
    ConnectionNotFound,
    UnsupportedEngine,
    InvalidConnectionConfiguration,
    InvalidConnectionUrl,
    AuthenticationFailed,
    AuthenticationTimeout,
    DatabaseNotFound,
    HostResolutionFailed,
    ConnectionRefused,
    ConnectionTimeout,
    TlsError,
    CredentialStorageUnavailable,
    CredentialNotFound,
    SharedItemConflict,
    SharedItemUnavailable,
    SessionNotFound,
    SessionAlreadyExists,
    NotInitialized,
    QueryCancelled,
    QueryTimeout,
    QueryFailed,
    EvidenceQuotaReached,
    ReadOnlyConnection,
    ConnectionLost,
    TransactionError,
    DatabaseObjectNotFound,
    ExportFailed,
    AiInvalidResponse,
    AiProviderError,
    AiProviderUnavailable,
    AiRateLimited,
    AiUnavailable,
    AiTimeout,
    AiCancelled,
    InternalError,
}

/// The single error contract shared by every command.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
}

pub type AppResult<T> = Result<T, AppError>;

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::ValidationError => "VALIDATION_ERROR",
            ErrorCode::StorageError => "STORAGE_ERROR",
            ErrorCode::MigrationError => "MIGRATION_ERROR",
            ErrorCode::WorkspaceNotFound => "WORKSPACE_NOT_FOUND",
            ErrorCode::ConnectionNotFound => "CONNECTION_NOT_FOUND",
            ErrorCode::UnsupportedEngine => "UNSUPPORTED_ENGINE",
            ErrorCode::InvalidConnectionConfiguration => "INVALID_CONNECTION_CONFIGURATION",
            ErrorCode::InvalidConnectionUrl => "INVALID_CONNECTION_URL",
            ErrorCode::AuthenticationFailed => "AUTHENTICATION_FAILED",
            ErrorCode::AuthenticationTimeout => "AUTHENTICATION_TIMEOUT",
            ErrorCode::DatabaseNotFound => "DATABASE_NOT_FOUND",
            ErrorCode::HostResolutionFailed => "HOST_RESOLUTION_FAILED",
            ErrorCode::ConnectionRefused => "CONNECTION_REFUSED",
            ErrorCode::ConnectionTimeout => "CONNECTION_TIMEOUT",
            ErrorCode::TlsError => "TLS_ERROR",
            ErrorCode::CredentialStorageUnavailable => "CREDENTIAL_STORAGE_UNAVAILABLE",
            ErrorCode::CredentialNotFound => "CREDENTIAL_NOT_FOUND",
            ErrorCode::SharedItemConflict => "SHARED_ITEM_CONFLICT",
            ErrorCode::SharedItemUnavailable => "SHARED_ITEM_UNAVAILABLE",
            ErrorCode::SessionNotFound => "SESSION_NOT_FOUND",
            ErrorCode::SessionAlreadyExists => "SESSION_ALREADY_EXISTS",
            ErrorCode::NotInitialized => "NOT_INITIALIZED",
            ErrorCode::QueryCancelled => "QUERY_CANCELLED",
            ErrorCode::QueryTimeout => "QUERY_TIMEOUT",
            ErrorCode::QueryFailed => "QUERY_FAILED",
            ErrorCode::EvidenceQuotaReached => "EVIDENCE_QUOTA_REACHED",
            ErrorCode::ReadOnlyConnection => "READ_ONLY_CONNECTION",
            ErrorCode::ConnectionLost => "CONNECTION_LOST",
            ErrorCode::TransactionError => "TRANSACTION_ERROR",
            ErrorCode::DatabaseObjectNotFound => "DATABASE_OBJECT_NOT_FOUND",
            ErrorCode::ExportFailed => "EXPORT_FAILED",
            ErrorCode::AiInvalidResponse => "AI_INVALID_RESPONSE",
            ErrorCode::AiProviderError => "AI_PROVIDER_ERROR",
            ErrorCode::AiProviderUnavailable => "AI_PROVIDER_UNAVAILABLE",
            ErrorCode::AiRateLimited => "AI_RATE_LIMITED",
            ErrorCode::AiUnavailable => "AI_UNAVAILABLE",
            ErrorCode::AiTimeout => "AI_TIMEOUT",
            ErrorCode::AiCancelled => "AI_CANCELLED",
            ErrorCode::InternalError => "INTERNAL_ERROR",
        }
    }
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            http_status: None,
            retryable: matches!(
                code,
                ErrorCode::AuthenticationFailed
                    | ErrorCode::AuthenticationTimeout
                    | ErrorCode::DatabaseNotFound
                    | ErrorCode::HostResolutionFailed
                    | ErrorCode::ConnectionRefused
                    | ErrorCode::ConnectionTimeout
                    | ErrorCode::TlsError
                    | ErrorCode::CredentialStorageUnavailable
                    | ErrorCode::CredentialNotFound
                    | ErrorCode::ConnectionLost
                    | ErrorCode::AiRateLimited
                    | ErrorCode::AiProviderUnavailable
                    | ErrorCode::AiTimeout
            ),
        }
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ValidationError, message)
    }

    pub fn storage() -> Self {
        Self::new(
            ErrorCode::StorageError,
            "RowBeacon could not read or save local workspace data.",
        )
    }

    pub fn migration() -> Self {
        Self::new(
            ErrorCode::MigrationError,
            "RowBeacon could not update its local database. Existing data was left untouched.",
        )
    }

    pub fn not_initialized() -> Self {
        Self::new(
            ErrorCode::NotInitialized,
            "RowBeacon has not finished initializing its local services.",
        )
    }

    pub fn internal() -> Self {
        Self::new(
            ErrorCode::InternalError,
            "RowBeacon could not complete the request.",
        )
    }

    pub fn workspace_not_found() -> Self {
        Self::new(
            ErrorCode::WorkspaceNotFound,
            "That workspace does not exist.",
        )
    }

    pub fn connection_not_found() -> Self {
        Self::new(
            ErrorCode::ConnectionNotFound,
            "This connection no longer exists.",
        )
    }

    pub fn unsupported_engine() -> Self {
        Self::new(
            ErrorCode::UnsupportedEngine,
            "This database engine is not available yet.",
        )
    }

    pub fn credential_unavailable() -> Self {
        Self::new(
            ErrorCode::CredentialStorageUnavailable,
            "The system credential store is unavailable. Unlock it or connect without saving the password.",
        )
    }

    pub fn credential_not_found() -> Self {
        Self::new(
            ErrorCode::CredentialNotFound,
            "The saved password is missing. Edit the connection to enter it again.",
        )
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for AppError {}

impl From<AppError> for String {
    fn from(error: AppError) -> Self {
        error.message
    }
}
