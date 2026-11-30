use async_trait::async_trait;

use crate::{ClusterCandidate, OxideError};

/// Source of cluster contexts.
///
/// Implemented by the filesystem adapter over kubeconfig files and by
/// in-memory fakes in tests. Implementations must return contexts from every
/// configured kubeconfig path and must not read credentials.
#[async_trait]
pub trait KubeconfigLoader: Send + Sync {
    /// Discovers all contexts available to the current user.
    ///
    /// Returns an empty list when no kubeconfig file exists; a missing file is
    /// not an error because a fresh installation has nothing to load.
    async fn load(&self) -> Result<Vec<ClusterCandidate>, OxideError>;
}
