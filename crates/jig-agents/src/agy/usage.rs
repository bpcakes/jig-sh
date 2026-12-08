use std::process::Stdio;
use std::time::Duration;

use chrono::DateTime;
use jig_owned_process::{
    OwnedProcessTreeError, OwnedProcessTreeOutput, ProcessOutputLimits,
    run_owned_process_tree_with_output_limits,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Agy, home::Home, version};
use crate::agent_provider::{AgentProvider, HomeInspection};
use crate::parallel::try_for_each_home_parallel;

pub(super) const SUBSCRIPTION: &str = "gemini";
pub(super) struct Inspection(pub Vec<Home>);

pub(super) fn auth_override() -> Option<&'static str> {
    ["AGY_ADC_AUTH", "GEMINI_API_KEY", "AGY_LLM_GATEWAY_URL"]
        .into_iter()
        .find(|key| std::env::var_os(key).is_some_and(|value| !value.is_empty()))
}

fn check_inspection(cancelled: &(dyn Fn() -> bool + Sync)) -> anyhow::Result<()> {
    if let Some(key) = auth_override() {
        anyhow::bail!("Per-profile Antigravity quota is unavailable while {key} is set");
    }
    version::check_usage(&Agy::METADATA.executable(), cancelled)
}

impl HomeInspection for Inspection {
    fn error_blocks_handoff(&self) -> bool {
        true
    }

    fn inspect(
        &self,
        emit: &mut dyn FnMut(usize, Value) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        if let Err(error) = check_inspection(cancelled) {
            if let Some(cleanup @ OwnedProcessTreeError::Cleanup(_)) =
                error.downcast_ref::<OwnedProcessTreeError>()
            {
                return Err(format!("Could not retire the agy version probe: {cleanup}"));
            }
            for index in 0..self.0.len() {
                if cancelled() {
                    break;
                }
                emit(index, failure(&error.to_string()))?;
            }
            return Ok(());
        }
        try_for_each_home_parallel(&self.0, cancelled, |home, stop| inspect(&home, stop), emit)
    }
}

fn failure(error: &str) -> Value {
    json!({"status":"unknown", "account":null, "rate_limits":[], "inspection_error":error, "usage_error":null})
}

