use anyhow::{Result, bail};

use crate::repository_path::normalize_portable_repo_path;

pub const DEFAULT_FRONTEND_APP_KIND: &str = "vite";

/// Dev apps without an explicit kind use the generic port-based launcher.
pub fn default_dev_app_kind() -> String {
    "env-port".into()
}

pub fn is_supported_frontend_app_kind(value: &str) -> bool {
    matches!(value, "vite" | "env-port")
}

pub fn is_supported_frontend_app_role(value: &str) -> bool {
    matches!(value, "spa" | "admin" | "astro")
}

pub fn config_app_dirs_match(left: &str, right: &str) -> bool {
    match (
        normalize_portable_repo_path(left, "configured app dir"),
        normalize_portable_repo_path(right, "configured app dir"),
    ) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

/// Check an explicit dev entry against the same-named frontend. The caller
/// decides how to handle frontends with no corresponding dev entry.
pub fn validate_matching_dev_app_dir(
    name: &str,
    frontend_dir: &str,
    dev_dir: Option<&str>,
) -> Result<()> {
    match dev_dir {
        Some(dir) if config_app_dirs_match(dir, frontend_dir) => Ok(()),
        Some(dir) => bail!(
            "[dev.apps] entry '{name}' uses dir '{dir}' but matching [[frontend_apps]] uses '{frontend_dir}'. Keep them aligned because [dev.apps] takes precedence for scripts/jig dev."
        ),
        None => bail!(
            "[dev.apps] entry '{name}' matches [[frontend_apps]] and must set dir = '{frontend_dir}' because [dev.apps] takes precedence for scripts/jig dev."
        ),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResolvedFrontendMetadata<'a> {
    pub kind: &'a str,
    pub role: &'a str,
}

pub fn default_frontend_app_role_for_kind(kind: &str) -> &'static str {
    if kind == "env-port" { "astro" } else { "spa" }
}

/// Resolves metadata while retaining the distinction between omitted and
/// explicitly configured fields. Older generated repositories only recorded
/// the matching dev-app kind, while old admin entries relied on their name.
pub fn resolve_frontend_metadata<'a>(
    name: &str,
    configured_kind: Option<&'a str>,
    configured_role: Option<&'a str>,
    matching_dev_kind: Option<&'a str>,
) -> ResolvedFrontendMetadata<'a> {
    let kind = configured_kind
        .or(matching_dev_kind)
        .unwrap_or(DEFAULT_FRONTEND_APP_KIND);
    let role = configured_role.unwrap_or_else(|| {
        if kind == "env-port" {
            default_frontend_app_role_for_kind(kind)
        } else if matches!(name, "admin" | "admin-panel") {
            "admin"
        } else {
            default_frontend_app_role_for_kind(kind)
        }
    });

    ResolvedFrontendMetadata { kind, role }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_values_win_over_legacy_inference() {
        assert_eq!(
            resolve_frontend_metadata("marketing", Some("vite"), Some("admin"), Some("env-port")),
            ResolvedFrontendMetadata {
                kind: "vite",
                role: "admin"
            }
        );
        assert_eq!(
            resolve_frontend_metadata("marketing", Some("vite"), None, Some("env-port")),
            ResolvedFrontendMetadata {
                kind: "vite",
                role: "spa"
            }
        );
        assert_eq!(
            resolve_frontend_metadata("admin-panel", Some("vite"), None, None),
            ResolvedFrontendMetadata {
                kind: "vite",
                role: "admin"
            }
        );
    }

    #[test]
    fn omitted_values_recover_exact_dev_kind_then_legacy_admin() {
        assert_eq!(
            resolve_frontend_metadata("docs", None, None, Some("env-port")),
            ResolvedFrontendMetadata {
                kind: "env-port",
                role: "astro"
            }
        );
        assert_eq!(
            resolve_frontend_metadata("admin-panel", None, None, Some("vite")),
            ResolvedFrontendMetadata {
                kind: "vite",
                role: "admin"
            }
        );
        assert_eq!(
            resolve_frontend_metadata("web", None, None, None),
            ResolvedFrontendMetadata {
                kind: "vite",
                role: "spa"
            }
        );
    }
}
