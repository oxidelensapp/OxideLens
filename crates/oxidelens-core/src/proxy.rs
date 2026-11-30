//! Raw API requests used to proxy the renderer's Kubernetes traffic.
//!
//! The vendored Freelens renderer talks to the Kubernetes API directly with a
//! JSON client. In OxideLens every such request arrives at the Rust core, which
//! owns the credentials, and is forwarded through the same client the typed
//! adapters use. The types here are deliberately transport-neutral: a method, a
//! path, and bytes. They carry no kube-rs types so the domain crate stays free
//! of transport dependencies.

use std::pin::Pin;

use futures_core::Stream;

use crate::OxideError;

/// HTTP methods a proxied request may use.
const ALLOWED_METHODS: [&str; 6] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"];

/// A raw request against a connected cluster's Kubernetes API.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiRequest {
    /// HTTP method in upper case.
    pub method: String,
    /// Path and query relative to the API server root, starting with `/`.
    ///
    /// The host is never part of the path: the adapter joins it with the
    /// cluster's server address so one connection cannot address another.
    pub path: String,
    /// Value of the `Content-Type` header, when the request carries a body.
    pub content_type: Option<String>,
    /// Request body.
    pub body: Option<Vec<u8>>,
}

impl ApiRequest {
    /// Rejects methods and paths that cannot describe a cluster API call.
    ///
    /// Validation happens before the request reaches an adapter so a renderer
    /// bug cannot turn the proxy into a general-purpose HTTP client or escape
    /// the API server with a protocol-relative path.
    pub fn validate(&self) -> Result<(), OxideError> {
        let method = self.method.trim().to_ascii_uppercase();

        if !ALLOWED_METHODS.contains(&method.as_str()) {
            return Err(OxideError::invalid_input(format!(
                "unsupported proxied HTTP method \"{}\"",
                self.method
            )));
        }

        if !self.path.starts_with('/') || self.path.starts_with("//") {
            return Err(OxideError::invalid_input(
                "proxied path must be absolute and relative to the API server".to_string(),
            ));
        }

        if self.path.contains("://") || self.path.contains(['\n', '\r', '\0']) {
            return Err(OxideError::invalid_input(
                "proxied path must not contain a scheme or control characters".to_string(),
            ));
        }

        Ok(())
    }
}

/// A complete response from the Kubernetes API.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiResponse {
    /// Status code returned by the API server.
    pub status: u16,
    /// Value of the `Content-Type` header, when the server sent one.
    pub content_type: Option<String>,
    /// Response body.
    pub body: Vec<u8>,
}

/// Stream of response body chunks.
///
/// Chunk boundaries carry no meaning: a watch event can span chunks and one
/// chunk can hold several. The renderer reassembles lines itself, which is why
/// the stream transports bytes rather than parsed items.
pub type ApiByteStream = Pin<Box<dyn Stream<Item = Result<Vec<u8>, OxideError>> + Send>>;

/// A response whose body is streamed as it arrives.
///
/// Used for Kubernetes watches, which stay open until the server times them
/// out. Dropping the stream closes the upstream connection.
pub struct ApiStream {
    /// Status code returned by the API server.
    pub status: u16,
    /// Value of the `Content-Type` header, when the server sent one.
    pub content_type: Option<String>,
    /// Body chunks in arrival order.
    pub body: ApiByteStream,
}

impl std::fmt::Debug for ApiStream {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ApiStream")
            .field("status", &self.status)
            .field("content_type", &self.content_type)
            .finish_non_exhaustive()
    }
}

/// Returns whether a path requests a Kubernetes watch.
///
/// Watches opt out of compression: the client decodes a single gzip member,
/// while the API server can frame a watch stream as several. An explicit
/// `watch=0` or `watch=false` is not a watch.
pub fn is_watch_path(path: &str) -> bool {
    let Some(query) = path.split_once('?').map(|(_, query)| query) else {
        return false;
    };

    query.split('&').any(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));

        key == "watch" && !matches!(value, "" | "0" | "false")
    })
}

#[cfg(test)]
mod tests {
    use crate::ErrorKind;

    use super::*;

    fn request(method: &str, path: &str) -> ApiRequest {
        ApiRequest {
            method: method.to_string(),
            path: path.to_string(),
            content_type: None,
            body: None,
        }
    }

    #[test]
    fn accepts_ordinary_cluster_paths() {
        assert!(
            request("GET", "/api/v1/namespaces/default/pods")
                .validate()
                .is_ok()
        );
        assert!(
            request("PATCH", "/api/v1/pods/api-0?fieldManager=oxide")
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn rejects_unknown_methods() {
        let error = request("TRACE", "/api/v1/pods").validate().unwrap_err();

        assert_eq!(error.kind(), ErrorKind::InvalidInput);
    }

    #[test]
    fn rejects_paths_that_are_not_absolute() {
        assert!(request("GET", "api/v1/pods").validate().is_err());
        assert!(
            request("GET", "//evil.example.test/api")
                .validate()
                .is_err()
        );
        assert!(
            request("GET", "https://evil.example.test/api")
                .validate()
                .is_err()
        );
    }

    #[test]
    fn detects_watch_paths() {
        assert!(is_watch_path("/api/v1/pods?watch=1"));
        assert!(is_watch_path("/api/v1/pods?limit=500&watch=true"));
        assert!(!is_watch_path("/api/v1/pods?watch=0"));
        assert!(!is_watch_path("/api/v1/pods?watch=false"));
        assert!(!is_watch_path("/api/v1/pods?limit=500"));
        assert!(!is_watch_path("/api/v1/pods"));
    }
}