fn inspect(home: &Home, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<Value, String> {
    if let Err(error) = home.validate() {
        return Ok(failure(&error.to_string()));
    }
    let mut command = home.command();
    command
        .args(["usage", "--json"])
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let details = inspection_result(run_owned_process_tree_with_output_limits(
        &mut command,
        Duration::from_secs(8),
        ProcessOutputLimits {
            stdout: 256 * 1024,
            stderr: 4096,
        },
        cancelled,
    ))?;
    // A first native usage call may have created the directory. Pin its
    // identity before publishing quota to the picker or automatic selection.
    Ok(match home.validate() {
        Ok(_) => details,
        Err(error) => failure(&error.to_string()),
    })
}

fn inspection_result(
    result: Result<OwnedProcessTreeOutput, OwnedProcessTreeError>,
) -> Result<Value, String> {
    let output = match result {
        Ok(output) => output,
        Err(error @ OwnedProcessTreeError::Cleanup(_)) => return Err(error.to_string()),
        Err(error) => {
            return Ok(failure(&format!(
                "Could not inspect Antigravity quota: {error}"
            )));
        }
    };
    Ok(read_usage(output).unwrap_or_else(|error| failure(&error)))
}

fn read_usage(output: OwnedProcessTreeOutput) -> Result<Value, String> {
    if !output.status.success() {
        // Only classify a known diagnostic; raw child output can contain private data.
        if output
            .stderr
            .as_ref()
            .is_some_and(|s| s.to_string_lossy().contains("Please sign in"))
        {
            return Ok(
                json!({"status":"not logged in","account":null,"rate_limits":[],"inspection_error":null,"usage_error":null}),
            );
        }
        return Err(format!(
            "agy usage --json failed ({}); check the profile's sign-in and agy version (1.5.22+)",
            output.status
        ));
    }
    let bytes = output
        .stdout
        .filter(|s| s.complete && !s.truncated)
        .ok_or("Incomplete Antigravity quota response")?
        .bytes;
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid Antigravity quota JSON")?;
    let limits = normalize(&value)?;
    Ok(
        json!({"status":"authenticated", "account":{"type":"Antigravity"}, "rate_limits":limits, "inspection_error":null, "usage_error":null}),
    )
}

#[derive(Deserialize)]
struct Group {
    name: String,
    buckets: Vec<Bucket>,
}
#[derive(Deserialize)]
struct Bucket {
    id: String,
    window: String,
    remaining_fraction: Option<f64>,
    remaining_amount: Option<i64>,
    reset_time: Option<String>,
    #[serde(default)]
    disabled: bool,
}

// The account exposes distinct model pools. Preserve every reported window so
// a missing, duplicate or unrecognized window can never improve an auto score.
fn normalize(value: &Value) -> Result<Vec<Value>, String> {
    if value["status"] != "SUCCESS" || value["command"]["name"] != "usage" {
        return Err("Antigravity did not return successful usage data".into());
    }
    let groups: Vec<Group> = serde_json::from_value(value["command"]["data"]["groups"].clone())
        .map_err(|_| "Invalid Antigravity quota groups")?;
    if groups.is_empty() {
        return Err("Antigravity returned no quota groups".into());
    }
    let mut limits = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for group in groups {
        let mut limit = json!({"name": group.name, "primary": null, "secondary": null});
        let mut windows = std::collections::HashSet::new();
        let mut disabled = Vec::new();
        let mut group_id = None;
        for bucket in group.buckets {
            let (slot, minutes) = match bucket.window.as_str() {
                "5h" => ("primary", 300),
                "weekly" => ("secondary", 10080),
                _ => return Err("Unsupported Antigravity quota window".into()),
            };
            let id = bucket
                .id
                .strip_suffix(&format!("-{}", bucket.window))
                .filter(|s| !s.is_empty())
                .ok_or("Invalid Antigravity bucket ID")?;
            if !windows.insert(slot) || group_id.as_deref().is_some_and(|previous| previous != id) {
                return Err("Inconsistent Antigravity quota group".into());
            }
            group_id = Some(id.to_owned());
            if bucket.disabled {
                // agy can return a positive balance without a clock for a disabled
                // five-hour window while the weekly allowance is exhausted.
                disabled.push(bucket.id);
                continue;
            }
            limit[slot] = bucket.window_report(minutes)?;
        }
        let id = group_id.ok_or("Antigravity returned an empty quota group")?;
        if !seen.insert(id.clone()) {
            return Err("Duplicate Antigravity quota group".into());
        }
        limit["id"] = json!(id);
        limit["disabled_windows"] = json!(disabled);
        limits.push(limit);
    }
    Ok(limits)
}

impl Bucket {
    fn window_report(&self, minutes: u64) -> Result<Value, String> {
        let used_percent = match self.remaining_fraction {
            Some(fraction) if (0.0..=1.0).contains(&fraction) => Some(100.0 * (1.0 - fraction)),
            None if self.remaining_amount.is_some() => None,
            _ => return Err("Invalid Antigravity remaining fraction".into()),
        };
        let reset = self
            .reset_time
            .as_deref()
            .map(DateTime::parse_from_rfc3339)
            .transpose()
            .map_err(|_| "Invalid Antigravity reset time")?
            .map(|t| t.timestamp());
        let mut window =
            json!({"duration_minutes": minutes, "used_percent": used_percent, "resets_at": reset});
        if let Some(amount) = self.remaining_amount {
            window["remaining_amount"] = json!(amount);
        }
        if self.remaining_fraction == Some(1.0) && reset == Some(0) {
            window["resets_at"] = Value::Null;
            window["started"] = json!(false);
        }
        Ok(window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn picker_retains_selectable_profiles_when_adc_prevents_quota_attribution() {
        use crate::agent_provider::InspectionMode;
        use crate::test_env::{EnvVarGuard, lock_env};

        let _env = lock_env();
        let root = tempfile::tempdir().unwrap();
        let _home = EnvVarGuard::set("HOME", root.path());
        let _adc = EnvVarGuard::set("AGY_ADC_AUTH", "true");
        let _bin = EnvVarGuard::set("JIG_AGY_BIN", root.path().join("absent-executable"));
        std::fs::create_dir(root.path().join(".gemini-work")).unwrap();
        let discovery = Agy.discover(InspectionMode::Interactive).unwrap();
        assert_eq!(discovery.choices.len(), 2);
        let mut rows = Vec::new();
        discovery
            .inspection
            .unwrap()
            .inspect(
                &mut |index, details| {
                    assert!(
                        details["inspection_error"]
                            .as_str()
                            .unwrap()
                            .contains("AGY_ADC_AUTH")
                    );
                    assert_eq!(details["rate_limits"], json!([]));
                    rows.push(index);
                    Ok(())
                },
                &|| false,
            )
            .unwrap();
        assert_eq!(rows, [0, 1]);
    }

    #[test]
    fn unconfirmed_cleanup_blocks_handoff_while_unavailable_quota_is_a_home_update() {
        let cleanup = OwnedProcessTreeError::Cleanup(std::io::Error::other("example cleanup"));
        assert!(Inspection(Vec::new()).error_blocks_handoff());
        assert!(inspection_result(Err(cleanup)).is_err());
        let update = inspection_result(Err(OwnedProcessTreeError::TimedOut)).unwrap();
        assert!(update["inspection_error"].is_string());
    }

    fn payload(rows: Value) -> Value {
        json!({"status":"SUCCESS","command":{"name":"usage","data":{
            "groups":[{"name":"Gemini Models","buckets":rows}]
        }}})
    }

    #[test]
    fn disabled_and_unstarted_windows_keep_distinct_meanings() {
        let limits=normalize(&payload(json!([
            {"id":"gemini-5h","window":"5h","disabled":true,"remaining_fraction":0.97},
            {"id":"gemini-weekly","window":"weekly","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"}
        ]))).unwrap();
        assert_eq!(limits[0]["id"], SUBSCRIPTION);
        assert_eq!(limits[0]["disabled_windows"], json!(["gemini-5h"]));
        assert!(limits[0]["primary"].is_null());
        assert_eq!(limits[0]["secondary"]["started"], false);
        assert!(limits[0]["secondary"]["resets_at"].is_null());
    }

    #[test]
    fn known_balance_without_a_reset_does_not_infer_an_unstarted_window() {
        for remaining in [1.0, 0.75] {
            for reset in [None, Some(Value::Null)] {
                let mut bucket =
                    json!({"id":"gemini-5h","window":"5h","remaining_fraction":remaining});
                if let Some(reset) = reset {
                    bucket["reset_time"] = reset;
                }
                let limits = normalize(&payload(json!([bucket]))).unwrap();
                let window = &limits[0]["primary"];
                assert_eq!(window["used_percent"], 100.0 * (1.0 - remaining));
                assert_eq!(window.get("resets_at"), Some(&Value::Null));
                assert!(window.get("started").is_none());
            }
        }
    }

    #[test]
    fn native_integer_balances_keep_their_precision() {
        for amount in [0, 42, i64::MAX] {
            let limits = normalize(&payload(json!([{
                "id":"gemini-5h", "window":"5h", "remaining_amount":amount
            }])))
            .unwrap();
            let window = &limits[0]["primary"];
            assert_eq!(window["remaining_amount"].as_i64(), Some(amount));
            assert_eq!(window.get("used_percent"), Some(&Value::Null));
            assert!(window.get("started").is_none());
        }
    }

    #[test]
    fn malformed_additional_windows_cannot_disappear_from_an_auto_score() {
        let valid = json!({"id":"gemini-5h","window":"5h","remaining_fraction":0.9,"reset_time":"2026-01-01T02:00:00Z"});
        for other in [
            valid.clone(),
            Value::Null,
            json!({"id":"gemini-weekly","window":"weekly","remaining_fraction":1,"reset_time":"invalid"}),
            json!({"id":"gemini-weekly","window":"weekly","remaining_fraction":1.1,"reset_time":"2026-01-01T02:00:00Z"}),
            json!({"id":"other","window":"unrecognized","remaining_fraction":1}),
        ] {
            assert!(normalize(&payload(json!([valid, other]))).is_err());
        }
    }
}
