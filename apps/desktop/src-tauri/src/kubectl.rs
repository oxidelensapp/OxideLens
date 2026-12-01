//! Helpers shared by the features that shell out to `kubectl`.
//!
//! The webview cannot execute processes, so terminals and port-forwards run
//! `kubectl` from Rust. These helpers keep the executable lookup and the
//! Kubernetes name checks in one place: names become argv entries, and an
//! invalid one must never reach the process.

use std::path::PathBuf;

/// Resolves `kubectl` even when the app was started outside a login shell.
pub fn resolve_kubectl() -> String {
    if let Some(path) = std::env::var_os("KUBECTL")
        && !path.is_empty()
    {
        return PathBuf::from(path).display().to_string();
    }

    let candidates = [
        "/opt/homebrew/bin/kubectl",
        "/usr/local/bin/kubectl",
        "/usr/bin/kubectl",
    ];

    for candidate in candidates {
        if std::path::Path::new(candidate).is_file() {
            return candidate.to_string();
        }
    }

    "kubectl".to_string()
}

/// Whether `name` is a DNS label, as Kubernetes validates namespaces,
/// containers, and services.
pub fn is_dns_label(name: &str) -> bool {
    let bytes = name.as_bytes();

    !bytes.is_empty()
        && bytes.len() <= 63
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
        && bytes[0] != b'-'
        && bytes[bytes.len() - 1] != b'-'
}

/// Whether `name` is a DNS subdomain, as Kubernetes validates pod names.
pub fn is_dns_subdomain(name: &str) -> bool {
    !name.is_empty() && name.len() <= 253 && name.split('.').all(is_dns_label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_kubernetes_names() {
        assert!(is_dns_label("default"));
        assert!(is_dns_label("kube-system"));
        assert!(!is_dns_label(""));
        assert!(!is_dns_label("-pod"));
        assert!(!is_dns_label("Pod"));
        assert!(!is_dns_label("a b"));

        assert!(is_dns_subdomain("web-0"));
        assert!(is_dns_subdomain("pod.example"));
        assert!(!is_dns_subdomain(""));
        assert!(!is_dns_subdomain("pod..example"));
    }
}
