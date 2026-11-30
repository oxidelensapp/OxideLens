use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Coarse error category surfaced to the renderer.
///
/// The renderer maps these categories onto the same notification and error
/// surfaces used by Freelens, so the set is intentionally small and stable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    /// The caller supplied an invalid argument.
    InvalidInput,
    /// The requested cluster, context, or resource does not exist.
    NotFound,
    /// The cluster rejected the credentials or the request is forbidden.
    Unauthorized,
    /// The cluster or a dependency is unreachable.
    Unavailable,
    /// An unexpected internal failure occurred.
    Internal,
}

/// Typed error shared across OxideLens crates.
///
/// Messages must never contain credentials, tokens, or certificate material.
#[derive(Clone, Debug, Error)]
pub enum OxideError {
    /// Invalid caller input.
    #[error("{0}")]
    InvalidInput(String),
    /// A requested entity is missing.
    #[error("{0}")]
    NotFound(String),
    /// Authentication or authorisation failed.
    #[error("{0}")]
    Unauthorized(String),
    /// A dependency is unreachable.
    #[error("{0}")]
    Unavailable(String),
    /// An unexpected failure.
    #[error("{0}")]
    Internal(String),
}

impl OxideError {
    /// Returns the coarse category of this error.
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::InvalidInput(_) => ErrorKind::InvalidInput,
            Self::NotFound(_) => ErrorKind::NotFound,
            Self::Unauthorized(_) => ErrorKind::Unauthorized,
            Self::Unavailable(_) => ErrorKind::Unavailable,
            Self::Internal(_) => ErrorKind::Internal,
        }
    }

    /// Returns the credential-free message.
    pub fn message(&self) -> &str {
        match self {
            Self::InvalidInput(message)
            | Self::NotFound(message)
            | Self::Unauthorized(message)
            | Self::Unavailable(message)
            | Self::Internal(message) => message,
        }
    }

    /// Builds an invalid-input error.
    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::InvalidInput(message.into())
    }

    /// Builds a not-found error.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }

    /// Builds an unauthorized error.
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::Unauthorized(message.into())
    }

    /// Builds an unavailable error.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::Unavailable(message.into())
    }

    /// Builds an internal error.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal(message.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_kind_and_message() {
        let error = OxideError::NotFound("context \"dev\" is not in the kubeconfig".to_string());

        assert_eq!(error.kind(), ErrorKind::NotFound);
        assert_eq!(error.message(), "context \"dev\" is not in the kubeconfig");
    }

    #[test]
    fn serialises_kind_in_camel_case() {
        assert_eq!(
            serde_json::to_string(&ErrorKind::InvalidInput).unwrap(),
            r#""invalidInput""#,
        );
    }
}
