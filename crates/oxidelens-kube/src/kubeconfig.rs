use std::path::{Path, PathBuf};

use async_trait::async_trait;
use kube::config::{Kubeconfig, NamedCluster};
use md5::{Digest, Md5};
use oxidelens_core::{ClusterCandidate, ClusterId, KubeconfigLoader, OxideError};

/// Discovers cluster contexts in kubeconfig files on disk.
///
/// Path resolution follows the Kubernetes convention: the `KUBECONFIG`
/// environment variable is a platform-separated list of files; when it is
/// unset, `~/.kube/config` is used. Missing files are skipped, so a fresh
/// installation simply reports no clusters.
#[derive(Clone, Debug)]
pub struct KubeconfigDiscovery {
    paths: Vec<PathBuf>,
}

impl KubeconfigDiscovery {
    /// Builds a discovery source from the process environment.
    pub fn from_env() -> Self {
        Self::from_paths(resolve_kubeconfig_paths(
            std::env::var_os("KUBECONFIG"),
            std::env::var_os("HOME").map(PathBuf::from),
        ))
    }

    /// Builds a discovery source over an explicit list of files.
    ///
    /// Intended for tests and for callers that manage kubeconfig locations
    /// themselves.
    pub fn with_paths(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            paths: paths.into_iter().collect(),
        }
    }

    fn from_paths(paths: Vec<PathBuf>) -> Self {
        Self { paths }
    }

    /// Returns the files this source will scan.
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }
}

#[async_trait]
impl KubeconfigLoader for KubeconfigDiscovery {
    async fn load(&self) -> Result<Vec<ClusterCandidate>, OxideError> {
        let paths = self.paths.clone();
        let candidates = tokio::task::spawn_blocking(move || load_blocking(&paths))
            .await
            .map_err(|error| {
                OxideError::internal(format!("kubeconfig reader task failed: {error}"))
            })??;

        Ok(candidates)
    }
}

pub(crate) fn resolve_kubeconfig_paths(
    kubeconfig: Option<std::ffi::OsString>,
    home: Option<PathBuf>,
) -> Vec<PathBuf> {
    if let Some(value) = kubeconfig {
        let paths: Vec<PathBuf> = std::env::split_paths(&value).collect();

        if !paths.is_empty() {
            return paths;
        }
    }

    let Some(home) = home else {
        return Vec::new();
    };

    let directory = home.join(".kube");
    let mut paths = vec![directory.join("config")];

    // Lens treats ~/.kube as a set of local kubeconfig sources, not just the
    // conventional config file. Read the extra YAML files as well so contexts
    // kept in their own files appear in the navigator.
    if let Ok(entries) = std::fs::read_dir(&directory) {
        let mut extra: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .filter(|path| path.file_name().is_some_and(|name| name != "config"))
            .filter(|path| {
                matches!(
                    path.extension().and_then(|extension| extension.to_str()),
                    Some("yaml" | "yml")
                )
            })
            .collect();

        extra.sort();
        paths.extend(extra);
    }

    paths
}

