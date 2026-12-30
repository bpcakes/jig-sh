use super::ratio::Ratio;
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reason {
    Eligible,
    Excluded,
    InspectionUnavailable,
    InspectionError,
    SignedOut,
    UsageUnavailable,
    InvalidUsage,
    StaleUsage,
    Exhausted,
}

#[derive(Debug, Serialize)]
pub(super) struct Window {
    pub bucket: String,
    pub bucket_name: Option<String>,
    pub window: &'static str,
    pub duration_minutes: Option<u64>,
    pub resets_at: Option<i64>,
}

#[derive(Debug, Serialize)]
pub(super) struct Rate {
    #[serde(skip)]
    pub ratio: Ratio,
    pub assumed_reset: bool,
    pub percentage_points_per_hour: f64,
    pub remaining_percent: f64,
    pub resets_at: Option<i64>,
}

#[derive(Debug, Serialize)]
pub(super) struct Assessment {
    pub weekly: Option<Rate>,
    pub five_hour: Option<Rate>,
    pub has_five_hour_limit: Option<bool>,
    pub reason: Reason,
    pub remaining_percent: Option<f64>,
    pub limiting_window: Option<Window>,
}

impl Assessment {
    pub fn unavailable(reason: Reason) -> Self {
        Self {
            reason,
            weekly: None,
            five_hour: None,
            has_five_hour_limit: None,
            remaining_percent: None,
            limiting_window: None,
        }
    }
}

/// Compare every reported window conservatively: forwarded model/configuration
/// arguments are opaque, so an additional bucket cannot be assumed irrelevant.
pub(super) fn assess(value: &Value, subscription_bucket: &str, now: i64) -> Assessment {
    let mut assessment =
        assess_windows(value, subscription_bucket, now).unwrap_or_else(Assessment::unavailable);
    assessment.has_five_hour_limit = five_hour_limit(value);
    assessment
}

// Eligibility can fail before we reach the bucket that establishes a limit.
fn five_hour_limit(value: &Value) -> Option<bool> {
    let buckets = value["rate_limits"].as_array()?;
    let mut known = !buckets.is_empty();
    for bucket in buckets {
        if bucket["primary"].is_null() && bucket["secondary"].is_null() {
            known = false;
        }
        for window in [&bucket["primary"], &bucket["secondary"]] {
            if window.is_null() {
                continue;
            }
            match window["duration_minutes"].as_u64() {
                Some(300) => return Some(true),
                Some(minutes) if minutes > 0 && minutes <= i64::MAX as u64 / 60 => {}
                _ => known = false,
            }
        }
    }
    known.then_some(false)
}

fn assess_windows(
    value: &Value,
    subscription_bucket: &str,
    now: i64,
) -> Result<Assessment, Reason> {
    if !value["inspection_error"].is_null() {
        return Err(Reason::InspectionError);
    }
    if value["account"].is_null() {
        return Err(Reason::SignedOut);
    }
    if !value["usage_error"].is_null() {
        return Err(Reason::UsageUnavailable);
    }
    let buckets = value["rate_limits"]
        .as_array()
        .ok_or(Reason::UsageUnavailable)?;
    assess_buckets(buckets, subscription_bucket, now)
}

// A paired account request can fail even when the quota response arrived.
// Validate that response with the same rules as a completed inspection.
pub(crate) fn usable_quota(buckets: &[Value], subscription_bucket: &str, now: i64) -> bool {
    assess_buckets(buckets, subscription_bucket, now).is_ok_and(|a| a.reason == Reason::Eligible)
}

