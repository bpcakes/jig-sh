use anyhow::Result;
use serde_json::{Value, json};

use super::{Home, Homes};
use crate::agent_provider::InspectionMode;

mod account;
mod credentials;
mod http;
#[cfg(target_os = "macos")]
mod keychain;
mod normalize;
#[cfg(test)]
pub(crate) use normalize::limits as normalize_limits;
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
        self.inspect_with(
            http::USAGE_URL,
            |home, mode, cancelled| credentials::load(home, mode, cancelled),
            emit,
            cancelled,
        )
    }

    #[cfg(test)]
    pub(super) fn inspect_with_file_credentials(
        &self,
        usage_url: &str,
        mut on_load: impl FnMut(&Home),
        emit: &mut dyn FnMut(usize, Value) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        self.inspect_with(
            usage_url,
            |home, _, _| {
                on_load(home);
                credentials::read_file(home)
            },
            emit,
            cancelled,
        )
    }

    fn inspect_with<L>(
        &self,
        usage_url: &str,
        mut load_credential: L,
        emit: &mut dyn FnMut(usize, Value) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String>
    where
        L: FnMut(
            &Home,
            InspectionMode,
            &(dyn Fn() -> bool + Sync),
        ) -> Result<credentials::Credential, String>,
    {
        if self.homes.is_empty() {
            return Ok(());
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| "Could not initialize Claude usage inspection")?;
        let client = http::client()?;
        for (index, home) in &self.homes {
            if cancelled() {
                break;
            }
            if self.skip_excluded && super::inspect_auto_exclude(&home.path).0 {
                continue;
            }
            let details = match load_credential(home, self.mode, cancelled) {
                Ok(credential) => {
                    let usage = if let Some(error) =
                        credential.usage_error(chrono::Utc::now().timestamp_millis())
                    {
                        Err(error)
                    } else {
                        runtime
                            .block_on(http::fetch(
                                &client,
                                &credential.access_token,
                                usage_url,
                                cancelled,
                            ))
                            .and_then(|value| normalize::limits(&value))
                    };
                    inspected(&credential, account::email(home), usage)
                }
                Err(error) => {
                    json!({"account":null,"status":"unknown","rate_limits":[],"inspection_error":error,"usage_error":null})
                }
            };
            if cancelled() {
                break;
            }
            emit(*index, details)?;
        }
        Ok(())
    }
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
                if !details["inspection_error"].is_null()
                    || !details["usage_error"].is_null()
                    || normalize::is_partial(&details["rate_limits"])
                {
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
