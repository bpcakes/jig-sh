use super::*;

#[test]
fn state_diagnose_summary_reports_integrity_without_claiming_run_linkage() {
    let clean = format_state_diagnose_summary(&json!({
        "totals": { "bytes": 42 },
        "integrity": { "malformed_records": 0, "torn_streams": 0, "scan_errors": 0 }
    }));
    let damaged = format_state_diagnose_summary(&json!({
        "totals": { "bytes": 42 },
        "integrity": { "malformed_records": 2, "torn_streams": 1, "scan_errors": 0 }
    }));

    assert!(clean.contains("State diagnose: complete (command status"));
    assert!(clean.contains("Integrity: no malformed, torn, or unreadable streams"));
    assert!(clean.contains("Total bytes: 42"));
    assert!(!clean.contains("--deep"));
    assert!(!clean.contains("Run linkage"));
    assert!(!clean.contains("Receipt"));
    assert!(damaged.contains("Integrity: 2 malformed records; 1 torn streams"));
}

#[test]
fn state_diagnose_summary_reports_cache_and_actionable_recommendations() {
    let summary = format_state_diagnose_summary(&json!({
        "totals": {
            "checkout_state_bytes": 1_000,
            "maintenance_cache_bytes": 250,
            "local_disk_bytes": 1_250
        },
        "maintenance_cache": {
            "state_backups": { "bytes": 200 },
            "state_archives": { "bytes": 50 }
        },
        "recommendations": [{
            "reason": "Existing backups use 200 bytes."
        }]
    }));

    assert!(summary.contains("Total bytes: 1250"));
    assert!(summary.contains("State checkout bytes: 1000"));
    assert!(summary.contains("Maintenance cache bytes: 250"));
    assert!(summary.contains("State recovery backups: 200"));
    assert!(summary.contains("State archives: 50"));
    assert!(summary.contains("Recommendations:"));
    assert!(summary.contains("Existing backups use 200 bytes."));
}
