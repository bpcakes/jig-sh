use super::{
    assessment::{Assessment, Reason},
    inspection::Observations,
    ranking::Ranked,
};
use crate::agent_provider::Discovery;
use serde_json::{Value, json};

pub(super) fn decision<H>(
    discovery: &Discovery<H>,
    observations: &Observations,
    assessments: &[Assessment],
    ranked: &[Ranked],
    selected: Option<usize>,
    now: i64,
) -> Value {
    let mut scores = vec![None; assessments.len()];
    for score in ranked {
        scores[score.index] = Some(score);
    }
    let mut partial = observations.timed_out || !discovery.warnings.is_empty();
    let candidates = discovery
        .choices
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            let assessment = &assessments[index];
            let sample = observations.samples[index]
                .as_ref()
                .filter(|_| assessment.reason != Reason::Excluded);
            let score = scores[index].filter(|_| assessment.reason == Reason::Eligible);
            partial |= !matches!(
                assessment.reason,
                Reason::Eligible | Reason::Exhausted | Reason::SignedOut | Reason::Excluded
            );
            json!({
                "index": index,
                "name": choice.name,
                "path": choice.path.to_string_lossy(),
                "representation_lossy": choice.path.to_str().is_none(),
                "details": choice.details,
                "current": choice.current,
                "observed_at": sample.map(|s| s.at),
                "banked_resets": sample.and_then(|s| s.details["banked_resets"].as_u64()),
                "assessment": assessment,
                "recent_launches": score.map(|s| s.recent),
                "capacity_weight": score.map(|s| s.weight),
                "score": score.map(|s| s.score),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "strategy": "headroom",
        "ranking": "adjusted_hourly_rate",
        "tie_breakers": ["no_five_hour_limit", "weekly_remaining_percent", "banked_resets", "discovery_order"],
        "scope": "all_reported_windows",
        "reason": if selected.is_some() { "selected" } else { "no_eligible_home" },
        "selected_index": selected,
        "assessed_at": now,
        "partial": partial,
        "timed_out": observations.timed_out,
        "inspection_attempts": observations.attempts,
        "warnings": discovery.warnings,
        "candidates": candidates,
    })
}
