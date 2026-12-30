//! Headless subscription selection. Retain the original provider-owned choices
//! through revalidation. Serialize diagnostics only after making the decision.

use crate::agent_provider::{AgentProvider, InspectionMode};
use anyhow::{Context, Result, bail};
use assessment::Reason;
pub(crate) use assessment::usable_quota;
use inspection::INSPECTION_TIMEOUT;
pub use inspection::Progress;
pub use launches::Reservation;
use serde_json::Value;
use std::time::Duration;

mod assessment;
mod inspection;
mod launches;
mod ranking;
mod ratio;
mod report;
mod state;
#[cfg(test)]
mod tests;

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
    Ok(choose(provider, cancelled, timeout, Mode::Stateless, &|_| {})?.0)
}

/// Previews consult the same ledger without reserving capacity.
pub fn select_for_launch<P: AgentProvider>(
    provider: &P,
    cancelled: &(dyn Fn() -> bool + Sync),
    dry_run: bool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<(Selection<P::Home>, Option<Reservation>)> {
    let mode = if dry_run { Mode::Preview } else { Mode::Launch };
    choose(provider, cancelled, INSPECTION_TIMEOUT, mode, progress)
}

#[derive(Clone, Copy)]
enum Mode {
    Stateless,
    Preview,
    Launch,
}

fn choose<P: AgentProvider>(
    provider: &P,
    cancelled: &(dyn Fn() -> bool + Sync),
    timeout: Duration,
    mode: Mode,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<(Selection<P::Home>, Option<Reservation>)> {
    let bucket = P::METADATA
        .subscription_bucket
        .filter(|_| P::METADATA.usage)
        .context("This provider does not support automatic subscription selection")?;
    if cancelled() {
        bail!("Automatic home selection was cancelled");
    }
    let started = std::time::Instant::now();
    progress(Progress::Attempt {
        number: 1,
        limit: inspection::MAX_ATTEMPTS,
        budget: timeout,
    });
    let discovery = provider.discover_with_cancellation(InspectionMode::Headless, cancelled)?;
    let choices = &discovery.choices;
    let observations = inspection::Session {
        inspection: discovery
            .inspection
            .as_deref()
            .context("This provider does not support usage inspection")?,
        cancelled,
        progress,
        timeout,
        started,
    }
    .collect(provider, choices, bucket)?;
    let mut weights = None;
    let mut ledger = match mode {
        Mode::Preview | Mode::Launch => {
            let root = dirs::home_dir()
                .context("Could not locate automatic launch state")?
                .join(".jig")
                .join("auto-launch");
            weights = ranking::weights(&root, P::METADATA.command)?;
            launches::Ledger::open(root, matches!(mode, Mode::Launch), cancelled)
                .context("Could not open automatic launch state")?
        }
        Mode::Stateless => launches::Ledger::default(),
    };
    let now = chrono::Utc::now().timestamp();
    let mut assessments = observations.assess(provider, choices, bucket, now);
    let mut eligible = Vec::new();
    for (index, assessment) in assessments.iter().enumerate() {
        if assessment.reason != Reason::Eligible {
            continue;
        }
        let choice = &choices[index];
        let details = &observations.samples[index]
            .as_ref()
            .expect("eligible sample")
            .details;
        let identity = provider.auto_identity(choice);
        let key = launches::key(
            P::METADATA.command,
            &choice.path,
            identity.credential_mode,
            details,
            now,
        );
        eligible.push(ranking::Candidate {
            index,
            basis: ranking::Basis::from_assessment(assessment).expect("eligible balance"),
            no_five_hour_limit: assessment.has_five_hour_limit == Some(false),
            capacity: ranking::capacity(details, bucket, weights.as_ref(), &identity.weight_name),
            recent: ledger.count(&key),
            key,
            banked: details["banked_resets"].as_u64().unwrap_or(0),
        });
    }
    let mut ranked = ranking::rank(&eligible);
    let mut selected = None;
    let mut home = None;
    let mut reservation = None;
    while let Some(candidate) = ranked.first() {
        let index = candidate.index;
        let validated = provider.revalidate(&choices[index].selection)?;
        if provider.is_auto_excluded(&validated) {
            assessments[index] = assessment::Assessment::unavailable(Reason::Excluded);
            // Tier inference depends on the entire eligible set.
            eligible.retain(|c| c.index != index);
            ranked = ranking::rank(&eligible);
            continue;
        }
        if cancelled() {
            bail!("Automatic home selection was cancelled");
        }
        reservation = ledger.reserve(candidate.key.clone())?;
        selected = Some(index);
        home = Some(validated);
        break;
    }
    drop(ledger);
    let report = report::decision(
        &discovery,
        &observations,
        &assessments,
        &ranked,
        selected,
        now,
    );
    Ok((Selection { home, report }, reservation))
}
