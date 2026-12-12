use crate::cli::output::{value_str, value_u64};

pub(in crate::cli) fn format_state_summary(value: &serde_json::Value) -> String {
    let counts = &value["counts"];
    let repo = &value["repo"];
    let repo_name = value_str(repo, "name").unwrap_or("<unknown>");
    let runs = value_u64(counts, "runs").unwrap_or(0);
    let target_results = value_u64(counts, "target_results").unwrap_or(0);
    let failed = value_u64(counts, "failed_target_results").unwrap_or(0);

    [
        "State summary:".into(),
        format!("  Runs: {runs}"),
        format!("  Target results: {target_results} ({failed} failed)"),
        format!("Repo: {repo_name}"),
    ]
    .join("\n")
}

pub(in crate::cli) fn format_state_diagnose_summary(value: &serde_json::Value) -> String {
    let checkout_bytes = value["totals"]["checkout_state_bytes"]
        .as_u64()
        .or_else(|| value["totals"]["bytes"].as_u64())
        .unwrap_or(0);
    let cache_bytes = value["totals"]["maintenance_cache_bytes"]
        .as_u64()
        .or_else(|| value["maintenance_cache"]["bytes"].as_u64())
        .unwrap_or(0);
    let total_bytes = value["totals"]["local_disk_bytes"]
        .as_u64()
        .unwrap_or_else(|| checkout_bytes.saturating_add(cache_bytes));
    let mut lines = vec![
        "State diagnose: complete (command status; integrity is reported below)".to_string(),
        format!("  Integrity: {}", integrity_verdict(value)),
        format!("  Total bytes: {total_bytes}"),
        format!("  State checkout bytes: {checkout_bytes}"),
        format!("  Maintenance cache bytes: {cache_bytes}"),
    ];
    if value.get("maintenance_cache").is_some() {
        let backup_bytes = value["maintenance_cache"]["state_backups"]["bytes"]
            .as_u64()
            .unwrap_or(0);
        let archive_bytes = value["maintenance_cache"]["state_archives"]["bytes"]
            .as_u64()
            .unwrap_or(0);
        lines.push(format!("    State recovery backups: {backup_bytes}"));
        lines.push(format!("    State archives: {archive_bytes}"));
    }
    if let Some(recommendations) = value["recommendations"].as_array()
        && !recommendations.is_empty()
    {
        lines.push("Recommendations:".into());
        for recommendation in recommendations {
            let reason = value_str(recommendation, "reason").unwrap_or("Review state health.");
            lines.push(format!("  - {reason}"));
        }
    }
    lines.push("  full report: rerun with --json".into());
    lines.join("\n")
}

/// Summarizes integrity separately from command completion so a successful
/// `state diagnose` never reads as a clean bill of health.
fn integrity_verdict(value: &serde_json::Value) -> String {
    let integrity = &value["integrity"];
    let malformed = value_u64(integrity, "malformed_records")
        .or_else(|| value_u64(&value["totals"], "malformed_records"))
        .unwrap_or(0);
    let torn = value_u64(integrity, "torn_streams")
        .or_else(|| value_u64(&value["totals"], "torn_streams"))
        .unwrap_or(0);
    let scan_errors = value_u64(integrity, "scan_errors").unwrap_or(0);
    let mut problems = Vec::new();
    if malformed > 0 {
        problems.push(format!("{malformed} malformed records"));
    }
    if torn > 0 {
        problems.push(format!("{torn} torn streams"));
    }
    if scan_errors > 0 {
        problems.push(format!("{scan_errors} stream scan errors"));
    }
    if problems.is_empty() {
        return "no malformed, torn, or unreadable streams".into();
    }
    problems.join("; ")
}
