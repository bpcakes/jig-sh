use anyhow::Result;
use serde_json::{Value, json};

use super::{Home, Homes};
use crate::agent_provider::{InspectionMode, Retry, inspection_is_partial};

mod account;
mod credentials;
mod http;
#[cfg(target_os = "macos")]
mod keychain;
mod normalize;
#[cfg(test)]
pub(crate) use normalize::selection_limits as normalize_limits;
#[cfg(test)]
mod tests;

/// The normalized bucket for the subscription's own five-hour and weekly windows.
pub(super) const SUBSCRIPTION_BUCKET: &str = "claude";
const CANCELLED: &str = "Claude usage inspection was cancelled";

pub struct Inspection {
    homes: Vec<(usize, Home)>,
    mode: InspectionMode,
    skip_excluded: bool,
}

fn usage_client() -> Result<(tokio::runtime::Runtime, reqwest::Client), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "Could not initialize Claude usage inspection")?;
    Ok((runtime, http::client()?))
}

impl Inspection {
    pub fn new(homes: Vec<Home>, mode: InspectionMode) -> Self {
        Self::indexed(homes.into_iter().enumerate().collect(), mode)
    }

    pub fn indexed(homes: Vec<(usize, Home)>, mode: InspectionMode) -> Self {
        Self {
            homes,
            mode,
            skip_excluded: false,
        }
    }

    pub fn for_auto_selection(homes: Vec<(usize, Home)>, mode: InspectionMode) -> Self {
        Self {
            homes,
            mode,
            skip_excluded: true,
        }
    }

    pub fn inspect(
        &self,
        emit: &mut dyn FnMut(usize, Value) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        self.inspect_selected(
            None,
            &mut |index, details, _| emit(index, details),
            cancelled,
        )
    }

    pub(super) fn inspect_selected(
        &self,
        indices: Option<&[usize]>,
        emit: &mut dyn FnMut(usize, Value, Retry) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        self.inspect_with(
            indices,
            usage_client,
            http::USAGE_URL,
            |home, mode, cancelled| credentials::load(home, mode, cancelled),
            emit,
            cancelled,
        )
    }

    #[cfg(test)]
    pub(super) fn inspect_with_file_credentials(
        &self,
        indices: Option<&[usize]>,
        usage_url: &str,
        mut on_load: impl FnMut(&Home),
        emit: &mut dyn FnMut(usize, Value, Retry) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        self.inspect_with(
            indices,
            usage_client,
            usage_url,
            |home, _, _| {
                on_load(home);
                credentials::read_file(home).map_err(credentials::LoadError::Unavailable)
            },
            emit,
            cancelled,
        )
    }

    fn inspect_with<L>(
        &self,
        indices: Option<&[usize]>,
        setup: impl FnOnce() -> Result<(tokio::runtime::Runtime, reqwest::Client), String>,
        usage_url: &str,
        mut load_credential: L,
        emit: &mut dyn FnMut(usize, Value, Retry) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String>
    where
        L: FnMut(
            &Home,
            InspectionMode,
            &(dyn Fn() -> bool + Sync),
        ) -> Result<credentials::Credential, credentials::LoadError>,
    {
        if self.homes.is_empty() {
            return Ok(());
        }
        let client = setup();
        for (index, home) in &self.homes {
            if cancelled() {
                break;
            }
            if indices.is_some_and(|indices| !indices.contains(index)) {
                continue;
            }
            if self.skip_excluded && super::inspect_auto_exclude(&home.path).0 {
                continue;
            }
            // Setup failure makes usage unavailable across all requested homes.
            // Keep picker handoff available and skip credential reads entirely.
            let (runtime, client) = match &client {
                Ok(pair) => pair,
                Err(error) => {
                    emit(*index, unavailable(error), Retry::Never)?;
                    continue;
                }
            };
            let mut retry = Retry::Never;
            let details = match load_credential(home, self.mode, cancelled) {
                Ok(credential) => {
                    let usage = if let Some(error) =
                        credential.usage_error(chrono::Utc::now().timestamp_millis())
                    {
                        Err(error)
                    } else {
                        runtime
                            .block_on(http::fetch(
                                client,
                                &credential.access_token,
                                usage_url,
                                cancelled,
                            ))
                            .map_err(|error| {
                                retry = error.retry;
                                error.message
                            })
                            .and_then(|value| {
                                if self.skip_excluded {
                                    normalize::selection_limits(&value)
                                } else {
                                    normalize::limits(&value)
                                }
                            })
                    };
                    inspected(&credential, account::email(home), usage)
                }
                #[cfg(target_os = "macos")]
                Err(credentials::LoadError::Cleanup) => {
                    return Err(keychain::ReadError::Cleanup.message());
                }
                Err(credentials::LoadError::Unavailable(error)) => unavailable(&error),
            };
            if cancelled() {
                break;
            }
            emit(*index, details, retry)?;
        }
        Ok(())
    }
}

fn unavailable(error: &str) -> Value {
    json!({"account":null,"status":"unknown","rate_limits":[],"inspection_error":error,"usage_error":null})
}

fn inspected(
    credential: &credentials::Credential,
    email: Option<String>,
    usage: Result<Vec<Value>, String>,
) -> Value {
    let (mut limits, error) = match usage {
        Ok(limits) => (limits, None),
        Err(error) => (Vec::new(), Some(error)),
    };
    // The subscription type does not identify quota size (`max` spans several tiers), so the
    // subscription bucket states its tier explicitly, including `null` when the login does
    // not record one. A consumer must then treat the capacity as unknown, not as `max`.
    if let Some(bucket) = limits
        .iter_mut()
        .find(|bucket| bucket["id"] == SUBSCRIPTION_BUCKET)
    {
        bucket["capacity_tier"] = json!(credential.rate_limit_tier);
    }
    json!({
        "account":{"type":"Claude", "email":email, "plan_type":credential.subscription_type},
        "status":"authenticated", "rate_limits":limits,
        "usage_included":true, "inspection_error":null, "usage_error":error,
    })
}

pub fn report(homes: Homes, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<Value> {
    let mut report = homes.report();
    report["usage_included"] = json!(true);
    let inspection = Inspection::new(homes.selections(), InspectionMode::Headless);
    inspection
        .inspect(
            &mut |index, details| {
                if inspection_is_partial(&details) {
                    report["outcome"] = json!("partial");
                }
                if let (Some(home), Some(details)) =
                    (report["homes"][index].as_object_mut(), details.as_object())
                {
                    home.extend(details.clone());
                }
                Ok(())
            },
            cancelled,
        )
        .map_err(anyhow::Error::msg)?;
    if cancelled() {
        anyhow::bail!(CANCELLED);
    }
    Ok(report)
}
