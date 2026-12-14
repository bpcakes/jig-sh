use std::collections::HashMap;

use anyhow::{Result, bail};
use jig_context::frontend_metadata::{
    is_supported_frontend_app_kind, validate_matching_dev_app_dir,
};
use jig_context::{DevConfig, validate_dev_proxy_settings};
use serde::{Deserialize, Serialize};

use super::{
    DevApp, DevSettingsAnswers, FrontendApp, is_safe_frontend_app_name, validate_frontend_app_dir,
};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawDevAnswers {
    pub(super) proxy_port: Option<u16>,
    pub(super) https_port: Option<u16>,
    pub(super) https: Option<bool>,
    pub(super) http2: Option<bool>,
    pub(super) lan: Option<bool>,
    pub(super) tld: Option<String>,
    pub(super) workspace_discovery: Option<bool>,
    pub(super) apps: Option<Vec<DevApp>>,
}

impl RawDevAnswers {
    pub(super) fn into_parts(self) -> (DevSettingsAnswers, Vec<DevApp>) {
        (
            DevSettingsAnswers {
                proxy_port: self.proxy_port,
                https_port: self.https_port,
                https: self.https,
                http2: self.http2,
                lan: self.lan,
                tld: self.tld,
                workspace_discovery: self.workspace_discovery,
            },
            self.apps.unwrap_or_default(),
        )
    }

