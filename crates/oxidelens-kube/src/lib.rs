#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
//! kube-rs adapters for OxideLens ports.
//!
//! This crate owns every Kubernetes and transport detail. Types from `kube`
//! never leak past this boundary; callers receive `oxidelens_core` models and
//! errors.

/// Kubeconfig discovery over the filesystem.
pub mod kubeconfig;

pub use kubeconfig::KubeconfigDiscovery;
