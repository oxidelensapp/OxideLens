use serde::Serialize;

use oxidelens_core::{ErrorKind, OxideError};

/// Error envelope returned to the renderer for every failed command.
///
/// It exposes only a coarse category and a credential-free message; internal
/// details and sources stay in the Rust logs.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcError {
    kind: ErrorKind,
    message: String,
}

impl From<OxideError> for IpcError {
    fn from(error: OxideError) -> Self {
        Self {
            kind: error.kind(),
            message: error.message().to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialises_kind_and_message_for_the_renderer() {
        let error = IpcError::from(OxideError::Unauthorized("token expired".to_string()));

        assert_eq!(
            serde_json::to_string(&error).unwrap(),
            r#"{"kind":"unauthorized","message":"token expired"}"#
        );
    }
}