    pub(super) fn merge_settings(&mut self, settings: &DevSettingsAnswers) {
        super::merge_option(&mut self.proxy_port, settings.proxy_port);
        super::merge_option(&mut self.https_port, settings.https_port);
        super::merge_option(&mut self.https, settings.https);
        super::merge_option(&mut self.http2, settings.http2);
        super::merge_option(&mut self.lan, settings.lan);
        super::merge_option(&mut self.tld, settings.tld.clone());
        super::merge_option(&mut self.workspace_discovery, settings.workspace_discovery);
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ResolvedDevSettings {
    pub proxy_port: u16,
    pub https_port: u16,
    https: bool,
    http2: bool,
    lan: bool,
    pub tld: String,
    workspace_discovery: bool,
}

pub(super) struct ResolvedDevApps {
    pub(super) settings: ResolvedDevSettings,
    pub(super) dev_apps: Vec<DevApp>,
    pub(super) generated_frontend_dev_apps: Vec<FrontendApp>,
}

pub(super) fn resolve(
    frontend_apps: &[FrontendApp],
    raw: Option<RawDevAnswers>,
) -> Result<ResolvedDevApps> {
    let (settings_answers, dev_apps) = raw.map_or_else(
        || (DevSettingsAnswers::default(), Vec::new()),
        RawDevAnswers::into_parts,
    );
    let settings = resolve_settings(Some(&settings_answers))?;
    let configured = validate_dev_apps(&dev_apps)?;
    let mut generated_frontend_dev_apps = Vec::new();
    for app in frontend_apps {
        if let Some(dev_app) = configured.get(app.name.as_str()) {
            validate_matching_dev_app_dir(&app.name, &app.dir, dev_app.dir.as_deref())?;
        } else {
            generated_frontend_dev_apps.push(app.clone());
        }
    }
    jig_core::validate_dev_app_env_prefixes(
        dev_apps.iter().map(|app| app.name.as_str()).chain(
            generated_frontend_dev_apps
                .iter()
                .map(|app| app.name.as_str()),
        ),
        "dev apps",
    )
    .map_err(anyhow::Error::msg)?;
    Ok(ResolvedDevApps {
        settings,
        dev_apps,
        generated_frontend_dev_apps,
    })
}

pub fn resolve_settings(answers: Option<&DevSettingsAnswers>) -> Result<ResolvedDevSettings> {
    let answers = answers.cloned().unwrap_or_default();
    let defaults = DevConfig::default();
    let proxy_port = answers.proxy_port.unwrap_or(defaults.proxy_port);
    let https_port = answers
        .https_port
        .or(defaults.https_port)
        .ok_or_else(|| anyhow::anyhow!("default dev configuration must provide an HTTPS port"))?;
    let tld = answers.tld.unwrap_or(defaults.tld).to_ascii_lowercase();
    validate_dev_proxy_settings(proxy_port, Some(https_port), &tld, false)?;
    Ok(ResolvedDevSettings {
        proxy_port,
        https_port,
        https: answers.https.unwrap_or(defaults.https),
        http2: answers.http2.unwrap_or(defaults.http2),
        lan: answers.lan.unwrap_or(defaults.lan),
        tld,
        workspace_discovery: answers
            .workspace_discovery
            .unwrap_or(defaults.workspace_discovery),
    })
}

fn validate_dev_apps(apps: &[DevApp]) -> Result<HashMap<&str, &DevApp>> {
    let mut by_name = HashMap::new();
    for app in apps {
        if !is_safe_frontend_app_name(&app.name) {
            bail!(
                "Invalid dev app name '{}'. Use ASCII letters, numbers, '-' or '_'.",
                app.name
            );
        }
        if by_name.insert(app.name.as_str(), app).is_some() {
            bail!("Duplicate dev app name '{}'", app.name);
        }
        if !is_supported_frontend_app_kind(&app.kind) {
            bail!(
                "Invalid dev app kind '{}'. Expected 'vite' or 'env-port'.",
                app.kind
            );
        }
        if let Some(dir) = &app.dir {
            validate_frontend_app_dir(&app.name, dir)?;
        }
        if app
            .command
            .as_ref()
            .is_some_and(|command| command.trim().is_empty())
        {
            bail!("dev app '{}' command must not be empty", app.name);
        }
        if app.command.is_some() && !app.argv.is_empty() {
            bail!("dev app '{}' must use command or argv, not both", app.name);
        }
        if app.command.is_none() && app.argv.is_empty() {
            bail!("dev app '{}' requires command or argv", app.name);
        }
        if app.port == Some(0) {
            bail!("dev app '{}' port must be greater than 0", app.name);
        }
    }
    Ok(by_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_frontends_without_a_dev_entry_are_generated_in_declaration_order() {
        let frontends = ["web", "docs", "admin"].map(|name| FrontendApp {
            name: name.into(),
            dir: format!("apps/{name}"),
            coverage_threshold: 80,
            kind: "vite".into(),
            role: "spa".into(),
        });
        let raw: RawDevAnswers = toml::from_str(
            r#"[[apps]]
name = "docs"
dir = "apps/docs"
command = "npm run dev"
"#,
        )
        .unwrap();

        let resolved = resolve(&frontends, Some(raw)).unwrap();
        assert_eq!(resolved.dev_apps[0].kind, "env-port");
        assert_eq!(
            resolved.generated_frontend_dev_apps,
            [frontends[0].clone(), frontends[2].clone()]
        );
    }

    #[test]
    fn dev_proxy_settings_reject_invalid_ports_and_tlds_during_answer_resolution() {
        let cases = [
            (
                RawDevAnswers {
                    proxy_port: Some(0),
                    ..RawDevAnswers::default()
                },
                "proxy HTTP port must be greater than 0",
            ),
            (
                RawDevAnswers {
                    https_port: Some(0),
                    ..RawDevAnswers::default()
                },
                "proxy HTTPS port must be greater than 0",
            ),
            (
                RawDevAnswers {
                    proxy_port: Some(2443),
                    https_port: Some(2443),
                    ..RawDevAnswers::default()
                },
                "proxy HTTP and HTTPS ports must be different",
            ),
            (
                RawDevAnswers {
                    tld: Some("example.com".into()),
                    ..RawDevAnswers::default()
                },
                "is not allowed",
            ),
            (
                RawDevAnswers {
                    tld: Some("test\nunsafe".into()),
                    ..RawDevAnswers::default()
                },
                "invalid hostname",
            ),
        ];

        for (raw, expected) in cases {
            let error = resolve(&[], Some(raw)).err().unwrap().to_string();
            assert!(
                error.contains(expected),
                "{error:?} did not contain {expected:?}"
            );
        }
    }

    #[test]
    fn dev_proxy_tld_is_rendered_in_runtime_normalized_form() {
        let resolved = resolve(
            &[],
            Some(RawDevAnswers {
                tld: Some("Example.TEST".into()),
                ..RawDevAnswers::default()
            }),
        )
        .unwrap();

        assert_eq!(resolved.settings.tld, "example.test");
    }
}
