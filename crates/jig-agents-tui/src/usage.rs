//! Shared interpretation of normalized subscription usage for the matching CLI release.
//!
//! Transport decoding, missing-value labels, and reset/projection presentation stay with
//! each consumer. This module never reads credentials or provider responses.

use std::fmt;

use jig_tui::format_percent;
use serde_json::Value;

/// A subscription window's reported duration, or an unclassified generic window.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowRole {
    FiveHour,
    Weekly,
    DurationMinutes(u64),
    Window,
}

impl WindowRole {
    /// Classifies a subscription window without guessing a missing duration.
    pub fn for_subscription(duration_minutes: Option<u64>) -> Option<Self> {
        duration_minutes.map(|minutes| match minutes {
            300 => Self::FiveHour,
            10_080 => Self::Weekly,
            minutes => Self::DurationMinutes(minutes),
        })
    }
}

impl fmt::Display for WindowRole {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::FiveHour => "5h",
            Self::Weekly => "weekly",
            Self::DurationMinutes(minutes) => {
                return formatter.write_str(&format_duration(*minutes));
            }
            Self::Window => "window",
        })
    }
}

/// Rejects missing, nonfinite, and negative usage; over-limit values remain valid.
pub fn valid_used_percent(used: Option<f64>) -> Option<f64> {
    used.filter(|used| used.is_finite() && *used >= 0.0)
}

/// Remaining quota for a percentage accepted by [`valid_used_percent`].
pub fn remaining_percent(used: f64) -> f64 {
    (100.0 - used).max(0.0)
}

/// Independent facts about a normalized window. A missing reset alone
/// cannot establish that the allowance starts on first use.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowStatus {
    pub not_started: bool,
    pub invalid: bool,
}

impl WindowStatus {
    pub fn from_report(window: &Value) -> Self {
        Self {
            not_started: window["started"] == false
                && window["used_percent"].as_f64() == Some(0.0)
                && window["resets_at"].is_null(),
            invalid: window["invalid"] == true,
        }
    }
}

/// A known remaining balance. A count and a percentage can describe the same window.
#[derive(Clone, Copy, Debug)]
pub enum Remaining {
    Percent(f64),
    Count(i64),
    Both { percent: f64, count: i64 },
}

impl Remaining {
    /// Keep a known count even if the usage percentage is missing or invalid.
    pub fn from_usage(used: Option<f64>, amount: Option<i64>) -> Option<Self> {
        match (valid_used_percent(used).map(remaining_percent), amount) {
            (Some(percent), Some(count)) => Some(Self::Both { percent, count }),
            (Some(percent), None) => Some(Self::Percent(percent)),
            (None, Some(count)) => Some(Self::Count(count)),
            (None, None) => None,
        }
    }

    pub(crate) fn compact(self) -> String {
        match self {
            Self::Both { percent, count } => format!("{count} left ({})", format_percent(percent)),
            _ => self.to_string(),
        }
    }
}

impl fmt::Display for Remaining {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Both { percent, count } => write!(
                formatter,
                "{} left · {count} remaining",
                format_percent(percent)
            ),
            Self::Percent(percent) => write!(formatter, "{} left", format_percent(percent)),
            Self::Count(count) => write!(formatter, "{count} left"),
        }
    }
}

/// Compact duration text, preserving zero and nonstandard windows.
pub fn format_duration(minutes: u64) -> String {
    if minutes > 0 && minutes.is_multiple_of(60 * 24) {
        format!("{}d", minutes / (60 * 24))
    } else if minutes > 0 && minutes.is_multiple_of(60) {
        format!("{}h", minutes / 60)
    } else {
        format!("{minutes}m")
    }
}
