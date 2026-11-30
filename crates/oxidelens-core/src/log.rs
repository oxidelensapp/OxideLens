use std::pin::Pin;

use futures_core::Stream;
use serde::{Deserialize, Serialize};

use crate::OxideError;

/// Request for a pod log stream.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogQuery {
    /// Namespace the pod belongs to.
    pub namespace: String,
    /// Pod name.
    pub pod: String,
    /// Container name; when absent the API server picks the only container.
    pub container: Option<String>,
    /// Whether to keep streaming new lines as they are written.
    pub follow: bool,
}

/// Cancellable stream of log lines.
///
/// Each item is one line without its trailing newline. Transport errors end the
/// stream with a single error item. Dropping the stream closes the upstream
/// connection.
pub type LogStream = Pin<Box<dyn Stream<Item = Result<String, OxideError>> + Send>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_query_serialises_with_camel_case_fields() {
        let query = LogQuery {
            namespace: "team-dev".to_string(),
            pod: "api-0".to_string(),
            container: Some("api".to_string()),
            follow: true,
        };

        let json = serde_json::to_string(&query).unwrap();

        assert_eq!(
            json,
            r#"{"namespace":"team-dev","pod":"api-0","container":"api","follow":true}"#
        );
    }
}
