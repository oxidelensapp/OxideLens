#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
//! kube-rs adapters for OxideLens ports.
//!
//! This crate owns every Kubernetes and transport detail. Types from `kube`
//! never leak past this boundary; callers receive `oxidelens_core` models and
//! errors.

/// Resource discovery and permission reviews for a connected cluster.
pub mod access;
/// Cluster connection and resource reads through `kube-rs`.
pub mod cluster;
/// Kubeconfig discovery over the filesystem.
pub mod kubeconfig;

pub use cluster::KubeClusterConnector;
pub use kubeconfig::KubeconfigDiscovery;
