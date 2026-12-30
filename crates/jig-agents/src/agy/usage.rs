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
use crate::agent_provider::{AgentProvider, HomeInspection, Retry};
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
        let indices = (0..self.0.len()).collect::<Vec<_>>();
        self.inspect_selected(
            &indices,
            &mut |index, details, _| emit(index, details),
            cancelled,
        )
    }

    fn inspect_selected(
        &self,
        indices: &[usize],
        emit: &mut dyn FnMut(usize, Value, Retry) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        if indices.is_empty() {
            return Ok(());
        }
        if let Err(error) = check_inspection(cancelled) {
            if let Some(cleanup @ OwnedProcessTreeError::Cleanup(_)) =
                error.downcast_ref::<OwnedProcessTreeError>()
            {
                return Err(format!("Could not retire the agy version probe: {cleanup}"));
            }
            for &index in indices {
                if cancelled() {
                    break;
                }
                emit(index, failure(&error.to_string()), Retry::Never)?;
            }
            return Ok(());
        }
        try_for_each_home_parallel(
            indices,
            cancelled,
            |index, stop| {
                inspect(
                    self.0.get(index).ok_or("Unknown Antigravity home index")?,
                    stop,
                )
            },
            |pos, (details, retry)| emit(indices[pos], details, retry),
        )
    }
}

fn failure(error: &str) -> Value {
    json!({"status":"unknown", "account":null, "rate_limits":[], "inspection_error":error, "usage_error":null})
}

fn inspect(home: &Home, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<(Value, Retry), String> {
    if let Err(error) = home.validate() {
        return Ok((failure(&error.to_string()), Retry::Never));
    }
    let mut command = super::owned_probe(home.command());
    command.args(["usage", "--json"]).stderr(Stdio::piped());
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
        Err(error) => (failure(&error.to_string()), Retry::Never),
    })
}

fn inspection_result(
    result: Result<OwnedProcessTreeOutput, OwnedProcessTreeError>,
) -> Result<(Value, Retry), String> {
    let output = match result {
        Ok(output) => output,
        Err(error @ OwnedProcessTreeError::Cleanup(_)) => return Err(error.to_string()),
        Err(error) => {
            let retry = if matches!(error, OwnedProcessTreeError::TimedOut) {
                Retry::Transient
            } else {
                Retry::Never
            };
            return Ok((
                failure(&format!("Could not inspect Antigravity quota: {error}")),
                retry,
            ));
        }
    };
    Ok((
        read_usage(output).unwrap_or_else(|error| failure(&error)),
        Retry::Never,
    ))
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
    buckets: Vec<Value>,
}

// Validate the envelope and pool identities together. Once a slot is known,
// a broken reading belongs to that window and cannot erase its neighbors.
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
            let (slot, suffix, minutes) = match bucket["window"].as_str() {
                Some("5h") => ("primary", "-5h", 300),
                Some("weekly") => ("secondary", "-weekly", 10080),
                _ => return Err("Unsupported Antigravity quota window".into()),
            };
            let bucket_id = bucket["id"]
                .as_str()
                .ok_or("Missing Antigravity bucket ID")?;
            let id = bucket_id
                .strip_suffix(suffix)
                .filter(|s| !s.is_empty())
                .ok_or("Invalid Antigravity bucket ID")?;
            if !windows.insert(slot) || group_id.as_deref().is_some_and(|previous| previous != id) {
                return Err("Inconsistent Antigravity quota group".into());
            }
            group_id = Some(id.to_owned());
            if bucket["disabled"] == true {
                // agy can return a positive balance without a clock for a disabled
                // five-hour window while the weekly allowance is exhausted.
                disabled.push(bucket_id.to_owned());
                continue;
            }
            limit[slot] = window_report(&bucket, minutes);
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

fn used_percent(fraction: f64) -> f64 {
    // Round only when the whole percentage reproduces the source fraction.
    let whole = (fraction * 100.0).round();
    if whole / 100.0 == fraction {
        100.0 - whole
    } else {
        100.0 * (1.0 - fraction)
    }
}