fn load_blocking(paths: &[PathBuf]) -> Result<Vec<ClusterCandidate>, OxideError> {
    let mut files: Vec<(PathBuf, Kubeconfig)> = Vec::new();

    for path in paths.iter().filter(|path| path.is_file()) {
        let kubeconfig = Kubeconfig::read_from(path).map_err(|error| {
            OxideError::internal(format!(
                "failed to read kubeconfig {}: {error}",
                path.display()
            ))
        })?;

        files.push((path.clone(), kubeconfig));
    }

    // A context may reference a cluster declared in another file of the
    // KUBECONFIG list. Collect clusters first; the first declaration of a name
    // wins, matching kubectl's merge semantics.
    let mut clusters: Vec<NamedCluster> = Vec::new();

    for (_, kubeconfig) in &files {
        for cluster in &kubeconfig.clusters {
            if !clusters.iter().any(|known| known.name == cluster.name) {
                clusters.push(cluster.clone());
            }
        }
    }

    let mut candidates: Vec<ClusterCandidate> = Vec::new();

    for (path, kubeconfig) in &files {
        for named in &kubeconfig.contexts {
            let Some(context) = &named.context else {
                // A named entry without a body cannot address a cluster; skip it
                // instead of inventing an empty context.
                continue;
            };

            candidates.push(candidate_from_context(
                path,
                &named.name,
                context,
                &clusters,
            ));
        }
    }

    // Deduplicate by context name while preserving the first occurrence, as
    // kubectl does when it merges a KUBECONFIG list. The same context may be
    // kept in more than one file, and Lens shows it once.
    let mut seen = std::collections::HashSet::new();
    candidates.retain(|candidate| seen.insert(candidate.context_name.clone()));

    Ok(candidates)
}

/// Derives the cluster identifier used by Freelens for a kubeconfig context.
///
/// The value is the MD5 of the kubeconfig path and the context name. It is
/// opaque, stable, and safe to embed in a DNS label, which cluster frame URLs
/// rely on. Freelens uses the same derivation, so catalog entities keep their
/// identity when the two implementations meet.
fn cluster_id(path: &Path, context_name: &str) -> ClusterId {
    let digest = Md5::digest(format!("{}:{context_name}", path.display()).as_bytes());
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();

    ClusterId::new(hex)
}

