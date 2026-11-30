//! What a connection's credentials are allowed to do.
//!
//! Freelens decides which resource pages exist from two inputs: the resource
//! kinds the API server serves, and the verbs the current user may use on them.
//! Upstream computes both in the main process; the renderer receives them in
//! its cluster state. These types are the shape of that answer.

use serde::{Deserialize, Serialize};

/// One resource kind served by the API server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KubeApiResource {
    /// Kind name, for example `Pod`.
    pub kind: String,
    /// API group; empty for the core group.
    pub group: String,
    /// Group version that serves the resource, for example `v1`.
    pub version: String,
    /// Plural resource name, for example `pods`.
    pub api_name: String,
    /// Whether the resource lives in a namespace.
    pub namespaced: bool,
}

/// Accessibility of a connected cluster.
///
/// `resources_to_show` holds `group/apiName` entries for grouped resources and
/// bare `apiName` entries for the core group, which is the format the renderer
/// compares against its route descriptors.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClusterAccessibility {
    /// Whether the user can create any resource in `kube-system`.
    pub is_admin: bool,
    /// Whether the user can watch every resource in every namespace.
    pub is_global_watch_enabled: bool,
    /// Namespaces the user can reach.
    pub allowed_namespaces: Vec<String>,
    /// Resource kinds the API server serves.
    pub known_resources: Vec<KubeApiResource>,
    /// Resources the user can list in at least one allowed namespace.
    pub resources_to_show: Vec<String>,
}

impl KubeApiResource {
    /// Returns the descriptor the renderer uses for this resource.
    pub fn descriptor(&self) -> String {
        if self.group.is_empty() {
            self.api_name.clone()
        } else {
            format!("{}/{}", self.group, self.api_name)
        }
    }
}

/// Whether a rule grants `verb` on `group`/`resource`.
///
/// Kubernetes RBAC matches a rule when every list contains either the exact
/// value or the `*` wildcard, so an empty core group matches an empty entry in
/// `apiGroups` as well as a wildcard.
pub fn rule_allows(rule: &Rule, group: &str, resource: &str, verb: &str) -> bool {
    contains(&rule.verbs, verb)
        && contains(&rule.api_groups, group)
        && contains(&rule.resources, resource)
}

/// One authorization rule, as reported by `SelfSubjectRulesReview`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    /// Verbs the rule grants.
    pub verbs: Vec<String>,
    /// API groups the rule covers.
    pub api_groups: Vec<String>,
    /// Resource names the rule covers.
    pub resources: Vec<String>,
}

fn contains(values: &[String], candidate: &str) -> bool {
    values
        .iter()
        .any(|value| value == "*" || value == candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(verbs: &[&str], groups: &[&str], resources: &[&str]) -> Rule {
        Rule {
            verbs: verbs.iter().map(|value| value.to_string()).collect(),
            api_groups: groups.iter().map(|value| value.to_string()).collect(),
            resources: resources.iter().map(|value| value.to_string()).collect(),
        }
    }

    #[test]
    fn groups_descriptors_like_the_renderer() {
        let core = KubeApiResource {
            kind: "Pod".to_string(),
            group: String::new(),
            version: "v1".to_string(),
            api_name: "pods".to_string(),
            namespaced: true,
        };
        let grouped = KubeApiResource {
            group: "apps".to_string(),
            api_name: "deployments".to_string(),
            ..core.clone()
        };

        assert_eq!(core.descriptor(), "pods");
        assert_eq!(grouped.descriptor(), "apps/deployments");
    }

    #[test]
    fn wildcards_match_every_value() {
        let admin = rule(&["*"], &["*"], &["*"]);

        assert!(rule_allows(&admin, "", "pods", "list"));
        assert!(rule_allows(&admin, "apps", "deployments", "list"));
    }

    #[test]
    fn rules_require_every_component_to_match() {
        let pods = rule(&["get", "list"], &[""], &["pods", "pods/log"]);

        assert!(rule_allows(&pods, "", "pods", "list"));
        assert!(!rule_allows(&pods, "", "pods", "delete"));
        assert!(!rule_allows(&pods, "apps", "pods", "list"));
        assert!(!rule_allows(&pods, "", "services", "list"));
    }

    #[test]
    fn serialises_accessibility_with_camel_case_fields() {
        let accessibility = ClusterAccessibility {
            is_admin: true,
            is_global_watch_enabled: false,
            allowed_namespaces: vec!["default".to_string()],
            known_resources: vec![KubeApiResource {
                kind: "Pod".to_string(),
                group: String::new(),
                version: "v1".to_string(),
                api_name: "pods".to_string(),
                namespaced: true,
            }],
            resources_to_show: vec!["pods".to_string()],
        };

        let json = serde_json::to_value(&accessibility).unwrap();

        assert_eq!(json["isAdmin"], true);
        assert_eq!(json["isGlobalWatchEnabled"], false);
        assert_eq!(json["knownResources"][0]["apiName"], "pods");
        assert_eq!(json["resourcesToShow"][0], "pods");
    }
}