fn assess_buckets(
    buckets: &[Value],
    subscription_bucket: &str,
    now: i64,
) -> Result<Assessment, Reason> {
    if !buckets.iter().any(|bucket| {
        bucket["id"] == subscription_bucket
            && (!bucket["primary"].is_null() || !bucket["secondary"].is_null())
    }) {
        return Err(Reason::UsageUnavailable);
    }
    let mut worst: Option<(f64, Window)> = None;
    let mut weekly = None;
    let mut five_hour = None;
    for bucket in buckets {
        let id = bucket["id"].as_str().ok_or(Reason::InvalidUsage)?;
        if bucket["primary"].is_null() && bucket["secondary"].is_null() {
            return Err(Reason::UsageUnavailable);
        }
        if !bucket["reached"].is_null() {
            return Err(Reason::Exhausted);
        }
        for key in ["primary", "secondary"] {
            let window = &bucket[key];
            if window.is_null() {
                continue;
            }
            if window["invalid"] == true {
                return Err(Reason::InvalidUsage);
            }
            if window["used_percent"].is_null() && window["remaining_amount"].is_i64() {
                return Err(Reason::UsageUnavailable);
            }
            let used = window["used_percent"]
                .as_f64()
                .filter(|used| used.is_finite() && *used >= 0.0)
                .ok_or(Reason::InvalidUsage)?;
            let duration = if window["duration_minutes"].is_null() {
                None
            } else {
                Some(
                    window["duration_minutes"]
                        .as_u64()
                        .filter(|duration| *duration > 0)
                        .ok_or(Reason::InvalidUsage)?,
                )
            };
            let seconds = duration
                .map(|duration| {
                    i64::try_from(duration)
                        .ok()
                        .and_then(|duration| duration.checked_mul(60))
                        .ok_or(Reason::InvalidUsage)
                })
                .transpose()?;
            let reset = if window["resets_at"].is_null() {
                None
            } else {
                let reset = window["resets_at"].as_i64().ok_or(Reason::InvalidUsage)?;
                if reset <= now && duration != Some(10_080) {
                    return Err(Reason::StaleUsage);
                }
                if reset > now
                    && seconds.is_some_and(|seconds| {
                        reset.checked_sub(seconds).is_none_or(|start| start > now)
                    })
                {
                    return Err(Reason::InvalidUsage);
                }
                Some(reset)
            };
            let rolled_over = reset.is_some_and(|at| at <= now);
            let remaining = if rolled_over {
                100.0
            } else {
                (100.0 - used).max(0.0)
            };
            // Both slots can carry either duration, including model-specific pools.
            let pool = match duration {
                Some(10_080) => Some(&mut weekly),
                Some(300) => Some(&mut five_hour),
                _ => None,
            };
            if let (Some(pool), Some(seconds)) = (pool, seconds) {
                let left = reset.filter(|at| *at > now).map_or(seconds, |at| at - now);
                let ratio = Ratio::new(remaining, left);
                let rate = Rate {
                    ratio,
                    remaining_percent: remaining,
                    percentage_points_per_hour: ratio.hourly(),
                    resets_at: reset,
                    assumed_reset: rolled_over,
                };
                keep_lowest(pool, rate);
            }
            if worst.as_ref().is_none_or(|(score, _)| remaining < *score) {
                worst = Some((
                    remaining,
                    Window {
                        bucket: id.to_owned(),
                        bucket_name: bucket["name"].as_str().map(str::to_owned),
                        window: key,
                        duration_minutes: duration,
                        resets_at: reset,
                    },
                ));
            }
        }
    }
    let (remaining, window) = worst.ok_or(Reason::UsageUnavailable)?;
    Ok(Assessment {
        weekly,
        has_five_hour_limit: None,
        five_hour,
        reason: if remaining > 0.0 {
            Reason::Eligible
        } else {
            Reason::Exhausted
        },
        remaining_percent: Some(remaining),
        limiting_window: Some(window),
    })
}

fn keep_lowest(pool: &mut Option<Rate>, rate: Rate) {
    if pool.as_ref().is_none_or(|current| {
        rate.ratio
            .cmp(current.ratio)
            .then_with(|| rate.remaining_percent.total_cmp(&current.remaining_percent))
            .is_lt()
    }) {
        *pool = Some(rate);
    }
}
