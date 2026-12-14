//! Headless subscription selection. Identity stays in provider-owned choices;
//! reports are diagnostic data and are never resolved back into launch homes.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::agent_provider::{AgentProvider, Discovery, InspectionMode};
use assessment::{Assessment, Reason};

mod assessment;
#[cfg(test)]
mod tests;

/// Inspection is cooperative; owned child cleanup completes before returning.
const INSPECTION_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub struct Selection<H> {
    pub home: Option<H>,
    pub report: Value,
}

pub fn select<P: AgentProvider>(
    provider: &P,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Selection<P::Home>> {
    select_with_timeout(provider, cancelled, INSPECTION_TIMEOUT)
}

fn select_with_timeout<P: AgentProvider>(
    provider: &P,
    cancelled: &(dyn Fn() -> bool + Sync),
    timeout: Duration,
) -> Result<Selection<P::Home>> {
    let bucket = P::METADATA
        .subscription_bucket
        .filter(|_| P::METADATA.usage)
        .context("This provider does not support automatic subscription selection")?;
    if cancelled() {
        bail!("Automatic home selection was cancelled");
    }
    let Discovery {
        choices,
        warnings,
        inspection,
    } = provider.discover_with_cancellation(InspectionMode::Headless, cancelled)?;
    let inspection = inspection.context("This provider does not support usage inspection")?;
    let started = Instant::now();
    let stopped = || cancelled() || started.elapsed() >= timeout;
    let mut samples = (0..choices.len()).map(|_| None).collect::<Vec<_>>();
    let has_included_candidates = choices.iter().any(|choice| !choice.auto_excluded);
    if has_included_candidates {
        inspection
            .inspect(
                &mut |index, details| {
                    if stopped() {
                        return Ok(());
                    }
                    let choice = choices
                        .get(index)
                        .ok_or("Inspection returned an unknown home index")?;
                    if choice.auto_excluded {
                        return Ok(());
                    }
                    let sample = samples
                        .get_mut(index)
                        .ok_or("Inspection returned an unknown home index")?;
                    *sample = Some((details, chrono::Utc::now().timestamp()));
                    Ok(())
                },
                &stopped,
            )
            .map_err(anyhow::Error::msg)?;
    }
    if cancelled() {
        bail!("Automatic home selection was cancelled");
    }
    let timed_out = has_included_candidates && started.elapsed() >= timeout;
    let now = chrono::Utc::now().timestamp();
    let mut eligible: Vec<(usize, f64, u64)> = Vec::new();
    let mut candidates = Vec::with_capacity(choices.len());
    let mut partial = timed_out || !warnings.is_empty();
    for (index, (choice, sample)) in choices.iter().zip(&samples).enumerate() {
        let excluded = choice.auto_excluded || provider.is_auto_excluded(&choice.selection);
        let assessment = if excluded {
            Assessment::unavailable(Reason::Excluded)
        } else {
            match sample {
                Some((details, _)) => assessment::assess(details, bucket, now),
                None => Assessment::unavailable(Reason::InspectionUnavailable),
            }
        };
        let banked_resets = if excluded {
            None
        } else {
            sample
                .as_ref()
                .and_then(|(details, _)| details["banked_resets"].as_u64())
        };
        partial |= !matches!(
            assessment.reason,
            Reason::Eligible | Reason::Exhausted | Reason::SignedOut | Reason::Excluded
        );
        if assessment.reason == Reason::Eligible
            && let Some(score) = assessment.remaining_percent
        {
            // Unknown reserves earn no bonus. Discovery order breaks remaining
            // ties, independently of worker completion order.
            eligible.push((index, score, banked_resets.unwrap_or(0)));
        }
        candidates.push(json!({
            "index": index,
            "name": choice.name,
            "path": choice.path.to_string_lossy(),
            "representation_lossy": choice.path.to_str().is_none(),
            "details": choice.details,
            "current": choice.current,
            "observed_at": if excluded {
                None
            } else {
                sample.as_ref().map(|(_, at)| at)
            },
            "banked_resets": banked_resets,
            "assessment": assessment,
        }));
    }
    eligible.sort_by(|left, right| {
        right
            .1
            .total_cmp(&left.1)
            .then_with(|| right.2.cmp(&left.2))
            .then_with(|| left.0.cmp(&right.0))
    });
    let mut selected_index = None;
    let mut home = None;
    for (index, _, _) in eligible {
        let validated = provider.revalidate(&choices[index].selection)?;
        if provider.is_auto_excluded(&validated) {
            candidates[index]["observed_at"] = Value::Null;
            candidates[index]["banked_resets"] = Value::Null;
            candidates[index]["assessment"] = json!(Assessment::unavailable(Reason::Excluded));
            continue;
        }
        selected_index = Some(index);
        home = Some(validated);
        break;
    }
    Ok(Selection {
        home,
        report: json!({
            "strategy": "headroom",
            "tie_breakers": ["banked_resets", "discovery_order"],
            "scope": "all_reported_windows",
            "reason": if selected_index.is_some() { "selected" } else { "no_eligible_home" },
            "selected_index": selected_index,
            "assessed_at": now,
            "partial": partial,
            "timed_out": timed_out,
            "warnings": warnings,
            "candidates": candidates,
        }),
    })
}
