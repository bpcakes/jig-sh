//! One normalized quota window and the estimates derived from its sample.
use jig_tui::{format_countdown, format_percent};
use serde_json::Value;

use super::{MIN_PROJECTION_ELAPSED_FRACTION, WindowProjection, WindowRole};
use crate::usage::{self, Remaining, WindowStatus};

#[derive(Clone, Debug)]
pub(crate) struct RateLimitWindow {
    pub(crate) used_percent: Option<f64>,
    pub(crate) remaining_amount: Option<i64>,
    pub(crate) duration_minutes: Option<u64>,
    pub(crate) resets_at: Option<i64>,
    pub(crate) status: WindowStatus,
}

impl RateLimitWindow {
    pub(super) fn from_value(value: &Value) -> Option<Self> {
        value.as_object()?;
        Some(Self {
            used_percent: value.get("used_percent").and_then(Value::as_f64),
            remaining_amount: value.get("remaining_amount").and_then(Value::as_i64),
            duration_minutes: value.get("duration_minutes").and_then(Value::as_u64),
            resets_at: value.get("resets_at").and_then(Value::as_i64),
            status: WindowStatus::from_report(value),
        })
    }

    pub(crate) fn remaining(&self) -> Option<Remaining> {
        Remaining::from_usage(self.used_percent, self.remaining_amount)
    }

    /// Used and remaining quota, for a line whose label already names the window.
    pub(crate) fn usage_amounts(&self) -> String {
        let Some(balance) = self.remaining() else {
            return "usage unavailable".into();
        };
        match self.valid_used_percent() {
            Some(used) => format!("{} used · {}", format_percent(used), balance.compact()),
            None => balance.compact(),
        }
    }

    pub(crate) fn usage_detail(&self) -> String {
        format!(
            "{} · {} window",
            self.usage_amounts(),
            format_duration(self.duration_minutes)
        )
    }

    pub(crate) fn reset_label_at(&self, now: u64) -> String {
        if self.status.not_started {
            return "not started".into();
        }
        let Some(timestamp) = self.resets_at.and_then(|value| u64::try_from(value).ok()) else {
            return "reset unknown".into();
        };
        let Some(remaining) = timestamp
            .checked_sub(now)
            .filter(|remaining| *remaining > 0)
        else {
            return "reset due".into();
        };
        format!("resets in {}", format_countdown(remaining))
    }

    /// The window's length in seconds and the fraction of it elapsed at `now`,
    /// when its duration and reset place `now` inside the window.
    pub(super) fn timing_at(&self, now: u64) -> Option<(u64, f64)> {
        let duration = self
            .duration_minutes
            .filter(|duration| *duration > 0)
            .and_then(|duration| duration.checked_mul(60))?;
        let reset = self.resets_at.and_then(|reset| u64::try_from(reset).ok())?;
        let start = reset.checked_sub(duration)?;
        let elapsed = now
            .checked_sub(start)
            .filter(|elapsed| *elapsed < duration)?;
        Some((duration, elapsed as f64 / duration as f64))
    }

    /// An incomplete reading can still have a balance worth displaying.
    /// All estimates require a usable window.
    pub(super) fn usage_for_projection(&self) -> Option<f64> {
        self.valid_used_percent().filter(|_| !self.status.invalid)
    }

    pub(super) fn projection_at(&self, now: u64) -> WindowProjection {
        // Exhaustion is already measured, even when a malformed reset
        // prevents any estimate of future usage.
        if self.valid_used_percent().is_some_and(|used| used >= 100.0) {
            return WindowProjection::Exhausted;
        }
        let Some(used) = self.usage_for_projection() else {
            return WindowProjection::Unavailable;
        };
        let Some((duration, elapsed_fraction)) = self.timing_at(now) else {
            return WindowProjection::Unavailable;
        };
        // Zero measured usage is immediately actionable: regardless of how
        // young the window is, it has the full quota headroom the picker is
        // ranking for. Nonzero burn rates still wait for the warmup threshold.
        if used == 0.0 {
            return WindowProjection::Remaining { percent: 100.0 };
        }
        if elapsed_fraction < MIN_PROJECTION_ELAPSED_FRACTION {
            return WindowProjection::Collecting {
                remaining_percent: 100.0 - used,
            };
        }

        let projected_used = used / elapsed_fraction;
        let score = 100.0 - projected_used;
        if score >= 0.0 {
            WindowProjection::Remaining { percent: score }
        } else {
            let exhaustion_fraction = elapsed_fraction * (100.0 / used);
            let seconds = ((1.0 - exhaustion_fraction) * duration as f64)
                .max(0.0)
                .round() as u64;
            WindowProjection::ExhaustsEarly { seconds, score }
        }
    }

    pub(super) fn subscription_role(&self) -> Option<WindowRole> {
        WindowRole::for_subscription(self.duration_minutes)
    }

    pub(super) fn valid_used_percent(&self) -> Option<f64> {
        usage::valid_used_percent(self.used_percent)
    }

    pub(super) fn has_usage_sample(&self) -> bool {
        self.remaining().is_some()
    }
}

fn format_duration(minutes: Option<u64>) -> String {
    minutes
        .map(usage::format_duration)
        .unwrap_or_else(|| "?".into())
}
