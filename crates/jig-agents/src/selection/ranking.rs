use std::collections::HashMap;
use std::num::NonZeroU32;
use std::path::Path;

use super::assessment::Assessment;
use super::ratio::Ratio;
use anyhow::{Context, Result};
use serde_json::Value;

pub(super) type Weights = HashMap<String, NonZeroU32>;

pub(super) fn weights(root: &Path, provider: &str) -> Result<Option<Weights>> {
    let Some(bytes) = super::state::read_optional(root, "weights.json")? else {
        return Ok(None);
    };
    let mut weights: HashMap<String, Weights> = serde_json::from_slice(&bytes).context(
        "Invalid auto-launch/weights.json, expected positive integer weights by provider and home",
    )?;
    Ok(weights.remove(provider))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Capacity {
    Configured(NonZeroU32),
    Inferred(u32),
    Unknown,
}

pub(super) fn capacity(
    details: &Value,
    subscription: &str,
    weights: Option<&Weights>,
    name: &str,
) -> Capacity {
    if let Some(weights) = weights {
        return Capacity::Configured(weights.get(name).copied().unwrap_or(NonZeroU32::MIN));
    }
    let tier = details["rate_limits"]
        .as_array()
        .and_then(|buckets| buckets.iter().find(|b| b["id"] == subscription))
        .and_then(|bucket| bucket["capacity_tier"].as_str());
    match tier {
        Some("default_claude_max_5x") => Capacity::Inferred(5),
        Some("default_claude_max_20x") => Capacity::Inferred(20),
        _ => Capacity::Unknown,
    }
}

pub(super) enum Basis {
    Weekly { remaining: f64, rate: Ratio },
    Fallback { remaining: f64 },
}

impl Basis {
    pub fn from_assessment(assessment: &Assessment) -> Option<Self> {
        if let Some(week) = &assessment.weekly {
            let rate = assessment
                .five_hour
                .iter()
                .chain([week])
                .map(|window| window.ratio)
                .min_by(|a, b| a.cmp(*b))?;
            Some(Self::Weekly {
                remaining: week.remaining_percent,
                rate,
            })
        } else {
            Some(Self::Fallback {
                remaining: assessment.remaining_percent?,
            })
        }
    }
}

pub(super) struct Candidate {
    pub index: usize,
    pub no_five_hour_limit: bool,
    pub basis: Basis,
    pub capacity: Capacity,
    pub recent: usize,
    pub banked: u64,
    pub key: String,
}

pub(super) struct Ranked {
    pub index: usize,
    pub no_five_hour_limit: bool,
    pub weekly_remaining: Option<f64>,
    pub weight: f64,
    pub score: f64,
    ratio: Ratio,
    pub recent: usize,
    pub banked: u64,
    pub key: String,
}

pub(super) fn rank(eligible: &[Candidate]) -> Vec<Ranked> {
    let mixed = eligible
        .windows(2)
        .any(|pair| pair[0].capacity != pair[1].capacity);
    let infer = mixed
        && eligible
            .iter()
            .all(|c| matches!(c.capacity, Capacity::Inferred(_)));
    let mut ranked = eligible
        .iter()
        .map(|candidate| {
            let weight = match candidate.capacity {
                Capacity::Configured(value) => value.get(),
                Capacity::Inferred(value) if infer => value,
                _ => 1,
            };
            let (base, weekly_remaining) = match candidate.basis {
                Basis::Weekly { remaining, rate } => (rate, Some(remaining)),
                Basis::Fallback { remaining } => (Ratio::new(remaining, 3600), None),
            };
            let ratio = base.adjusted(weight, candidate.recent);
            Ranked {
                index: candidate.index,
                no_five_hour_limit: candidate.no_five_hour_limit,
                weekly_remaining,
                score: ratio.hourly(),
                ratio,
                weight: f64::from(weight),
                recent: candidate.recent,
                banked: candidate.banked,
                key: candidate.key.clone(),
            }
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|left, right| {
        right
            .weekly_remaining
            .is_some()
            .cmp(&left.weekly_remaining.is_some())
            .then_with(|| right.ratio.cmp(left.ratio))
            .then_with(|| right.no_five_hour_limit.cmp(&left.no_five_hour_limit))
            .then_with(|| match (right.weekly_remaining, left.weekly_remaining) {
                (Some(a), Some(b)) => a.total_cmp(&b),
                _ => std::cmp::Ordering::Equal,
            })
            .then_with(|| right.banked.cmp(&left.banked))
            .then_with(|| left.index.cmp(&right.index))
    });
    ranked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fallback(index: usize, remaining: f64, recent: usize, banked: u64) -> Candidate {
        Candidate {
            index,
            no_five_hour_limit: false,
            basis: Basis::Fallback { remaining },
            recent,
            banked,
            key: String::new(),
            capacity: Capacity::Unknown,
        }
    }

    #[test]
    fn equal_adjusted_rates_use_tie_breakers_without_rounding() {
        let home = |index, remaining, weight, seconds, recent| Candidate {
            basis: Basis::Weekly {
                remaining,
                rate: Ratio::new(remaining, seconds),
            },
            no_five_hour_limit: index == 1,
            capacity: Capacity::Configured(NonZeroU32::new(weight).unwrap()),
            ..fallback(index, remaining, recent, 0)
        };
        for other in [
            home(0, 15.0, 1, 604800, 0),
            home(0, 10.0, 3, 604800, 1),
            home(0, 7.5, 1, 302400, 0),
        ] {
            let ranked = rank(&[other, home(1, 5.0, 3, 604800, 0)]);
            assert_eq!(ranked[0].index, 1);
            assert_eq!(ranked[0].score, ranked[1].score);
        }
        let ranked = rank(&[
            home(0, 15.000000000001, 1, 604800, 0),
            home(1, 5.0, 3, 604800, 0),
        ]);
        assert_eq!(ranked[0].index, 0);
    }

    #[test]
    fn fallback_ties_go_to_reserves_then_discovery_order() {
        let ranked = rank(&[fallback(0, 80.0, 1, 0), fallback(1, 40.0, 0, 2)]);
        assert_eq!(ranked[0].index, 1);
        assert_eq!(ranked[0].score, ranked[1].score);
        let ranked = rank(&[fallback(0, 40.0, 0, 2), fallback(1, 80.0, 1, 2)]);
        assert_eq!(ranked[0].index, 0);
    }
}