fn window_report(bucket: &Value, minutes: u64) -> Value {
    let fraction = bucket["remaining_fraction"]
        .as_f64()
        .filter(|value| (0.0..=1.0).contains(value));
    let count = bucket["remaining_amount"].as_i64();
    let reset = bucket["reset_time"]
        .as_str()
        .and_then(|text| DateTime::parse_from_rfc3339(text).ok());
    let mut window = json!({
        "duration_minutes": minutes,
        "used_percent": fraction.map(used_percent),
        "resets_at": null,
    });
    if let Some(amount) = count {
        window["remaining_amount"] = json!(amount);
    }
    // agy can omit both balances for an unavailable window. Keep its slot
    // and mark it ineligible, just as for malformed fields in a known slot.
    if (fraction.is_none() && count.is_none())
        || (!bucket["remaining_fraction"].is_null() && fraction.is_none())
        || (!bucket["remaining_amount"].is_null() && count.is_none())
        || (!bucket["reset_time"].is_null() && reset.is_none())
        || bucket
            .get("disabled")
            .is_some_and(|flag| !flag.is_boolean())
    {
        window["invalid"] = json!(true);
    }
    if let Some(reset) = reset {
        // Interpret the native sentinel before reducing to report seconds.
        if fraction == Some(1.0) && reset == DateTime::UNIX_EPOCH {
            window["started"] = json!(false);
        } else {
            window["resets_at"] = json!(reset.timestamp());
        }
    }
    window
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
        assert!(update.0["inspection_error"].is_string());
        assert_eq!(update.1, Retry::Transient);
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
    fn whole_remaining_percentages_stay_exact_for_usage_meters() {
        let used = |fraction: f64| {
            let limits = normalize(&payload(json!([{
                "id":"gemini-5h", "window":"5h", "remaining_fraction": fraction, "remaining_amount": 42
            }]))).unwrap();
            let window = &limits[0]["primary"];
            assert_eq!(window["remaining_amount"], 42);
            window["used_percent"].as_f64().unwrap()
        };
        for remaining in 0..=100 {
            assert_eq!(
                used(f64::from(remaining) / 100.0),
                f64::from(100 - remaining)
            );
        }
        assert!(used(0.9001) < 10.0 && used(0.8999) > 10.0);
        assert!(used(0.00001) < 100.0 && used(0.99999) > 0.0);
    }

    #[test]
    fn only_a_full_window_at_the_exact_epoch_is_unstarted() {
        for (fraction, reset, unstarted) in [
            (1.0, "1970-01-01T01:00:00.000+01:00", true),
            (0.9, "1970-01-01T00:00:00Z", false),
            (1.0, "1970-01-01T00:00:00.000000001Z", false),
        ] {
            let limits = normalize(&payload(json!([{
                "id":"gemini-5h", "window":"5h", "remaining_fraction":fraction, "reset_time":reset
            }])))
            .unwrap();
            let window = &limits[0]["primary"];
            assert_eq!(
                window.get("started"),
                unstarted.then_some(&Value::Bool(false))
            );
            assert_eq!(
                window["resets_at"],
                if unstarted { Value::Null } else { json!(0) }
            );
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
    fn ambiguous_pool_or_window_identity_rejects_the_response() {
        let valid = json!({"id":"gemini-5h","window":"5h","remaining_fraction":0.9,"reset_time":"2026-01-01T02:00:00Z"});
        for other in [
            valid.clone(),
            Value::Null,
            json!({"id":"other-weekly","window":"weekly","remaining_fraction":1}),
            json!({"id":"gemini-5h","window":"weekly","remaining_fraction":1}),
            json!({"id":"other","window":"unrecognized","remaining_fraction":1}),
        ] {
            assert!(normalize(&payload(json!([valid, other]))).is_err());
        }
    }

    #[test]
    fn invalid_readings_keep_independent_fields_and_windows() {
        let valid = json!({"id":"gemini-5h","window":"5h","remaining_fraction":0.9});
        for (field, bad) in [
            ("remaining_fraction", json!(1.1)),
            ("remaining_fraction", json!("unknown")),
            ("remaining_amount", json!(42.5)),
            ("remaining_amount", json!("unknown")),
            ("reset_time", json!("invalid")),
            ("reset_time", json!(0)),
            ("disabled", json!("false")),
        ] {
            let mut other = json!({
                "id":"gemini-weekly","window":"weekly","remaining_fraction":0.5,
                "remaining_amount":42,"reset_time":"2030-01-01T00:00:00Z"
            });
            other[field] = bad;
            let limits = normalize(&payload(json!([valid, other]))).unwrap();
            assert_eq!(limits[0]["primary"]["used_percent"], 10.0);
            let window = &limits[0]["secondary"];
            assert_eq!(window["invalid"], true);
            assert_eq!(
                window["used_percent"].as_f64(),
                (field != "remaining_fraction").then_some(50.0)
            );
            assert_eq!(
                window["remaining_amount"].as_i64(),
                (field != "remaining_amount").then_some(42)
            );
            assert_eq!(
                window["resets_at"].as_i64(),
                (field != "reset_time").then_some(1_893_456_000)
            );
        }
    }
}
