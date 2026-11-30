#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
//! Domain model and ports for OxideLens.
//!
//! This crate is intentionally free of I/O, async runtimes, and transport
//! dependencies. It defines the vocabulary shared by adapters and application
//! services: cluster identities, connection state, typed errors, and the ports
//! that infrastructure crates implement.

/// What a connection's credentials may do.
pub mod access;
/// Cluster identities, candidates, and connection state.
pub mod cluster;
/// Typed errors and their coarse categories.
pub mod error;
/// Pod log queries and streams.
pub mod log;
/// Ports implemented by infrastructure adapters.
pub mod ports;
/// Raw API requests proxied for the renderer.
pub mod proxy;
/// Resource summaries and details shared with the renderer.
pub mod resource;

pub use access::{ClusterAccessibility, KubeApiResource, Rule, rule_allows};
pub use cluster::{ClusterCandidate, ClusterId, ConnectionState};
pub use error::{ErrorKind, OxideError};
pub use log::{LogQuery, LogStream};
pub use ports::{ClusterApi, ClusterConnector, KubeconfigLoader};
pub use proxy::{ApiByteStream, ApiRequest, ApiResponse, ApiStream, is_watch_path};
pub use resource::{
    NamespaceSummary, PodCondition, PodContainerDetail, PodDetail, PodEvent, PodOwner, PodSummary,
};