fn candidate_from_context(
    path: &Path,
    name: &str,
    context: &kube::config::Context,
    clusters: &[NamedCluster],
) -> ClusterCandidate {
    let cluster_name = context.cluster.clone();
    let server = clusters
        .iter()
        .find(|candidate| candidate.name == cluster_name)
        .and_then(|cluster| cluster.cluster.as_ref())
        .and_then(|cluster| cluster.server.clone());
    let user_name = context.user.clone().filter(|user| !user.is_empty());
    let id = cluster_id(path, name);

    ClusterCandidate {
        id,
        context_name: name.to_string(),
        cluster_name,
        user_name,
        namespace: context.namespace.clone(),
        server,
        kubeconfig_path: path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    const KUBECONFIG: &str = r#"
apiVersion: v1
kind: Config
current-context: dev
clusters:
  - name: dev-cluster
    cluster:
      server: https://dev.example.test:6443
  - name: prod-cluster
    cluster:
      server: https://prod.example.test:6443
contexts:
  - name: dev
    context:
      cluster: dev-cluster
      user: dev-user
      namespace: team-dev
  - name: prod
    context:
      cluster: prod-cluster
      user: prod-user
users:
  - name: dev-user
    user:
      token: dev-token
  - name: prod-user
    user:
      token: prod-token
"#;

    fn write_kubeconfig(directory: &tempfile::TempDir, name: &str, contents: &str) -> PathBuf {
        let path = directory.path().join(name);
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(contents.as_bytes()).unwrap();
        path
    }

    #[tokio::test]
    async fn lists_every_context_with_metadata() {
        let directory = tempfile::tempdir().unwrap();
        let path = write_kubeconfig(&directory, "config", KUBECONFIG);

        let candidates = KubeconfigDiscovery::with_paths([path.clone()])
            .load()
            .await
            .unwrap();

        assert_eq!(candidates.len(), 2);
        let dev = candidates
            .iter()
            .find(|candidate| candidate.context_name == "dev")
            .unwrap();
        assert_eq!(dev.cluster_name, "dev-cluster");
        assert_eq!(dev.user_name.as_deref(), Some("dev-user"));
        assert_eq!(dev.namespace.as_deref(), Some("team-dev"));
        assert_eq!(dev.server.as_deref(), Some("https://dev.example.test:6443"));
        assert_eq!(dev.kubeconfig_path, path);
        assert_eq!(dev.id.as_str().len(), 32);
        assert!(dev.id.as_str().chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(dev.id, candidates[1].id);
    }

    #[tokio::test]
    async fn ignores_missing_files() {
        let directory = tempfile::tempdir().unwrap();
        let missing = directory.path().join("does-not-exist");

        let candidates = KubeconfigDiscovery::with_paths([missing])
            .load()
            .await
            .unwrap();

        assert!(candidates.is_empty());
    }

    #[tokio::test]
    async fn merges_contexts_from_multiple_files() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let first_path = write_kubeconfig(&first, "first", KUBECONFIG);
        let second_path = write_kubeconfig(
            &second,
            "second",
            &KUBECONFIG.replace("dev", "staging").replace("prod", "qa"),
        );

        let candidates = KubeconfigDiscovery::with_paths([first_path, second_path.clone()])
            .load()
            .await
            .unwrap();

        let names: Vec<_> = candidates
            .iter()
            .map(|candidate| candidate.context_name.as_str())
            .collect();

        assert_eq!(names, ["dev", "prod", "staging", "qa"]);
        assert_eq!(candidates[2].kubeconfig_path, second_path);
    }

    #[tokio::test]
    async fn does_not_expose_credentials() {
        let directory = tempfile::tempdir().unwrap();
        let path = write_kubeconfig(&directory, "config", KUBECONFIG);

        let candidates = KubeconfigDiscovery::with_paths([path])
            .load()
            .await
            .unwrap();
        let serialised = serde_json::to_string(&candidates).unwrap();

        assert!(!serialised.contains("dev-token"));
        assert!(!serialised.contains("prod-token"));
    }

    #[test]
    fn uses_kubeconfig_environment_variable_when_present() {
        let paths = resolve_kubeconfig_paths(
            Some(std::ffi::OsString::from("/one/config:/two/config")),
            Some(PathBuf::from("/home/tester")),
        );

        assert_eq!(
            paths,
            [PathBuf::from("/one/config"), PathBuf::from("/two/config")]
        );
    }

    #[test]
    fn falls_back_to_home_kube_config() {
        let paths = resolve_kubeconfig_paths(None, Some(PathBuf::from("/home/tester")));

        assert_eq!(paths, [PathBuf::from("/home/tester/.kube/config")]);
    }

    #[test]
    fn includes_extra_yaml_files_in_the_kube_directory() {
        let home = tempfile::tempdir().unwrap();
        let directory = home.path().join(".kube");
        std::fs::create_dir_all(&directory).unwrap();
        write_kubeconfig(&home, ".kube/config", KUBECONFIG);
        write_kubeconfig(&home, ".kube/extra.yaml", KUBECONFIG);
        write_kubeconfig(&home, ".kube/other.yml", KUBECONFIG);
        write_kubeconfig(&home, ".kube/notes.txt", KUBECONFIG);

        let paths = resolve_kubeconfig_paths(None, Some(home.path().to_path_buf()));

        assert_eq!(
            paths,
            [
                directory.join("config"),
                directory.join("extra.yaml"),
                directory.join("other.yml"),
            ]
        );
    }

    #[test]
    fn keeps_the_first_context_when_names_repeat_across_files() {
        let home = tempfile::tempdir().unwrap();
        let directory = home.path().join(".kube");
        std::fs::create_dir_all(&directory).unwrap();
        let config = write_kubeconfig(&home, ".kube/config", KUBECONFIG);
        let extra = write_kubeconfig(&home, ".kube/extra.yaml", KUBECONFIG);

        let candidates = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(KubeconfigDiscovery::with_paths([config.clone(), extra]).load())
            .unwrap();
        let names: Vec<_> = candidates
            .iter()
            .map(|candidate| candidate.context_name.as_str())
            .collect();

        assert_eq!(names, ["dev", "prod"]);
        assert!(
            candidates
                .iter()
                .all(|candidate| candidate.kubeconfig_path == config)
        );
    }
}
