pub mod models;
pub mod providers;
pub mod service;

use crate::core::errors::{AppError, ErrorCode};

pub fn invalid_response() -> AppError {
    AppError::new(
        ErrorCode::AiInvalidResponse,
        "The provider did not return a complete, valid response.",
    )
}

pub fn provider_error(message: &str) -> AppError {
    AppError::new(ErrorCode::AiProviderError, message)
}

#[cfg(test)]
mod contract_tests;
